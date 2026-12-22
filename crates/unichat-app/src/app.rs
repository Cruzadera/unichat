//! The conversations of an open account. It talks to messaging networks only
//! through [`MessagingBackend`].

use std::sync::{
    Arc,
    mpsc::{self, Receiver},
};

use eframe::egui::{
    Align, CentralPanel, Context, Frame, Label, Layout, Margin, Panel, RichText, TextEdit, Ui,
};
use jiff::Zoned;
use unichat_core::{
    BackendError, ConnectionState, ConversationId, ConversationList, DomainEvent, MessagingBackend,
};

use crate::{accounts::Account, sidebar, theme};

pub(crate) struct UniChatApp {
    user: String,
    has_session: bool,
    notice: Option<String>,
    backend: Box<dyn MessagingBackend>,
    events: Receiver<DomainEvent>,
    connection: ConnectionState,
    conversations: ConversationList,
    query: String,
    selected: Option<ConversationId>,
    log_out_requested: bool,
}

impl UniChatApp {
    /// Starts the account's backend.
    pub(crate) fn new(ctx: &Context, account: Account) -> Result<Self, BackendError> {
        let Account {
            user,
            backend,
            has_session,
            notice,
        } = account;
        let (sender, events) = mpsc::channel();
        let ctx = ctx.clone();
        backend.start(Arc::new(move |event: DomainEvent| {
            // Fails only once the window is gone, when nobody needs the event.
            if sender.send(event).is_ok() {
                ctx.request_repaint();
            }
        }))?;
        Ok(Self {
            user,
            has_session,
            notice,
            backend,
            events,
            connection: ConnectionState::Connecting,
            conversations: ConversationList::default(),
            query: String::new(),
            selected: None,
            log_out_requested: false,
        })
    }

    /// The backend ended the session.
    pub(crate) fn is_signed_out(&self) -> bool {
        self.connection == ConnectionState::SignedOut
    }

    pub(crate) fn wants_to_log_out(&self) -> bool {
        self.log_out_requested
    }

    pub(crate) fn receive_events(&mut self) {
        for event in self.events.try_iter() {
            if let DomainEvent::ConnectionChanged(state) = event {
                self.connection = state;
            }
            self.conversations.apply(&event);
        }
    }

    pub(crate) fn show(&mut self, ui: &mut Ui) {
        Panel::left("sidebar")
            .default_size(340.0)
            .size_range(240.0..=520.0)
            .frame(
                Frame::new()
                    .fill(theme::SIDEBAR)
                    .inner_margin(Margin::same(10)),
            )
            .show(ui, |ui| {
                Panel::bottom("account")
                    .frame(Frame::new().inner_margin(Margin::symmetric(0, 6)))
                    .show(ui, |ui| self.show_account(ui));
                self.show_sidebar(ui);
            });
        CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(theme::CONTENT)
                    .inner_margin(Margin::same(16)),
            )
            .show(ui, |ui| self.show_conversation(ui));
    }

    fn show_account(&mut self, ui: &mut Ui) {
        if let Some(notice) = &self.notice {
            ui.add(Label::new(RichText::new(notice).color(theme::WARNING)).wrap());
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if self.has_session {
                self.log_out_requested |= ui.button("Log out").clicked();
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(Label::new(RichText::new(&self.user).color(theme::MUTED_TEXT)).truncate());
            });
        });
    }

    fn show_sidebar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("UniChat")
                    .font(theme::semibold(20.0))
                    .color(theme::TEXT),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let status = match self.connection {
                    ConnectionState::Connecting => "Connecting…",
                    ConnectionState::Connected => "Connected",
                    ConnectionState::Disconnected => "Disconnected",
                    ConnectionState::SignedOut => "Signed out",
                };
                ui.label(
                    RichText::new(status)
                        .font(theme::regular(12.0))
                        .color(theme::MUTED_TEXT),
                );
            });
        });
        ui.add_space(6.0);
        ui.add(
            TextEdit::singleline(&mut self.query)
                .hint_text("Search by name")
                .font(theme::regular(14.0))
                .margin(Margin::symmetric(10, 8))
                .desired_width(f32::INFINITY),
        );
        ui.add_space(6.0);

        let shown = self.conversations.search(&self.query);
        if shown.is_empty() {
            let text = match self.connection {
                _ if !self.conversations.conversations().is_empty() => "No conversations match",
                ConnectionState::Connecting => "Loading conversations…",
                ConnectionState::Disconnected => "Cannot reach the backend. Trying again…",
                ConnectionState::Connected | ConnectionState::SignedOut => "No conversations yet",
            };
            ui.add_space(24.0);
            ui.vertical_centered(|ui| ui.label(RichText::new(text).color(theme::MUTED_TEXT)));
            return;
        }
        if let Some(clicked) =
            sidebar::conversations(ui, &shown, self.selected.as_ref(), &Zoned::now())
        {
            self.selected = Some(clicked);
        }
    }

    fn show_conversation(&self, ui: &mut Ui) {
        let selected = self
            .conversations
            .conversations()
            .iter()
            .find(|conversation| Some(&conversation.id) == self.selected.as_ref());
        match selected {
            Some(conversation) => {
                ui.heading(
                    RichText::new(&conversation.name)
                        .font(theme::semibold(18.0))
                        .color(theme::TEXT),
                );
                ui.separator();
                ui.centered_and_justified(|ui| {
                    ui.label(
                        RichText::new("Message history is not available yet")
                            .color(theme::MUTED_TEXT),
                    );
                });
            }
            None => {
                ui.centered_and_justified(|ui| {
                    ui.label(RichText::new("Select a conversation").color(theme::MUTED_TEXT));
                });
            }
        }
    }
}

impl Drop for UniChatApp {
    fn drop(&mut self) {
        self.backend.stop();
    }
}

#[cfg(test)]
mod tests;
