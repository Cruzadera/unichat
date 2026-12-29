//! Attachments saved where the owner chooses: the desktop's save dialog first,
//! then the bytes, written as a whole and never executable.

use std::{
    collections::HashMap,
    ffi::OsString,
    fs::{self, OpenOptions, Permissions},
    io::{self, Write},
    os::unix::{
        ffi::{OsStrExt, OsStringExt},
        fs::{OpenOptionsExt, PermissionsExt},
    },
    path::{Path, PathBuf},
    process,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc::{Receiver, Sender, channel},
    },
    thread,
};

use eframe::egui::Context;
use unichat_core::{AttachmentId, ConversationId, Message, MessageId};
use unichat_store::safe_name;

/// Asks the owner where to save a file of this name, starting in the folder
/// given; it may block. An existing file is only chosen once confirmed.
pub(crate) type Saver = Arc<dyn Fn(&str, Option<&Path>) -> Option<PathBuf> + Send + Sync>;

/// Where a download stands, once there is something to say about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Status {
    Downloading,
    Failed,
}

enum Stage {
    /// The dialog is open; holds the original when it is already here.
    Choosing(Option<Arc<[u8]>>),
    Fetching(PathBuf),
    Writing(PathBuf),
    Failed,
}

struct Saving {
    conversation: ConversationId,
    message: MessageId,
    /// Tells the answers of this download from those of an earlier one.
    turn: u64,
    stage: Stage,
}

enum Answer {
    Chosen(Option<PathBuf>),
    Written(bool),
}

pub(crate) struct Saves {
    pub(crate) saver: Saver,
    /// Keeps the last folder used; `None` keeps it for this run only.
    path: Option<PathBuf>,
    folder: Option<PathBuf>,
    saving: HashMap<AttachmentId, Saving>,
    turns: u64,
    answers: Receiver<(AttachmentId, u64, Answer)>,
    reporter: Sender<(AttachmentId, u64, Answer)>,
}

impl Saves {
    pub(crate) fn load(path: Option<PathBuf>) -> Self {
        let folder = path
            .as_ref()
            .and_then(|path| fs::read(path).ok())
            .filter(|saved| !saved.is_empty())
            .map(|saved| PathBuf::from(OsString::from_vec(saved)));
        let (reporter, answers) = channel();
        Self {
            // The desktop's own dialog, through its portal.
            saver: Arc::new(|name, folder| {
                let mut dialog = rfd::FileDialog::new().set_file_name(name);
                if let Some(folder) = folder.filter(|folder| folder.is_dir()) {
                    dialog = dialog.set_directory(folder);
                }
                dialog.save_file()
            }),
            path,
            folder,
            saving: HashMap::new(),
            turns: 0,
            answers,
            reporter,
        }
    }

    pub(crate) fn status(&self, id: &AttachmentId) -> Option<Status> {
        match self.saving.get(id)?.stage {
            // The dialog says it by itself.
            Stage::Choosing(_) => None,
            Stage::Fetching(_) | Stage::Writing(_) => Some(Status::Downloading),
            Stage::Failed => Some(Status::Failed),
        }
    }

    /// Whether another download of it cannot start yet.
    pub(crate) fn busy(&self, id: &AttachmentId) -> bool {
        let stage = self.saving.get(id).map(|saving| &saving.stage);
        !matches!(stage, None | Some(Stage::Failed))
    }

    /// Asks where to save an attachment of `message`, without stopping the
    /// window. `bytes` spares downloading an original already here.
    pub(crate) fn ask(
        &mut self,
        ctx: &Context,
        message: &Message,
        id: &AttachmentId,
        name: &str,
        bytes: Option<Arc<[u8]>>,
    ) {
        if self.busy(id) {
            return;
        }
        self.turns += 1;
        let saving = Saving {
            conversation: message.conversation_id.clone(),
            message: message.id.clone(),
            turn: self.turns,
            stage: Stage::Choosing(bytes),
        };
        self.saving.insert(id.clone(), saving);
        let (saver, reporter) = (self.saver.clone(), self.reporter.clone());
        let (name, folder) = (safe_name(name), self.folder.clone());
        let (id, turn, ctx) = (id.clone(), self.turns, ctx.clone());
        thread::spawn(move || {
            let chosen = saver(&name, folder.as_deref());
            if reporter.send((id, turn, Answer::Chosen(chosen))).is_ok() {
                ctx.request_repaint();
            }
        });
    }

