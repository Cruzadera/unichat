//! The messages of the open conversation, newest at the bottom.

use eframe::egui::{
    Align, Frame, Label, Layout, Panel, Popup, PopupCloseBehavior, Pos2, RichText, ScrollArea, Ui,
    vec2,
};
use jiff::Zoned;
use unichat_core::{Attachment, ConversationId, Load, Message, MessageId, Timeline};

use crate::{
    actions::Action,
    bubble::{self, Clicked},
    composer,
    files::Files,
    images::Images,
    theme, time, typing,
};

/// How close to the top of the history the view asks for older messages.
const NEAR_TOP: f32 = 300.0;
/// Keeps the scroll bar off the outgoing messages.
const SCROLL_BAR_ROOM: f32 = 10.0;

/// What the owner asks to do with a message.
pub(crate) enum Request {
    Reply(Box<Message>),
    React(Box<Message>, &'static str),
}

pub(crate) struct TimelineView {
    pub(crate) timeline: Timeline,
    /// The attachment clicked, for the application to open.
    pub(crate) opening_file: Option<(Message, Attachment)>,
    /// With `jumps`, numbers the scroll area: a new one starts at the bottom.
    opening: u64,
    /// Times the owner asked for the latest messages again.
    jumps: u32,
    /// The first visible message and its place among the others.
    anchor: Option<(MessageId, f32)>,
    /// The message a clicked quote leads to, brought into view when drawn.
    go_to: Option<MessageId>,
    /// The message the full emoji picker is open for, and where.
    picking: Option<(MessageId, Pos2)>,
    search: String,
    requested: Option<Request>,
    at_bottom: bool,
    /// The height of the history as last drawn.
    height: f32,
}

impl TimelineView {
    /// `opening` must differ from that of every earlier view.
    pub(crate) fn new(conversation: ConversationId, opening: u64) -> Self {
        Self {
            timeline: Timeline::new(conversation),
            opening_file: None,
            opening,
            jumps: 0,
            anchor: None,
            go_to: None,
            picking: None,
            search: String::new(),
            requested: None,
            at_bottom: true,
            height: 0.0,
        }
    }

    /// Whether the full emoji picker is open.
    pub(crate) fn is_picking(&self) -> bool {
        self.picking.is_some()
    }

    /// What was asked for since the last call.
    pub(crate) fn take_request(&mut self) -> Option<Request> {
        self.requested.take()
    }

    fn show_picker(&mut self, ui: &Ui) {
        let Some((id, at)) = self.picking.clone() else {
            return;
        };
        let Some(message) = self.timeline.messages().find(|m| m.id == id && !m.deleted) else {
            self.picking = None;
            return;
        };
        let mut open = true;
        let mut picked = None;
        let search = &mut self.search;
        Popup::new(
            ui.scope_id().with("picker"),
            ui.ctx().clone(),
            at,
            ui.layer_id(),
        )
        .open_bool(&mut open)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| picked = composer::emoji_list(ui, search));
        if let Some(emoji) = picked {
            self.requested = Some(Request::React(Box::new(message.clone()), emoji));
        }
        if !open || picked.is_some() {
            self.picking = None;
            self.search.clear();
        }
    }

    /// Shows the newest message again, loading it if it was evicted.
    pub(crate) fn go_to_latest(&mut self) {
        if !self.timeline.is_at_latest() {
            self.timeline.load_latest();
        }
        // A new scroll area starts at the bottom.
        self.jumps += 1;
        self.anchor = None;
    }

