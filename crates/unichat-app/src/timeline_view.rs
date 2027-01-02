//! The messages of the open conversation, newest at the bottom.

use eframe::egui::{
    Align, Button, CornerRadius, Frame, Label, Panel, Popup, PopupCloseBehavior, Pos2, Rect,
    RichText, Role, ScrollArea, Sense, TextFormat, Ui, WidgetInfo, text::LayoutJob, vec2,
};
use jiff::Zoned;
use unichat_core::{
    Attachment, Conversation, ConversationId, Load, Message, MessageId, Pinned, Timeline,
};

use crate::{
    actions::Action,
    audio,
    bubble::{self, Clicked, Media},
    composer, empty, icons, theme, time, typing,
};

/// How close to the top of the history the view asks for older messages.
const NEAR_TOP: f32 = 300.0;
/// Keeps the scroll bar off the outgoing messages.
const SCROLL_BAR_ROOM: f32 = 10.0;
/// Between two messages of one sender in a row.
const RUN_GAP: f32 = 2.0;
/// Between those of different senders or sides.
const SENDER_GAP: f32 = 10.0;

/// What the owner asks to do with a message.
pub(crate) enum Request {
    Reply(Box<Message>),
    Forward(Box<Message>),
    Edit(Box<Message>),
    React(Box<Message>, &'static str),
}

/// How far back a pinned message is looked for.
const PAGES_TO_SEEK: u8 = 20;

pub(crate) struct TimelineView {
    pub(crate) timeline: Timeline,
    /// The attachment clicked, for the application to open.
    pub(crate) opening_file: Option<(Message, Attachment)>,
    /// The video clicked, for the application to play.
    pub(crate) watching: Option<(Message, Attachment)>,
    /// The image clicked, for the application to preview.
    pub(crate) viewing: Option<(Message, Attachment)>,
    /// An attachment to save.
    pub(crate) downloading: Option<(Message, Attachment)>,
    /// What was asked of a player of audio.
    pub(crate) listening: Option<(Message, Attachment, audio::Ask)>,
    /// With `jumps`, numbers the scroll area: a new one starts at the bottom.
    opening: u64,
    /// Times the owner asked for the latest messages again.
    jumps: u32,
    /// The first visible message and its place among the others.
    anchor: Option<(MessageId, f32)>,
    /// The message a clicked quote leads to, brought into view when drawn.
    go_to: Option<MessageId>,
    /// A pinned message not loaded yet, and the older pages left to look in.
    seeking: Option<(MessageId, u8)>,
    /// Which pin the bar shows, counted back from the latest.
    pin: usize,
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
            watching: None,
            viewing: None,
            downloading: None,
            listening: None,
            opening,
            jumps: 0,
            anchor: None,
            go_to: None,
            seeking: None,
            pin: 0,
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
        self.seeking = None;
        // A new scroll area starts at the bottom.
        self.jumps += 1;
        self.anchor = None;
    }

    /// Brings `message` into view, loading older pages for it if needed.
    pub(crate) fn show_message(&mut self, message: MessageId) {
        self.go_to_latest();
        self.seeking = Some((message, PAGES_TO_SEEK));
    }

    /// The bar over the history: a click leads to the message it names and
    /// moves on to the pin before it.
    pub(crate) fn show_pins(&mut self, ui: &mut Ui, pins: &[Pinned]) {
        let colors = theme::colors(ui.visuals());
        if pins.is_empty() {
            return;
        }
        let back = self.pin % pins.len();
        let at = pins.len() - 1 - back;
        let pin = &pins[at];
        let title = if pins.len() == 1 {
            "Pinned message".to_owned()
        } else {
            format!("Pinned message {} of {}", at + 1, pins.len())
        };
        let line = pin.text.lines().next().unwrap_or_default();
        let line = match (pin.sender_name.as_str(), line) {
            (_, "") => "Show it".to_owned(),
            ("", line) => line.to_owned(),
            (who, line) => format!("{who}: {line}"),
        };
        Panel::top("pins").frame(Frame::new()).show(ui, |ui| {
            let mut text = LayoutJob::default();
            let title = format!("📌 {title}\n");
            let font = theme::semibold(12.0);
            text.append(&title, 0.0, TextFormat::simple(font, colors.accent));
            let font = theme::regular(13.0);
            text.append(&line, 0.0, TextFormat::simple(font, colors.text));
            // Two rows, each cut rather than wrapped: a button's own
            // truncation would keep only the title.
            let padding = 2.0 * ui.spacing().button_padding.x;
            text.wrap.max_width = ui.available_width() - padding;
            text.wrap.max_rows = 2;
            text.wrap.break_anywhere = true;
            let galley = ui.painter().layout_job(text);
            let button = Button::new(galley)
                .fill(colors.field)
                .min_size(vec2(ui.available_width(), 0.0));
            if ui.add(button).clicked() {
                self.seeking = Some((pin.id.clone(), PAGES_TO_SEEK));
                self.pin = back + 1;
                ui.ctx().request_repaint();
            }
        });
    }

    /// Goes to the pinned message once it is loaded, loading older pages for
    /// it while there are some.
    fn seek(&mut self, ui: &Ui) {
        let Some((id, pages)) = self.seeking.clone() else {
            return;
        };
        if self.timeline.messages().any(|message| message.id == id) {
            self.go_to = Some(id);
            self.seeking = None;
            ui.ctx().request_repaint();
        } else if matches!(self.timeline.load(), Load::Idle) {
            let more = pages > 0 && self.timeline.has_older();
            if more {
                self.timeline.load_older();
            }
            self.seeking = more.then(|| (id, pages - 1));
        }
    }

