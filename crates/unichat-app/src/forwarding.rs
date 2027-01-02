//! Forwarding a message: its chats are chosen in a dialog, and each one that
//! does not get it is named over the window.

use eframe::egui::{
    Align, Align2, Area, Button, Context, Frame, Id, Label, Layout, Margin, Modal, Order, RichText,
    Sense, Stroke, vec2,
};
use unichat_core::{
    BackendError, Conversation, ConversationId, ConversationList, Message, MessageId, Network,
};

use crate::{
    images::Images,
    profiles::{self, CHAT_ROW},
    search, settings, theme,
};

const DIALOG_WIDTH: f32 = 420.0;

#[derive(Default)]
pub(crate) struct Forwarding {
    asking: Option<Asking>,
    /// What is said of each chat a message did not reach.
    failed: Vec<(ConversationId, String)>,
}

/// The message to forward and what was chosen for it.
struct Asking {
    message: Box<Message>,
    search: String,
    chosen: Vec<ConversationId>,
}

impl Forwarding {
    /// Opens the dialog for `message`.
    pub(crate) fn ask(&mut self, message: Box<Message>) {
        self.asking = Some(Asking {
            message,
            search: String::new(),
            chosen: Vec::new(),
        });
    }

    pub(crate) fn is_open(&self) -> bool {
        self.asking.is_some()
    }

    /// Drops the question about a message that was deleted.
    pub(crate) fn forget(&mut self, conversation: &ConversationId, message: &MessageId) {
        let gone = self.asking.as_ref().is_some_and(|asking| {
            asking.message.conversation_id == *conversation && asking.message.id == *message
        });
        if gone {
            self.asking = None;
        }
    }

    /// Keeps that the chat `id`, `chat` when it is known, did not get a
    /// message.
    pub(crate) fn failed(
        &mut self,
        id: &ConversationId,
        chat: Option<&Conversation>,
        error: &BackendError,
    ) {
        let name = chat.map_or("a chat that is gone", |chat| &chat.name);
        let network = match chat.map(|chat| chat.network) {
            Some(Network::WhatsApp) => " on WhatsApp",
            Some(Network::Telegram) => " on Telegram",
            Some(Network::Unknown) | None => "",
        };
        let line = format!("Not forwarded to {name}{network}: {error}");
        self.failed.retain(|(of, _)| of != id);
        self.failed.push((id.clone(), line));
    }

    /// The dialog. Returns the message and its chats once the owner sends it.
    pub(crate) fn show(
        &mut self,
        ctx: &Context,
        conversations: &ConversationList,
        images: &mut Images,
    ) -> Option<(Box<Message>, Vec<ConversationId>)> {
        let asking = self.asking.as_mut()?;
        let colors = theme::colors(&ctx.global_style().visuals);
        let chat_search = Id::unique("forward chats");
        // Before the dialog, which would close on the same Esc.
        search::escape(ctx, chat_search, &mut asking.search);
        let frame = Frame::new()
            .fill(colors.sidebar)
            .stroke(Stroke::new(1.0, colors.outline))
            .corner_radius(theme::DIALOG_RADIUS)
            .inner_margin(Margin::same(22));
        let screen = ctx.content_rect().size();
        let (mut send, mut cancel) = (false, false);
        let modal = Modal::new(Id::unique("forward"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width((screen.x - 32.0).min(DIALOG_WIDTH) - 44.0);
                ui.spacing_mut().item_spacing.y = 10.0;
                ui.spacing_mut().button_padding = vec2(14.0, 6.0);
                settings::control_visuals(ui.visuals_mut());
                let title = RichText::new("Forward to…").font(theme::semibold(18.0));
                ui.label(title.color(colors.text));
                search::field(
                    ui,
                    chat_search,
                    &mut asking.search,
                    "Search chats",
                    "Search chats",
                    None,
                );
                // Shorter in a low window, so that the buttons stay on it.
                let height = (screen.y - 220.0).clamp(2.0 * CHAT_ROW, 8.0 * CHAT_ROW);
                let found = conversations.search(&asking.search);
                profiles::chat_list(ui, &found, &mut asking.chosen, images, height);
                let size = vec2(ui.available_width(), 1.0);
                let (line, _) = ui.allocate_exact_size(size, Sense::hover());
                ui.painter()
                    .hline(line.x_range(), line.center().y, (1.0, colors.line));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let text = RichText::new("Forward").color(colors.on_accent);
                    let button = Button::new(text).fill(colors.accent);
                    send = ui.add_enabled(!asking.chosen.is_empty(), button).clicked();
                    cancel = ui.button("Cancel").clicked();
                });
            });
        if send {
            let asking = self.asking.take()?;
            return Some((asking.message, asking.chosen));
        }
        if cancel || modal.should_close() {
            self.asking = None;
        }
        None
    }

    /// The chats that did not get a message, until dismissed.
    pub(crate) fn show_failures(&mut self, ctx: &Context) {
        if self.failed.is_empty() {
            return;
        }
        let colors = theme::colors(&ctx.global_style().visuals);
        let width = (ctx.content_rect().width() - 48.0).min(DIALOG_WIDTH);
        let mut dismiss = false;
        Area::new(Id::unique("forward failures"))
            .order(Order::Foreground)
            .anchor(Align2::CENTER_TOP, vec2(0.0, 72.0))
            .show(ctx, |ui| {
                Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(width);
                    for (_, line) in &self.failed {
                        let text = RichText::new(line).color(colors.warning);
                        ui.add(Label::new(text).wrap());
                    }
                    dismiss = ui.button("Dismiss").clicked();
                });
            });
        if dismiss {
            self.failed.clear();
            ctx.request_repaint();
        }
    }
}
