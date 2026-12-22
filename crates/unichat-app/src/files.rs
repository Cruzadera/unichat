//! Attachments opened with the application the desktop chooses for them: the
//! file is downloaded, kept while its message is, and handed to the portal.

use std::{
    collections::{HashMap, HashSet},
    fs::File,
    path::{Path, PathBuf},
    sync::{
        Arc, OnceLock,
        mpsc::{Receiver, Sender, channel},
    },
    thread,
};

use eframe::egui::Context;
use unichat_core::{Attachment, AttachmentId, ConversationId, Message, MessageId};
use unichat_store::Downloads;

/// Opens a file with what the desktop has for it.
pub(crate) trait Opener: Send + Sync {
    fn open(&self, path: &Path) -> bool;
}

/// What UniChat hands to the desktop. Anything else, programs and launchers
/// among them, is not opened: the name and the bytes come from someone else.
const OPENED: [&str; 37] = [
    "3gp", "7z", "aac", "avi", "bmp", "csv", "doc", "docx", "epub", "flac", "gif", "gz", "ics",
    "jpeg", "jpg", "m4a", "md", "mkv", "mov", "mp3", "mp4", "odp", "ods", "odt", "ogg", "opus",
    "pdf", "png", "ppt", "pptx", "rtf", "txt", "vcf", "wav", "webm", "webp", "xls",
];
const OPENED_TOO: [&str; 3] = ["xlsx", "zip", "tar"];
const VIDEO: [&str; 6] = ["3gp", "avi", "mkv", "mov", "mp4", "webm"];

fn extension(name: &str) -> String {
    let name = unichat_store::safe_name(name);
    let end = name.rsplit_once('.').map_or("", |(_, end)| end);
    end.to_ascii_lowercase()
}

pub(crate) fn can_open(name: &str) -> bool {
    let end = extension(name);
    OPENED.contains(&end.as_str()) || OPENED_TOO.contains(&end.as_str())
}

pub(crate) fn is_video(name: &str) -> bool {
    VIDEO.contains(&extension(name).as_str())
}

/// The desktop portal, which also works from inside a sandbox.
pub(crate) struct Portal;

impl Opener for Portal {
    fn open(&self, path: &Path) -> bool {
        let Ok(file) = File::open(path) else {
            return false;
        };
        // Kept: the portal drops what a caller asked for when it leaves.
        static BUS: OnceLock<Option<zbus::blocking::Connection>> = OnceLock::new();
        let bus = BUS.get_or_init(|| zbus::blocking::Connection::session().ok());
        bus.as_ref().is_some_and(|bus| {
            let options: HashMap<&str, zbus::zvariant::Value<'_>> = HashMap::new();
            bus.call_method(
                Some("org.freedesktop.portal.Desktop"),
                "/org/freedesktop/portal/desktop",
                Some("org.freedesktop.portal.OpenURI"),
                "OpenFile",
                &("", zbus::zvariant::Fd::from(&file), options),
            )
            .is_ok()
        })
    }
}

/// Where an attachment stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Status {
    #[default]
    Idle,
    Downloading,
    Failed,
}

struct Asked {
    conversation: ConversationId,
    message: MessageId,
    name: String,
}

pub(crate) struct Files {
    /// `None` opens nothing.
    pub(crate) store: Option<Downloads>,
    pub(crate) opener: Arc<dyn Opener>,
    asked: HashMap<AttachmentId, Asked>,
    failed: HashSet<AttachmentId>,
    results: Receiver<(AttachmentId, bool)>,
    reporter: Sender<(AttachmentId, bool)>,
}

impl Default for Files {
    fn default() -> Self {
        let (reporter, results) = channel();
        Self {
            store: None,
            opener: Arc::new(Portal),
            asked: HashMap::new(),
            failed: HashSet::new(),
            results,
            reporter,
        }
    }
}

impl Files {
    pub(crate) fn status(&self, id: &AttachmentId) -> Status {
        if self.asked.contains_key(id) {
            Status::Downloading
        } else if self.failed.contains(id) {
            Status::Failed
        } else {
            Status::Idle
        }
    }

    /// Opens what was kept; otherwise says that it has to be downloaded.
    pub(crate) fn open(
        &mut self,
        ctx: &Context,
        message: &Message,
        attachment: &Attachment,
    ) -> bool {
        let id = &attachment.id;
        if !can_open(&attachment.file_name) {
            return false;
        }
        if self.asked.contains_key(id) {
            return false;
        }
        self.failed.remove(id);
        let Some(store) = &self.store else {
            self.failed.insert(id.clone());
            return false;
        };
        let name = &attachment.file_name;
        if let Some(path) = store.find(&message.conversation_id, &message.id, name) {
            self.hand_over(ctx, id.clone(), path);
            return false;
        }
        let asked = Asked {
            conversation: message.conversation_id.clone(),
            message: message.id.clone(),
            name: name.clone(),
        };
        self.asked.insert(id.clone(), asked);
        true
    }

    /// Keeps and opens what was asked for; other bytes are not for here.
    pub(crate) fn loaded(&mut self, ctx: &Context, id: &AttachmentId, bytes: &Arc<[u8]>) {
        let Some(asked) = self.asked.remove(id) else {
            return;
        };
        let Some(store) = self.store.clone() else {
            return;
        };
        let (opener, reporter) = (self.opener.clone(), self.reporter.clone());
        let (id, bytes, ctx) = (id.clone(), bytes.clone(), ctx.clone());
        thread::spawn(move || {
            let written = store.write(&asked.conversation, &asked.message, &asked.name, &bytes);
            let opened = match written {
                Ok(Some(path)) => opener.open(&path),
                // Its message was deleted meanwhile: nothing to report.
                Ok(None) => true,
                Err(_) => false,
            };
            if reporter.send((id, opened)).is_ok() {
                ctx.request_repaint();
            }
        });
    }

    fn hand_over(&self, ctx: &Context, id: AttachmentId, path: PathBuf) {
        let (opener, reporter) = (self.opener.clone(), self.reporter.clone());
        let ctx = ctx.clone();
        thread::spawn(move || {
            if reporter.send((id, opener.open(&path))).is_ok() {
                ctx.request_repaint();
            }
        });
    }

    pub(crate) fn failed(&mut self, id: &AttachmentId) {
        if self.asked.remove(id).is_some() {
            self.failed.insert(id.clone());
        }
    }

    /// Takes in what could not be opened; call it before drawing.
    pub(crate) fn begin_frame(&mut self) {
        for (id, opened) in self.results.try_iter() {
            if !opened {
                self.failed.insert(id);
            }
        }
    }

    /// Removes what was kept of a deleted message.
    pub(crate) fn forget(&mut self, conversation: &ConversationId, message: &MessageId) {
        self.asked
            .retain(|_, a| a.conversation != *conversation || a.message != *message);
        if let Some(store) = &self.store {
            // What stays is private to the owner; there is nobody to tell.
            let _ = store.remove_message(conversation, message);
        }
    }
}
