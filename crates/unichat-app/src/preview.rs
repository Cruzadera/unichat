//! One image over the whole window, from the original attachment, with the
//! choice of saving it.

use std::{
    fs,
    path::PathBuf,
    sync::{
        Arc,
        mpsc::{Receiver, TryRecvError, channel},
    },
    thread,
};

use eframe::egui::{
    Align, Button, Color32, ColorImage, Context, Frame, Id, Label, Layout, Modal, Pos2, Rect,
    RichText, Role, Sense, TextureHandle, TextureOptions, Ui, UiBuilder, Vec2, WidgetInfo, pos2,
    vec2,
};
use unichat_core::{Attachment, AttachmentId, ConversationId, Message, MessageId};
use unichat_store::safe_name;

use crate::{images, theme};

/// The longest side drawn: enough for a large screen, and bounded in memory.
const MAX_SIDE: usize = 4096;
/// Left of the backdrop around the preview, to click outside it.
const MARGIN: f32 = 32.0;

/// Asks the owner where to save a file of this name; it may block.
pub(crate) type Saver = Arc<dyn Fn(&str) -> Option<PathBuf> + Send + Sync>;

enum Picture {
    Loading,
    Decoding(Receiver<Option<ColorImage>>),
    Ready(TextureHandle),
    /// Why there is nothing to show.
    Failed(&'static str),
}

struct Shown {
    conversation: ConversationId,
    message: MessageId,
    attachment: AttachmentId,
    name: String,
    /// The original, once downloaded: what is shown and saved.
    bytes: Option<Arc<[u8]>>,
    picture: Picture,
    /// Answers whether saving worked, or nothing was chosen.
    saving: Option<Receiver<bool>>,
    not_saved: bool,
    /// The keyboard has yet to be brought to the preview.
    focus: bool,
}

pub(crate) struct Preview {
    pub(crate) saver: Saver,
    shown: Option<Shown>,
}

impl Default for Preview {
    fn default() -> Self {
        Self {
            // The desktop's own dialog, through its portal.
            saver: Arc::new(|name| rfd::FileDialog::new().set_file_name(name).save_file()),
            shown: None,
        }
    }
}

impl Preview {
    /// The bytes of the attachment have to be asked for.
    pub(crate) fn open(&mut self, message: &Message, attachment: &Attachment) {
        self.shown = Some(Shown {
            conversation: message.conversation_id.clone(),
            message: message.id.clone(),
            attachment: attachment.id.clone(),
            name: safe_name(&attachment.file_name),
            bytes: None,
            picture: Picture::Loading,
            saving: None,
            not_saved: false,
            focus: true,
        });
    }

    pub(crate) fn is_open(&self) -> bool {
        self.shown.is_some()
    }

    pub(crate) fn conversation(&self) -> Option<&ConversationId> {
        self.shown.as_ref().map(|shown| &shown.conversation)
    }

    pub(crate) fn close(&mut self) {
        self.shown = None;
    }

    /// Decodes the original, when it is the one being waited for.
    pub(crate) fn loaded(&mut self, ctx: &Context, id: &AttachmentId, bytes: &Arc<[u8]>) {
        let Some(shown) = self.waiting_for(id) else {
            return;
        };
        shown.bytes = Some(bytes.clone());
        let side = ctx.input(|input| input.max_texture_side).min(MAX_SIDE);
        let side = u32::try_from(side).unwrap_or(u32::MAX);
        let (decoder, decoded) = channel();
        let (bytes, ctx) = (bytes.clone(), ctx.clone());
        thread::spawn(move || {
            if decoder.send(images::decode_source(&bytes, side)).is_ok() {
                ctx.request_repaint();
            }
        });
        shown.picture = Picture::Decoding(decoded);
    }

    pub(crate) fn failed(&mut self, id: &AttachmentId) {
        if let Some(shown) = self.waiting_for(id) {
            shown.picture = Picture::Failed("This image could not be loaded.");
        }
    }

    fn waiting_for(&mut self, id: &AttachmentId) -> Option<&mut Shown> {
        let shown = self.shown.as_mut()?;
        let waiting = shown.attachment == *id && matches!(shown.picture, Picture::Loading);
        waiting.then_some(shown)
    }

    /// Closes the preview of a deleted message.
    pub(crate) fn forget(&mut self, conversation: &ConversationId, message: &MessageId) {
        let deleted = |s: &Shown| s.conversation == *conversation && s.message == *message;
        if self.shown.as_ref().is_some_and(deleted) {
            self.close();
        }
    }

