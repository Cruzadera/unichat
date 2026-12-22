//! The conversations of an open account. It talks to messaging networks only
//! through [`MessagingBackend`].

use std::{
    collections::HashSet,
    sync::{
        Arc,
        mpsc::{self, Receiver},
    },
};

use eframe::egui::{
    Align, CentralPanel, Context, Frame, Label, Layout, Margin, Panel, RichText, TextEdit, Ui,
};
use jiff::Zoned;
use unichat_core::{
    BackendError, ConnectionState, ConversationId, ConversationList, DomainEvent, MessagingBackend,
};

use crate::{
    accounts::Account,
    composer::Composer,
    settings::Settings,
    sidebar::{self, RowAction},
    theme,
    timeline_view::TimelineView,
};

/// The least width the conversation is given.
const CONTENT_WIDTH: f32 = 280.0;
const SIDEBAR_NARROWEST: f32 = 180.0;

pub(crate) struct UniChatApp {
    user: String,
    has_session: bool,
    notice: Option<String>,
    backend: Box<dyn MessagingBackend>,
    events: Receiver<DomainEvent>,
    connection: ConnectionState,
    conversations: ConversationList,
    query: String,
    composer: Composer,
    /// The open conversation; only its messages are kept.
    open: Option<TimelineView>,
    openings: u64,
    /// Conversations whose newest page was asked for and not answered.
    awaiting_latest: HashSet<ConversationId>,
    selected: Option<ConversationId>,
    log_out_requested: bool,
    settings: Settings,
    /// The settings page is shown instead of a conversation.
    in_settings: bool,
    /// The owner marked it unread, so looking at it does not read it.
    kept_unread: Option<ConversationId>,
}

impl UniChatApp {
    /// Starts the account's backend.
    pub(crate) fn new(
        ctx: &Context,
        account: Account,
        settings: Settings,
    ) -> Result<Self, BackendError> {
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
            composer: Composer::default(),
            open: None,
            openings: 0,
            awaiting_latest: HashSet::new(),
            selected: None,
            log_out_requested: false,
            settings,
            in_settings: false,
            kept_unread: None,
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
            match &event {
                DomainEvent::ConnectionChanged(state) => self.connection = *state,
                DomainEvent::SendFailed {
                    conversation_id,
                    body,
                    error,
                } => {
                    self.composer
                        .failed(conversation_id.clone(), body.clone(), error.clone());
                }
                DomainEvent::MessageReceived(message)
                    if !message.outgoing
                        && self.kept_unread.as_ref() == Some(&message.conversation_id) =>
                {
                    self.kept_unread = None;
                }
                DomainEvent::ConversationRemoved(id) if self.selected.as_ref() == Some(id) => {
                    self.selected = None;
                    self.open = None;
                }
                DomainEvent::HistoryLoaded {
                    conversation_id,
                    before: None,
                    ..
                }
                | DomainEvent::HistoryFailed {
                    conversation_id,
                    before: None,
                    ..
                } => {
                    self.awaiting_latest.remove(conversation_id);
                }
                _ => {}
            }
            self.conversations.apply(&event);
            if let Some(view) = &mut self.open {
                view.timeline.apply(&event);
            }
        }
    }

    /// Sends the backend the request for history that the open view has.
    fn request_history(&mut self, ctx: &Context) {
        let Some(view) = &mut self.open else {
            return;
        };
        while let Some(before) = view.timeline.take_request() {
            let id = view.timeline.conversation().clone();
            if before.is_none() && !self.awaiting_latest.insert(id.clone()) {
                // The answer under way may be older than this view: take it,
                // then ask again.
                view.timeline.apply(&DomainEvent::MessagesMissed(id));
            } else if let Err(error) = self.backend.load_messages(&id, before.as_ref()) {
                self.awaiting_latest.remove(&id);
                view.timeline.apply(&DomainEvent::HistoryFailed {
                    conversation_id: id,
                    before,
                    error,
                });
                ctx.request_repaint();
            }
        }
    }

    pub(crate) fn show(&mut self, ui: &mut Ui) {
        // The sidebar gives way so that the conversation keeps room to write.
        let widest = (ui.available_width() - CONTENT_WIDTH).clamp(SIDEBAR_NARROWEST, 520.0);
        Panel::left("sidebar")
            .default_size(340.0)
            .size_range(widest.min(240.0)..=widest)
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
            .show(ui, |ui| {
                if self.in_settings {
                    self.settings.show(ui);
                } else {
                    self.show_conversation(ui);
                }
            });
        self.read_what_is_seen(ui.ctx());
        self.request_history(ui.ctx());
    }

    /// Marks the open conversation as read while the owner is looking at it.
    fn read_what_is_seen(&mut self, ctx: &Context) {
        let focused = ctx.input(|input| input.viewport().focused.unwrap_or(true));
        if focused
            && !self.in_settings
            && self.selected != self.kept_unread
            && let Some(id) = self.selected.clone()
            && self.unread_of(&id) > 0
        {
            self.mark_read(ctx, &id);
        }
    }

    fn unread_of(&self, id: &ConversationId) -> u32 {
        let mut conversations = self.conversations.conversations().iter();
        conversations
            .find(|conversation| conversation.id == *id)
            .map_or(0, |conversation| conversation.unread_count)
    }

    fn mark_read(&mut self, ctx: &Context, id: &ConversationId) {
        let receipt = self.settings.send_read_receipts;
        if self.backend.mark_read(id, receipt).is_ok() {
            self.show_unread(ctx, id, 0);
        }
    }

    /// Shows the count at once; the backend confirms it later.
    fn show_unread(&mut self, ctx: &Context, id: &ConversationId, unread_count: u32) {
        let known = self.conversations.conversations().iter();
        if let Some(mut conversation) = { known }.find(|c| c.id == *id).cloned() {
            conversation.unread_count = unread_count;
            self.conversations
                .apply(&DomainEvent::ConversationUpdated(conversation));
            ctx.request_repaint();
        }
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
                if ui.button("Settings").clicked() {
                    self.in_settings = !self.in_settings;
                }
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
        let chosen = sidebar::conversations(ui, &shown, self.selected.as_ref(), &Zoned::now());
        match chosen {
            Some((id, RowAction::Open)) => {
                self.in_settings = false;
                self.kept_unread = None;
                if self.selected.as_ref() != Some(&id) {
                    self.openings += 1;
                    self.open = Some(TimelineView::new(id.clone(), self.openings));
                    self.selected = Some(id);
                }
            }
            Some((id, RowAction::MarkRead)) => self.mark_read(ui.ctx(), &id),
            Some((id, RowAction::MarkUnread)) if self.backend.mark_unread(&id).is_ok() => {
                self.show_unread(ui.ctx(), &id, 1);
                self.kept_unread = Some(id);
            }
            _ => {}
        }
    }

    fn show_conversation(&mut self, ui: &mut Ui) {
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
                let outgoing = Panel::bottom("composer")
                    .frame(Frame::new().inner_margin(Margin {
                        top: 8,
                        ..Margin::ZERO
                    }))
                    .show(ui, |ui| self.composer.show(ui, &conversation.id))
                    .inner;
                if let Some(view) = &mut self.open {
                    if let Some(body) = outgoing {
                        view.go_to_latest();
                        if let Err(error) = self.backend.send_text(&conversation.id, &body) {
                            self.composer.failed(conversation.id.clone(), body, error);
                            ui.ctx().request_repaint();
                        }
                    }
                    view.show(ui, &conversation.name);
                }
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
pub(crate) mod tests;
