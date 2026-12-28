//! Sending a file: it is read, uploaded and announced to the conversation.

use std::{fs::File, io::Read, sync::Arc, time::SystemTime, time::UNIX_EPOCH};

use serde_json::{Value, json};
use tokio::sync::{mpsc, watch};
use unichat_core::{BackendError, ConversationId, DomainEvent, UPLOAD_LIMIT, Upload};

use crate::{api::Client, backend::Events, mention};

/// The message type and content type of a file, from its name. Only the
/// pictures every network shows as a photo are sent as one.
fn kind(name: &str) -> (&'static str, &'static str) {
    let end = name.rsplit_once('.').map_or("", |(_, end)| end);
    match end.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => ("m.image", "image/jpeg"),
        "png" => ("m.image", "image/png"),
        "gif" => ("m.image", "image/gif"),
        "webp" => ("m.image", "image/webp"),
        "mp4" => ("m.video", "video/mp4"),
        "webm" => ("m.video", "video/webm"),
        "mov" => ("m.video", "video/quicktime"),
        "mp3" => ("m.audio", "audio/mpeg"),
        "ogg" | "opus" => ("m.audio", "audio/ogg"),
        "m4a" => ("m.audio", "audio/mp4"),
        "pdf" => ("m.file", "application/pdf"),
        "txt" => ("m.file", "text/plain"),
        _ => ("m.file", "application/octet-stream"),
    }
}

fn rejected(reason: impl Into<String>) -> BackendError {
    BackendError::Rejected(reason.into())
}

/// The bytes of a file that may be sent with `limit`.
fn read(upload: &Upload, limit: u64) -> Result<Vec<u8>, BackendError> {
    let too_large = || rejected(format!("larger than {} MB", limit >> 20));
    let unreadable = |error: std::io::Error| rejected(format!("cannot be read: {error}"));
    // Looked at first: opening a pipe would wait for a writer.
    let data = std::fs::metadata(&upload.path).map_err(unreadable)?;
    if !data.is_file() {
        return Err(rejected("not a file"));
    }
    if data.len() > limit {
        return Err(too_large());
    }
    // It may grow while it is read.
    let mut bytes = Vec::new();
    File::open(&upload.path)
        .and_then(|file| file.take(limit + 1).read_to_end(&mut bytes))
        .map_err(unreadable)?;
    if bytes.len() as u64 > limit {
        return Err(too_large());
    }
    Ok(bytes)
}

async fn send(
    client: &Client,
    room: &str,
    upload: &Upload,
    transaction: &str,
) -> Result<(), BackendError> {
    // A server that does not say takes what UniChat allows.
    let server = client.upload_limit().await.ok().flatten();
    let limit = server.map_or(UPLOAD_LIMIT, |limit| limit.min(UPLOAD_LIMIT));
    // Away from the thread that syncs: a slow disk must not stall it.
    let asked = upload.clone();
    let bytes = tokio::task::spawn_blocking(move || read(&asked, limit))
        .await
        .map_err(|error| rejected(format!("cannot be read: {error}")))??;
    let name = upload.path.file_name().map(|name| name.to_string_lossy());
    let name = name.ok_or_else(|| rejected("not a file"))?;
    let (msgtype, mime) = kind(&name);
    let size = bytes.len();
    let url = client.upload(&name, mime, bytes).await?;
    let body = if upload.caption.is_empty() {
        &*name
    } else {
        &upload.caption
    };
    let mut content: Value = json!({
        "msgtype": msgtype, "body": body, "filename": &*name, "url": url,
        "info": {"mimetype": mime, "size": size},
    });
    mention::add(&mut content, &upload.caption, &upload.mentions);
    if let Some(to) = &upload.reply_to {
        content["m.relates_to"] = json!({"m.in_reply_to": {"event_id": to.as_str()}});
    }
    client
        .send_event(room, "m.room.message", transaction, &content)
        .await?;
    Ok(())
}

/// Sends the queued files one at a time, apart from texts, which do not wait
/// for them. Once the session is revoked, what is left is reported as failed.
pub(crate) async fn send_files(
    client: Arc<Client>,
    events: Events,
    mut queued: mpsc::UnboundedReceiver<(ConversationId, Upload)>,
    mut signed_out: watch::Receiver<bool>,
) {
    let run = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let mut number = 0_u64;
    loop {
        let next = tokio::select! {
            biased;
            _ = signed_out.wait_for(|out| *out) => break,
            next = queued.recv() => next,
        };
        let Some((conversation_id, upload)) = next else {
            return;
        };
        number += 1;
        let transaction = format!("unichat-file-{run}-{number}");
        let sent = send(&client, conversation_id.as_str(), &upload, &transaction).await;
        events.emit(match sent {
            Ok(()) => DomainEvent::FileSent {
                conversation_id,
                upload,
            },
            Err(error) => DomainEvent::FileFailed {
                conversation_id,
                upload,
                error,
            },
        });
    }
    queued.close();
    while let Ok((conversation_id, upload)) = queued.try_recv() {
        events.emit(DomainEvent::FileFailed {
            conversation_id,
            upload,
            error: rejected("the session ended"),
        });
    }
}