    /// Draws it over everything else; call it after the rest.
    pub(crate) fn show(&mut self, ctx: &Context) {
        let Some(shown) = &mut self.shown else {
            return;
        };
        shown.receive(ctx);
        let room = ctx.content_rect().size() - Vec2::splat(2.0 * MARGIN);
        let (mut save, mut close) = (false, false);
        let modal = Modal::new(Id::unique("preview"))
            .frame(Frame::new())
            .backdrop_color(Color32::from_black_alpha(230))
            .show(ctx, |ui| {
                // Takes the clicks that nothing inside does.
                let around = ui.scope_builder(UiBuilder::new().sense(Sense::CLICK), |ui| {
                    ui.set_min_size(room);
                    ui.set_max_size(room);
                    shown.bar(ui, &mut save, &mut close);
                    shown.image(ui);
                });
                close |= around.response.clicked();
            });
        if save {
            shown.save(ctx, self.saver.clone());
        }
        if close || modal.should_close() {
            self.close();
        }
    }
}

impl Shown {
    fn receive(&mut self, ctx: &Context) {
        if let Picture::Decoding(decoded) = &self.picture {
            match decoded.try_recv() {
                Ok(Some(picture)) => {
                    let texture = ctx.load_texture("preview", picture, TextureOptions::LINEAR);
                    self.picture = Picture::Ready(texture);
                }
                Err(TryRecvError::Empty) => {}
                Ok(None) | Err(TryRecvError::Disconnected) => {
                    self.picture = Picture::Failed("This image cannot be shown.");
                }
            }
        }
        if let Some(saving) = &self.saving {
            match saving.try_recv() {
                Err(TryRecvError::Empty) => {}
                saved => {
                    self.not_saved = saved != Ok(true);
                    self.saving = None;
                }
            }
        }
    }

    fn bar(&mut self, ui: &mut Ui, save: &mut bool, close: &mut bool) {
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            let button = ui.button("Close");
            if std::mem::take(&mut self.focus) {
                button.request_focus();
            }
            *close |= button.clicked();
            let ready = self.bytes.is_some() && self.saving.is_none();
            let download = ui.add_enabled(ready, Button::new("Download"));
            if !ready {
                // A disabled button would let the click through, closing all.
                ui.interact(download.rect, ui.scope_id().with("waiting"), Sense::CLICK);
            }
            *save = download.clicked();
            if self.not_saved {
                let text = RichText::new("Could not save the file.").color(theme::WARNING);
                ui.label(text);
            }
            ui.add(Label::new(RichText::new(&self.name).color(theme::TEXT)).truncate());
        });
    }

    /// The picture as large as it fits, or what there is instead of it.
    fn image(&self, ui: &mut Ui) {
        let area = ui.available_rect_before_wrap();
        let note = match &self.picture {
            Picture::Loading | Picture::Decoding(_) => "Loading original…",
            Picture::Failed(reason) => reason,
            Picture::Ready(texture) => {
                let size = texture.resolution_vec2();
                let scale = (area.width() / size.x).min(area.height() / size.y);
                let fitted = Rect::from_center_size(area.center(), size * scale);
                // Takes its own clicks, so that they do not close the preview.
                let response = ui.allocate_rect(fitted, Sense::CLICK);
                let name = format!("Preview: {}", self.name);
                response.widget_info(|| WidgetInfo::labeled(Role::Image, true, &name));
                let whole = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
                ui.painter()
                    .image(texture.id(), fitted, whole, Color32::WHITE);
                return;
            }
        };
        let line = Rect::from_center_size(area.center(), vec2(area.width(), 20.0));
        let text = RichText::new(note).color(theme::TEXT);
        ui.put(line, Label::new(text));
    }

    /// Asks where, then writes the original there, without stopping the window.
    fn save(&mut self, ctx: &Context, saver: Saver) {
        let Some(bytes) = self.bytes.clone() else {
            return;
        };
        let (saved, saving) = channel();
        let (name, ctx) = (self.name.clone(), ctx.clone());
        thread::spawn(move || {
            // Choosing nothing is not a failure.
            let done = saver(&name).is_none_or(|path| fs::write(path, &bytes).is_ok());
            if saved.send(done).is_ok() {
                ctx.request_repaint();
            }
        });
        self.saving = Some(saving);
        self.not_saved = false;
    }
}
