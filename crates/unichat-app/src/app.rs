//! The window's state and layout. It talks to messaging networks only
//! through [`MessagingBackend`].

use std::sync::{
    Arc,
    mpsc::{self, Receiver},
};

use eframe::egui::{
    Align, CentralPanel, Context, Frame, Layout, Margin, Panel, RichText, TextEdit, Ui,
};
use jiff::Zoned;
use unichat_core::{
    BackendError, ConnectionState, ConversationId, ConversationList, DomainEvent, MessagingBackend,
};

use crate::{sidebar, theme};

pub(crate) struct UniChatApp {
    backend: Box<dyn MessagingBackend>,
    events: Receiver<DomainEvent>,
    connection: ConnectionState,
    conversations: ConversationList,
    query: String,
    selected: Option<ConversationId>,
}

impl UniChatApp {
    pub(crate) fn new(
        ctx: &Context,
        backend: Box<dyn MessagingBackend>,
    ) -> Result<Self, BackendError> {
        let (sender, events) = mpsc::channel();
        let ctx = ctx.clone();
        backend.start(Arc::new(move |event: DomainEvent| {
            // Fails only once the window is gone, when nobody needs the event.
            if sender.send(event).is_ok() {
                ctx.request_repaint();
            }
        }))?;
        Ok(Self {
            backend,
            events,
            connection: ConnectionState::Connecting,
            conversations: ConversationList::default(),
            query: String::new(),
            selected: None,
        })
    }

    fn receive_events(&mut self) {
        for event in self.events.try_iter() {
            if let DomainEvent::ConnectionChanged(state) = event {
                self.connection = state;
            }
            self.conversations.apply(&event);
        }
    }

    fn show(&mut self, ui: &mut Ui) {
        Panel::left("sidebar")
            .default_size(340.0)
            .size_range(240.0..=520.0)
            .frame(
                Frame::new()
                    .fill(theme::SIDEBAR)
                    .inner_margin(Margin::same(10)),
            )
            .show(ui, |ui| self.show_sidebar(ui));
        CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(theme::CONTENT)
                    .inner_margin(Margin::same(16)),
            )
            .show(ui, |ui| self.show_conversation(ui));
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
            let text = if self.conversations.conversations().is_empty() {
                "No conversations yet"
            } else {
                "No conversations match"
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

impl eframe::App for UniChatApp {
    fn logic(&mut self, _ctx: &Context, _frame: &mut eframe::Frame) {
        self.receive_events();
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }
}

impl Drop for UniChatApp {
    fn drop(&mut self) {
        self.backend.stop();
    }
}

#[cfg(test)]
mod tests;
