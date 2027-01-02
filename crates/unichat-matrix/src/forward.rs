//! Forwarding. Matrix has no event for it, so what a message carries is sent
//! again, and its files stay where the backend keeps them.

use serde_json::{Map, Value, json};

use crate::{api::ApiError, room::without_quote};

/// What the WhatsApp bridge reads to say that a message was forwarded, sending
/// its `content`. The others send the event's own.
pub(crate) const FORWARDED: &str = "org.matrix.msc4553.forwarded";

/// What ties a message to its own conversation.
const LEFT_BEHIND: [&str; 5] = [
    "m.relates_to",
    "m.new_content",
    "external_url",
    "com.beeper.disappearing_timer",
    "com.beeper.per_message_profile",
];

/// What the Telegram bridge puts before a message that had been forwarded.
const HEADER: &str = "Forwarded message from ";

type Content = Map<String, Value>;

/// The type and content of the copy of `event`. `edited` is the text it shows,
/// when that is not the one first sent.
pub(crate) fn copy(event: &Value, edited: Option<&str>) -> Result<(&'static str, Value), ApiError> {
    let kind = match event["type"].as_str() {
        Some("m.room.message") => "m.room.message",
        Some("m.sticker") => "m.sticker",
        _ => {
            return Err(ApiError::Unsendable(
                "this kind of message cannot be forwarded",
            ));
        }
    };
    let content = event["content"].as_object().filter(|c| !c.is_empty());
    let mut content = content
        .cloned()
        .ok_or(ApiError::Unsendable("the message was deleted"))?;
    if content.contains_key("com.beeper.view_limited") {
        return Err(ApiError::Unsendable(
            "a message to be seen once cannot be forwarded",
        ));
    }
    let answered = event["content"]["m.relates_to"]["m.in_reply_to"].is_object();
    let mut forwarded = content.remove(FORWARDED);
    let original = forwarded
        .as_mut()
        .and_then(|forwarded| forwarded.get_mut("content"))
        .map(Value::take);
    match original {
        // The bridge wrapped what was sent in a header of its own.
        Some(Value::Object(original)) => {
            for field in ["body", "format", "formatted_body", "filename"] {
                content.remove(field);
            }
            content.extend(original);
        }
        _ => without_header(&mut content),
    }
    if answered {
        without_reply(&mut content);
    }
    for field in LEFT_BEHIND {
        content.remove(field);
    }
    if let Some(text) = edited {
        rewrite(&mut content, text);
    }
    // Nobody of the other conversation is to be told.
    content.insert("m.mentions".into(), json!({}));
    let sent = content.clone();
    content.insert(FORWARDED.into(), json!({"content": sent}));
    Ok((kind, Value::Object(content)))
}

fn string<'a>(content: &'a Content, field: &str) -> &'a str {
    content
        .get(field)
        .and_then(Value::as_str)
        .unwrap_or_default()
}

/// Replaces the text, or the caption of a file, which keeps its name.
fn rewrite(content: &mut Content, text: &str) {
    for field in [
        "format",
        "formatted_body",
        "com.beeper.linkpreviews",
        "m.url_previews",
    ] {
        content.remove(field);
    }
    let mut body = text.to_owned();
    if content.contains_key("url") {
        let name = match string(content, "filename") {
            "" => string(content, "body"),
            name => name,
        }
        .to_owned();
        if body.is_empty() {
            body.clone_from(&name);
        }
        content.insert("filename".into(), name.into());
    }
    content.insert("body".into(), body.into());
}

/// Takes the copy of the answered message off the text.
fn without_reply(content: &mut Content) {
    let body = without_quote(string(content, "body").to_owned());
    content.insert("body".into(), body.into());
    let formatted = string(content, "formatted_body");
    if let Some((_, said)) = formatted
        .strip_prefix("<mx-reply>")
        .and_then(|rest| rest.split_once("</mx-reply>"))
    {
        let said = said.to_owned();
        content.insert("formatted_body".into(), said.into());
    }
}

/// Takes off the header the Telegram bridge wrote, so that it is not sent on as
/// text. The same words written by someone have no quote after them.
fn without_header(content: &mut Content) {
    let body = string(content, "body");
    let formatted = string(content, "formatted_body");
    if !body.starts_with(HEADER) || !formatted.starts_with(HEADER) {
        return;
    }
    let quoted = formatted
        .split_once("<br><blockquote data-telegram-forward>")
        .and_then(|(_, quoted)| quoted.strip_suffix("</blockquote>"))
        .map(str::to_owned);
    let is_file = content.contains_key("url");
    // A file without a caption gets the header alone.
    if quoted.is_none() && !is_file {
        return;
    }
    let said: Vec<&str> = body
        .lines()
        .skip(1)
        .filter_map(|line| line.strip_prefix('>'))
        .map(|line| line.strip_prefix(' ').unwrap_or(line))
        .collect();
    let mut said = said.join("\n");
    if said.is_empty() && is_file {
        said = string(content, "filename").to_owned();
    }
    content.insert("body".into(), said.into());
    match quoted {
        Some(quoted) => {
            content.insert("formatted_body".into(), quoted.into());
        }
        None => {
            content.remove("format");
            content.remove("formatted_body");
        }
    }
}