    /// Takes in what was chosen and written, and says what has to be
    /// downloaded; call it before drawing.
    pub(crate) fn begin_frame(&mut self, ctx: &Context) -> Vec<AttachmentId> {
        let mut wanted = Vec::new();
        while let Ok((id, turn, answer)) = self.answers.try_recv() {
            // The dialog cannot ask about a file that is not there yet.
            let taken = matches!(&answer, Answer::Chosen(Some(target)) if self.taken(target));
            let Some(saving) = self.saving.get_mut(&id).filter(|s| s.turn == turn) else {
                continue;
            };
            match answer {
                // Choosing nothing is not a failure.
                Answer::Chosen(None) | Answer::Written(true) => {
                    self.saving.remove(&id);
                }
                Answer::Written(false) => saving.stage = Stage::Failed,
                Answer::Chosen(Some(_)) if taken => saving.stage = Stage::Failed,
                Answer::Chosen(Some(target)) => {
                    let here = match &mut saving.stage {
                        Stage::Choosing(bytes) => bytes.take(),
                        _ => None,
                    };
                    saving.stage = Stage::Fetching(target.clone());
                    match here {
                        Some(bytes) => self.write(ctx, &id, &bytes),
                        None => wanted.push(id),
                    }
                    self.remember(target.parent());
                }
            }
        }
        wanted
    }

    /// Whether another download is on its way to `target`.
    fn taken(&self, target: &Path) -> bool {
        self.saving.values().any(|saving| {
            matches!(&saving.stage, Stage::Fetching(held) | Stage::Writing(held) if held == target)
        })
    }

    pub(crate) fn loaded(&mut self, ctx: &Context, id: &AttachmentId, bytes: &Arc<[u8]>) {
        self.write(ctx, id, bytes);
    }

    pub(crate) fn failed(&mut self, id: &AttachmentId) {
        if let Some(saving) = self.saving.get_mut(id)
            && matches!(saving.stage, Stage::Fetching(_))
        {
            saving.stage = Stage::Failed;
        }
    }

    /// Drops the downloads of a deleted message.
    pub(crate) fn forget(&mut self, conversation: &ConversationId, message: &MessageId) {
        self.saving
            .retain(|_, s| s.conversation != *conversation || s.message != *message);
    }

    fn write(&mut self, ctx: &Context, id: &AttachmentId, bytes: &Arc<[u8]>) {
        let Some(saving) = self.saving.get_mut(id) else {
            return;
        };
        let Stage::Fetching(target) = &saving.stage else {
            return;
        };
        let target = target.clone();
        saving.stage = Stage::Writing(target.clone());
        let (reporter, turn) = (self.reporter.clone(), saving.turn);
        let (id, bytes, ctx) = (id.clone(), bytes.clone(), ctx.clone());
        thread::spawn(move || {
            let done = write_whole(&target, &bytes).is_ok();
            if reporter.send((id, turn, Answer::Written(done))).is_ok() {
                ctx.request_repaint();
            }
        });
    }

    fn remember(&mut self, folder: Option<&Path>) {
        let Some(folder) = folder else {
            return;
        };
        self.folder = Some(folder.to_owned());
        if let Some(path) = &self.path {
            // Only where the next dialog starts: not worth a warning.
            let _ = path
                .parent()
                .map_or(Ok(()), fs::create_dir_all)
                .and_then(|()| fs::write(path, folder.as_os_str().as_bytes()));
        }
    }
}

/// Puts `bytes` at `target` as a whole, or leaves what was there. The file is
/// a new one, never executable, and no more open than the one it replaces.
fn write_whole(target: &Path, bytes: &[u8]) -> io::Result<()> {
    static PARTIALS: AtomicU64 = AtomicU64::new(0);
    let n = PARTIALS.fetch_add(1, Ordering::Relaxed);
    let partial = target.with_file_name(format!(".unichat-{}-{n}.part", process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o666)
        .open(&partial)?;
    let kept = fs::metadata(target).map_or(Ok(()), |old| {
        let mode = old.permissions().mode() & 0o666;
        file.set_permissions(Permissions::from_mode(mode))
    });
    let written = kept
        .and_then(|()| file.write_all(bytes))
        .and_then(|()| file.sync_all())
        .and_then(|()| fs::rename(&partial, target));
    if written.is_err() {
        let _ = fs::remove_file(&partial);
    }
    written
}