    /// `name` is the conversation's, which its own messages need not repeat.
    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        name: &str,
        typing: bool,
        images: &mut Images,
        files: &Files,
    ) {
        if self.timeline.messages().next().is_none() {
            self.show_without_messages(ui);
            return;
        }
        self.show_latest(ui);
        let output = ScrollArea::vertical()
            .id_salt(("timeline", self.opening, self.jumps))
            .auto_shrink(false)
            .stick_to_bottom(true)
            .animated(false)
            .show(ui, |ui| {
                let drawn_at = ui.clip_rect().top() - ui.min_rect().top();
                ui.set_max_width(ui.available_width() - SCROLL_BAR_ROOM);
                self.show_messages(ui, name, images, files);
                if typing && self.timeline.is_at_latest() {
                    typing::dots(ui);
                }
                drawn_at
            });
        self.show_picker(ui);
        let offset = output.state.clamped_offset().y;
        // The scroll area moves after drawing, to stay at the bottom or on the
        // same messages; draw again where it moved to.
        if (output.content_size.y - self.height).abs() > 0.5 && (offset - output.inner).abs() > 1.0
        {
            ui.ctx().request_discard("the history changed");
        }
        self.height = output.content_size.y;
        self.at_bottom = offset + output.inner_rect.height() >= output.content_size.y - 1.0;
        if offset < NEAR_TOP {
            self.timeline.load_older();
        }
    }

    fn show_without_messages(&mut self, ui: &mut Ui) {
        if matches!(self.timeline.load(), Load::Idle) && self.timeline.has_older() {
            self.timeline.load_older();
        }
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.4);
            match self.timeline.load() {
                Load::Idle => muted(ui, "No messages"),
                Load::Loading { .. } => muted(ui, "Loading messages…"),
                Load::Failed { error, .. } => {
                    let reason = error.to_string();
                    self.show_failure(ui, &reason);
                }
            }
        });
    }

    fn show_failure(&mut self, ui: &mut Ui, reason: &str) {
        let text = format!("Could not load messages: {reason}");
        ui.add(Label::new(RichText::new(text).color(theme::WARNING)).wrap());
        if ui.button("Try again").clicked() {
            self.timeline.retry();
        }
    }

    /// Below the messages: what keeps them from reaching the newest one.
    fn show_latest(&mut self, ui: &mut Ui) {
        let failed = match self.timeline.load() {
            Load::Failed {
                older: false,
                error,
            } => Some(error.to_string()),
            _ => None,
        };
        if failed.is_none() && self.timeline.is_at_latest() {
            return;
        }
        Panel::bottom("latest").frame(Frame::new()).show(ui, |ui| {
            ui.vertical_centered(|ui| {
                if let Some(reason) = failed {
                    self.show_failure(ui, &reason);
                } else if matches!(self.timeline.load(), Load::Loading { older: false }) {
                    muted(ui, "Loading messages…");
                } else if ui.button("Show latest messages").clicked() {
                    self.go_to_latest();
                }
            });
        });
    }

    fn show_messages(&mut self, ui: &mut Ui, name: &str, images: &mut Images, files: &Files) {
        let top = ui.min_rect().top();
        let viewport_top = ui.clip_rect().top();
        match self.timeline.load() {
            Load::Loading { older: true } => {
                ui.vertical_centered(|ui| muted(ui, "Loading older messages…"));
            }
            Load::Failed { older: true, error } => {
                let reason = error.to_string();
                ui.vertical_centered(|ui| self.show_failure(ui, &reason));
            }
            _ => {}
        }
        let now = Zoned::now();
        let mut previous: Option<&Message> = None;
        let mut first_visible = None;
        let mut moved = None;
        let mut clicked = None;
        let mut asked = None;
        for message in self.timeline.messages() {
            let date = time::date(message.sent_at, &now);
            let new_day = previous.is_none_or(|p| time::date(p.sent_at, &now) != date);
            if new_day && let Some(date) = date {
                ui.vertical_centered(|ui| muted(ui, &time::day(date, &now)));
            }
            let first_of_sender =
                new_day || previous.is_none_or(|p| p.outgoing || p.sender != message.sender);
            if !message.outgoing && first_of_sender && message.sender_name != name {
                ui.with_layout(Layout::left_to_right(Align::Min), |ui| {
                    ui.label(
                        RichText::new(&message.sender_name)
                            .font(theme::semibold(12.5))
                            .color(theme::ACCENT),
                    );
                });
            }
            let (rect, on_it) = bubble::show(
                ui,
                message,
                &time::clock(message.sent_at, &now),
                images,
                files,
            );
            match on_it {
                Some(Clicked::Quote(id)) => clicked = Some(id),
                Some(Clicked::Action(action)) => asked = Some((message.clone(), action)),
                Some(Clicked::Open(attachment)) => {
                    self.opening_file = Some((message.clone(), attachment));
                }
                None => {}
            }
            if self.go_to.as_ref() == Some(&message.id) {
                ui.scroll_to_rect(rect, Some(Align::Center));
                self.go_to = None;
            }
            let place = rect.top() - top;
            if first_visible.is_none() && rect.bottom() > viewport_top {
                first_visible = Some((message.id.clone(), place));
            }
            if let Some((id, before)) = &self.anchor
                && *id == message.id
            {
                moved = Some(place - before);
            }
            previous = Some(message);
        }
        if let Some(moved) = moved
            && moved.abs() > 0.5
            && !self.at_bottom
        {
            // Messages were added or evicted above: keep the view on them.
            ui.scroll_with_delta(vec2(0.0, -moved));
        }
        self.anchor = first_visible;
        match asked {
            Some((message, Action::Reply)) => {
                self.requested = Some(Request::Reply(Box::new(message)));
            }
            Some((message, Action::React(emoji))) => {
                self.requested = Some(Request::React(Box::new(message), emoji));
            }
            Some((message, Action::PickEmoji(at))) => {
                self.picking = Some((message.id, at));
                ui.ctx().request_repaint();
            }
            None => {}
        }
        // One that is not loaded leads nowhere.
        let loaded = |id: &MessageId| self.timeline.messages().any(|m| m.id == *id);
        if clicked.as_ref().is_some_and(loaded) {
            self.go_to = clicked;
            ui.ctx().request_repaint();
        }
    }
}

fn muted(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).color(theme::MUTED_TEXT));
}