    /// `name` is the conversation's, which its own messages need not repeat.
    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        conversation: &Conversation,
        typing: bool,
        media: &mut Media<'_>,
    ) {
        if self.timeline.messages().next().is_none() {
            self.show_without_messages(ui);
            return;
        }
        self.seek(ui);
        self.show_latest(ui);
        let output = ScrollArea::vertical()
            .id_salt(("timeline", self.opening, self.jumps))
            .auto_shrink(false)
            .stick_to_bottom(true)
            .animated(false)
            .show(ui, |ui| {
                let drawn_at = ui.clip_rect().top() - ui.min_rect().top();
                ui.set_max_width(ui.available_width() - SCROLL_BAR_ROOM);
                self.show_messages(ui, conversation, media);
                if typing && self.timeline.is_at_latest() {
                    ui.add_space(RUN_GAP);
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
        match self.timeline.load() {
            Load::Idle => empty::state(
                ui,
                icons::CHAT,
                "No messages",
                "Write the first one below.",
                |_| {},
            ),
            Load::Loading { .. } => {
                ui.vertical_centered(|ui| {
                    ui.add_space(ui.available_height() * 0.4);
                    muted(ui, "Loading messages…");
                });
            }
            Load::Failed { error, .. } => {
                let reason = error.to_string();
                let mut again = false;
                empty::state(ui, icons::ALERT, "Could not load messages", &reason, |ui| {
                    again = ui.button("Try again").clicked();
                });
                if again {
                    self.timeline.retry();
                }
            }
        }
    }

    fn show_failure(&mut self, ui: &mut Ui, reason: &str) {
        let colors = theme::colors(ui.visuals());
        let text = format!("Could not load messages: {reason}");
        ui.add(Label::new(RichText::new(text).color(colors.warning)).wrap());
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

    fn show_messages(&mut self, ui: &mut Ui, conversation: &Conversation, media: &mut Media<'_>) {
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
        let clock = time::now();
        let mut previous: Option<&Message> = None;
        let mut first_visible = None;
        let mut moved = None;
        let mut clicked = None;
        let mut asked = None;
        // The gaps between messages are added one by one.
        let spacing = std::mem::replace(&mut ui.spacing_mut().item_spacing.y, 0.0);
        for message in self.timeline.messages() {
            let date = time::date(message.sent_at, &now);
            let new_day = previous.is_none_or(|p| time::date(p.sent_at, &now) != date);
            if new_day && let Some(date) = date {
                if previous.is_some() {
                    ui.add_space(SENDER_GAP);
                }
                day_pill(ui, &time::day(date, &now));
                ui.add_space(6.0);
            } else if let Some(previous) = previous {
                let run = previous.outgoing == message.outgoing
                    && (message.outgoing || previous.sender == message.sender);
                ui.add_space(if run { RUN_GAP } else { SENDER_GAP });
            }
            let first_of_sender =
                new_day || previous.is_none_or(|p| p.outgoing || p.sender != message.sender);
            let sender =
                (!message.outgoing && first_of_sender && message.sender_name != conversation.name)
                    .then_some(message.sender_name.as_str());
            let bubble::Shown {
                rect,
                body,
                clicked: on_it,
            } = bubble::show(
                ui,
                message,
                bubble::About {
                    sender,
                    time: &time::clock(message.sent_at, &now),
                    editable: message.can_edit(conversation.network, clock),
                },
                media,
            );
            match on_it {
                Some(Clicked::Quote(id)) => clicked = Some(id),
                Some(Clicked::Action(action)) => asked = Some((message.clone(), action)),
                Some(Clicked::Open(attachment)) => {
                    self.opening_file = Some((message.clone(), attachment));
                }
                Some(Clicked::Audio(attachment, ask)) => {
                    self.listening = Some((message.clone(), attachment, ask));
                }
                Some(Clicked::Download(attachment)) => {
                    self.downloading = Some((message.clone(), attachment));
                }
                Some(Clicked::Play(attachment)) => {
                    self.watching = Some((message.clone(), attachment));
                }
                Some(Clicked::View(attachment)) => {
                    self.viewing = Some((message.clone(), attachment));
                }
                None => {}
            }
            if self.go_to.as_ref() == Some(&message.id) {
                ui.scroll_to_rect(rect, Some(Align::Center));
                self.go_to = None;
            }
            let place = body - top;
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
        ui.spacing_mut().item_spacing.y = spacing;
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
            Some((message, Action::Forward)) => {
                self.requested = Some(Request::Forward(Box::new(message)));
            }
            Some((message, Action::Edit)) => {
                self.requested = Some(Request::Edit(Box::new(message)));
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

/// The day of the messages under it, as a centred pill.
fn day_pill(ui: &mut Ui, day: &str) {
    let colors = theme::colors(ui.visuals());
    let font = theme::regular(12.0);
    let galley = ui
        .painter()
        .layout_no_wrap(day.to_owned(), font, colors.muted_text);
    let size = galley.size() + vec2(24.0, 4.0);
    let row = vec2(ui.available_width(), size.y);
    let (row, response) = ui.allocate_exact_size(row, Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, day));
    if ui.is_rect_visible(row) {
        let pill = Rect::from_center_size(row.center(), size);
        let radius = CornerRadius::same(theme::PILL_RADIUS);
        ui.painter().rect_filled(pill, radius, colors.pill);
        let at = pill.center() - galley.size() / 2.0;
        ui.painter().galley(at, galley, colors.muted_text);
    }
}

fn muted(ui: &mut Ui, text: &str) {
    let colors = theme::colors(ui.visuals());
    ui.label(RichText::new(text).color(colors.muted_text));
}
