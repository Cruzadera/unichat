//! Files on their way out: those chosen and not yet sent, those being
//! uploaded, and those that could not be.

mod paste;
mod previews;

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{Receiver, Sender, channel},
    },
    thread,
};

use eframe::egui::{Context, Image, Label, RichText, Role, ScrollArea, Sense, Ui, Vec2};
use tempfile::TempDir;
use unichat_core::{BackendError, ConversationId, UPLOAD_LIMIT, Upload};

use crate::{composer, theme};
use previews::Previews;

const MAX_HEIGHT: f32 = 120.0;
const PREVIEW: f32 = 40.0;

/// Asks the owner for files; it may block.
pub(crate) type Picker = Arc<dyn Fn() -> Vec<PathBuf> + Send + Sync>;

struct Failed {
    conversation: ConversationId,
    upload: Upload,
    error: BackendError,
}

pub(crate) struct Attach {
    pub(crate) picker: Picker,
    pub(crate) clipboard: paste::Copied,
    /// The pictures pasted and still to be sent, deleted when dropped.
    pasted: Vec<TempDir>,
    /// A paste arrived since Ctrl+V was last let go of.
    pasting: bool,
    /// Where a pasted picture could not be written down.
    unpasted: Option<ConversationId>,
    previews: Previews,
    /// Chosen in each conversation, to be sent with its next message.
    chosen: Vec<(ConversationId, PathBuf)>,
    sending: Vec<(ConversationId, Upload)>,
    failed: Vec<Failed>,
    picking: bool,
    picks: Receiver<(ConversationId, Vec<PathBuf>)>,
    picked: Sender<(ConversationId, Vec<PathBuf>)>,
}

impl Default for Attach {
    fn default() -> Self {
        let (picked, picks) = channel();
        Self {
            // The desktop's own dialog, through its portal.
            picker: Arc::new(|| rfd::FileDialog::new().pick_files().unwrap_or_default()),
            clipboard: paste::desktop(),
            pasted: Vec::new(),
            pasting: false,
            unpasted: None,
            previews: Previews::default(),
            chosen: Vec::new(),
            sending: Vec::new(),
            failed: Vec::new(),
            picking: false,
            picks,
            picked,
        }
    }
}

fn name(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    unichat_store::safe_name(&name.to_string_lossy())
}

impl Attach {
    /// Opens the dialog, without stopping the window.
    pub(crate) fn pick(&mut self, ctx: &Context, conversation: &ConversationId) {
        if std::mem::replace(&mut self.picking, true) {
            return;
        }
        let (picker, picked) = (self.picker.clone(), self.picked.clone());
        let (conversation, ctx) = (conversation.clone(), ctx.clone());
        thread::spawn(move || {
            if picked.send((conversation, picker())).is_ok() {
                ctx.request_repaint();
            }
        });
    }

    pub(crate) fn add(&mut self, conversation: &ConversationId, path: PathBuf) {
        // Said at once; the backend checks again as it reads.
        let large = path.metadata().is_ok_and(|data| data.len() > UPLOAD_LIMIT);
        if large {
            let upload = Upload {
                path,
                caption: String::new(),
                mentions: Vec::new(),
                reply_to: None,
            };
            let error = format!("larger than {} MB", UPLOAD_LIMIT >> 20);
            // It was never on its way: one that is stays listed as such.
            self.failed.push(Failed {
                conversation: conversation.clone(),
                upload,
                error: BackendError::Rejected(error),
            });
        } else {
            let chosen = (conversation.clone(), path);
            if !self.chosen.contains(&chosen) {
                self.chosen.push(chosen);
            }
        }
    }

    pub(crate) fn has_chosen(&self, conversation: &ConversationId) -> bool {
        self.chosen.iter().any(|(of, _)| of == conversation)
    }

    /// Takes the chosen files to send them.
    pub(crate) fn take(&mut self, conversation: &ConversationId) -> Vec<PathBuf> {
        let chosen = std::mem::take(&mut self.chosen).into_iter();
        let (taken, kept): (Vec<_>, _) = chosen.partition(|(of, _)| of == conversation);
        self.chosen = kept;
        taken.into_iter().map(|(_, path)| path).collect()
    }

    pub(crate) fn sending(&mut self, conversation: ConversationId, upload: Upload) {
        self.sending.push((conversation, upload));
    }

    fn done(&mut self, conversation: &ConversationId, upload: &Upload) {
        let sent = |(of, u): &(ConversationId, Upload)| of == conversation && u == upload;
        if let Some(at) = self.sending.iter().position(sent) {
            self.sending.remove(at);
        }
        self.prune();
    }

    pub(crate) fn sent(&mut self, conversation: &ConversationId, upload: &Upload) {
        self.done(conversation, upload);
    }

    pub(crate) fn failed(
        &mut self,
        conversation: ConversationId,
        upload: Upload,
        error: BackendError,
    ) {
        // Listed again before what is not needed is deleted.
        self.failed.push(Failed {
            conversation: conversation.clone(),
            upload: upload.clone(),
            error,
        });
        self.done(&conversation, &upload);
    }

    /// Shows the files of `conversation`; returns one to send again.
    pub(crate) fn show(&mut self, ui: &mut Ui, conversation: &ConversationId) -> Option<Upload> {
        let colors = theme::colors(ui.visuals());
        for (conversation, paths) in self.picks.try_iter().collect::<Vec<_>>() {
            self.picking = false;
            for path in paths {
                self.add(&conversation, path);
            }
        }
        // Here, not on removal: a file taken to be sent is listed again only
        // after this.
        self.prune();
        let shown = self.chosen.iter().filter(|(of, _)| of == conversation);
        let shown: Vec<_> = shown
            .map(|(_, path)| path)
            .filter(|p| paste::is_image(p))
            .collect();
        self.previews.update(ui.ctx(), &shown);
        if self.unpasted.as_ref() == Some(conversation) {
            let text = "The pasted image could not be saved";
            ui.label(RichText::new(text).color(colors.warning));
        }
        let (mut resend, mut discard, mut remove) = (None, None, None);
        ScrollArea::vertical()
            .id_salt("files")
            .max_height(MAX_HEIGHT)
            .show(ui, |ui| {
                let failed = self.failed.iter().enumerate();
                for (index, failed) in failed.filter(|(_, f)| f.conversation == *conversation) {
                    let name = name(&failed.upload.path);
                    let text = format!("Not sent ({}): {name}", failed.error);
                    ui.add(Label::new(RichText::new(text).color(colors.warning)).truncate());
                    // Seen before it is sent again or thrown away.
                    if !failed.upload.caption.is_empty() {
                        let caption = format!("Caption: {}", failed.upload.caption);
                        ui.add(Label::new(caption).truncate());
                    }
                    ui.horizontal(|ui| {
                        if ui.button("Try again").clicked() {
                            resend = Some(index);
                        }
                        if ui.button("Discard file").clicked() {
                            discard = Some(index);
                        }
                    });
                }
                for (of, upload) in &self.sending {
                    if of == conversation {
                        let text = format!("Sending {}…", name(&upload.path));
                        ui.label(RichText::new(text).color(colors.muted_text));
                    }
                }
            });
        // Apart from the rest, so that nothing pushes it out of sight: it goes
        // with the next message.
        let chosen = self.chosen.iter().enumerate();
        let chosen: Vec<_> = chosen.filter(|(_, (of, _))| of == conversation).collect();
        if !chosen.is_empty() {
            let count = chosen.len();
            let noun = if count == 1 { "file" } else { "files" };
            ui.label(RichText::new(format!("{count} {noun} to send")).color(colors.accent));
            ScrollArea::vertical()
                .id_salt("chosen")
                .max_height(MAX_HEIGHT)
                .show(ui, |ui| {
                    for (index, (_, path)) in chosen {
                        ui.horizontal(|ui| {
                            if ui.button("Remove").clicked() {
                                remove = Some(index);
                            }
                            if let Some(texture) = self.previews.get(path) {
                                let image = Image::new(texture)
                                    .max_size(Vec2::splat(PREVIEW))
                                    .sense(Sense::hover());
                                let response = ui.add(image);
                                let label = format!("Preview of {}", name(path));
                                composer::name(ui, &response, Role::Image, &label);
                            }
                            let text = format!("To send: {}", name(path));
                            ui.add(Label::new(text).truncate());
                        });
                    }
                });
        }
        if let Some(index) = remove {
            self.chosen.remove(index);
            ui.ctx().request_repaint();
        }
        if let Some(index) = discard {
            self.failed.remove(index);
        }
        resend.map(|index| self.failed.remove(index).upload)
    }
}
