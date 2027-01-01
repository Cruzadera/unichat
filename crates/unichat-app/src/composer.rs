//! Where messages are written: the drafts, the emoji picker, and the texts
//! that could not be sent.

use std::{collections::HashMap, path::PathBuf};

use eframe::egui::{
    Align, CornerRadius, Event, Frame, Id, Key, KeyboardShortcut, Label, Layout, Margin, Modifiers,
    Popup, PopupCloseBehavior, Rect, Response, RichText, Role, ScrollArea, Sense, TextEdit, Ui,
    Vec2, WidgetInfo,
    text::{CCursor, CCursorRange, LayoutJob, TextWrapping},
    text_edit::TextEditState,
    vec2,
};
use unichat_core::{
    BackendError, Change, ChangeKind, ConversationId, Member, Mention, Message, MessageId,
    mentions_in, rebase_mentions,
};

use crate::{
    attach::Attach,
    emoji, icons,
    mention_list::{Draft, MentionList},
    theme,
};

/// How tall the field and the list of failed texts grow before they scroll.
const MAX_HEIGHT: f32 = 120.0;
/// One line of the field, and each button beside it.
const ROW_HEIGHT: f32 = 36.0;
/// The side of an emoji in the picker.
const CELL: f32 = 30.0;

#[derive(Default)]
pub(crate) struct Composer {
    pub(crate) files: Attach,
    /// What was written and not sent in each conversation.
    drafts: HashMap<ConversationId, Draft>,
    mentions: MentionList,
    search: String,
    /// The selection of the field while it was last written in. The field
    /// forgets it on losing the focus, as it does to the picker.
    selection: Option<(Id, CCursorRange)>,
    failed: Vec<Failed>,
    /// The message each conversation's next text answers.
    replies: HashMap<ConversationId, Message>,
    /// The sent message each conversation's field is rewriting.
    edits: HashMap<ConversationId, Editing>,
    /// The conversation whose text was replaced: its cursor goes after it.
    replaced: Option<ConversationId>,
    /// The last reaction of each conversation that could not be sent.
    unreacted: HashMap<ConversationId, BackendError>,
    /// The field is to be focused when drawn.
    focus: bool,
    keep_reply: bool,
    /// The owner changed the text since it was last asked.
    wrote: bool,
}

struct Editing {
    message: Message,
    /// What was being written before, to come back afterwards.
    draft: Draft,
}

struct Failed {
    conversation: ConversationId,
    body: String,
    mentions: Vec<Mention>,
    reply_to: Option<MessageId>,
    /// The message the text was to replace.
    edit: Option<MessageId>,
    error: BackendError,
}

/// A text to send.
pub(crate) struct Outgoing {
    pub(crate) body: String,
    /// The people `body` names.
    pub(crate) mentions: Vec<Mention>,
    pub(crate) reply_to: Option<MessageId>,
    /// The message the text replaces, instead of being a new one.
    pub(crate) edit: Option<MessageId>,
    /// Sent instead of a text, which goes as the caption of the first.
    pub(crate) files: Vec<PathBuf>,
}

impl Composer {
    /// Keeps a text that was not sent, until the owner decides about it.
    pub(crate) fn failed(
        &mut self,
        conversation: ConversationId,
        body: String,
        mentions: Vec<Mention>,
        reply_to: Option<MessageId>,
        error: BackendError,
    ) {
        self.failed.push(Failed {
            conversation,
            body,
            mentions,
            reply_to,
            edit: None,
            error,
        });
    }

    /// Keeps the text of an edit that was not made.
    pub(crate) fn edit_failed(
        &mut self,
        conversation: ConversationId,
        message: MessageId,
        body: String,
        mentions: Vec<Mention>,
        error: BackendError,
    ) {
        self.failed.push(Failed {
            conversation,
            body,
            mentions,
            reply_to: None,
            edit: Some(message),
            error,
        });
    }

    /// Puts the text of `message` in the field, to be rewritten.
    pub(crate) fn edit(&mut self, message: Message) {
        let conversation = message.conversation_id.clone();
        self.end_edit(&conversation);
        let text = Draft {
            text: message.body.clone(),
            mentions: mentions_in(&message.body, &message.spans),
        };
        let draft = self.drafts.insert(conversation.clone(), text);
        let draft = draft.unwrap_or_default();
        self.replaced = Some(conversation.clone());
        self.edits.insert(conversation, Editing { message, draft });
        self.focus = true;
    }

    /// Gives the field back to what was being written before an edit.
    fn end_edit(&mut self, conversation: &ConversationId) {
        if let Some(editing) = self.edits.remove(conversation) {
            self.drafts.insert(conversation.clone(), editing.draft);
            self.replaced = Some(conversation.clone());
        }
    }

    /// Answers `message` with the next text written in its conversation.
    pub(crate) fn reply_to(&mut self, message: Message) {
        self.end_edit(&message.conversation_id);
        self.focus = true;
        self.replies
            .insert(message.conversation_id.clone(), message);
    }

    pub(crate) fn reaction_failed(&mut self, conversation: ConversationId, error: BackendError) {
        self.unreacted.insert(conversation, error);
    }

    /// Hides the quoted text of `conversation` until the history shows it
    /// again: what it says may have been taken back.
    pub(crate) fn doubt(&mut self, conversation: &ConversationId) {
        if let Some(message) = self.replies.get_mut(conversation) {
            message.body.clear();
        }
    }

    /// The message being answered in `conversation`.
    pub(crate) fn answering(&self, conversation: &ConversationId) -> Option<&MessageId> {
        self.replies.get(conversation).map(|message| &message.id)
    }

    /// Takes the quote from `message` as the history has it now.
    pub(crate) fn refresh(&mut self, message: &Message) {
        let id = &message.conversation_id;
        if self.answering(id) != Some(&message.id) {
            return;
        }
        if message.deleted {
            self.replies.remove(id);
        } else {
            self.replies.insert(id.clone(), message.clone());
        }
    }

    /// An Escape now is for something else that is open.
    pub(crate) fn keep_reply_on_escape(&mut self, keep: bool) {
        self.keep_reply = keep;
    }

    /// Keeps the quote above the field true to `change`: what was deleted is
    /// not shown, and an edit replaces the text.
    pub(crate) fn changed(
        &mut self,
        conversation: &ConversationId,
        change: &Change,
        on: &MessageId,
    ) {
        let edited = self.edits.get(conversation).map(|e| &e.message.id);
        if change.kind == ChangeKind::Removal && edited == Some(on) {
            self.end_edit(conversation);
        }
        // It may take back an edit of the quoted message.
        let edited = self.replies.get(conversation).is_some_and(|m| m.edited);
        if change.kind == ChangeKind::Refusal && edited {
            self.doubt(conversation);
        }
        let Some(message) = self.replies.get_mut(conversation).filter(|m| m.id == *on) else {
            // It may take back an edit of the quoted message.
            if change.kind == ChangeKind::Removal {
                self.doubt(conversation);
            }
            return;
        };
        match &change.kind {
            ChangeKind::Removal => {
                self.replies.remove(conversation);
            }
            ChangeKind::Edit { body, location, .. } if change.sender == message.sender => {
                message.body.clone_from(body);
                match location {
                    Some(_) => message.location.clone_from(location),
                    None => message.edited = true,
                }
            }
            _ => {}
        }
    }

    /// Whether the owner changed a text since the last call.
    pub(crate) fn take_wrote(&mut self) -> bool {
        std::mem::take(&mut self.wrote)
    }

    /// Returns a text to send to `conversation`. `last` is the latest message
    /// of the owner that can be edited there.
    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        conversation: &ConversationId,
        members: &[Member],
        last: Option<&Message>,
    ) -> Option<Outgoing> {
        let colors = theme::colors(ui.visuals());
        let mut resend = self.show_failed(ui, conversation);
        let id = Id::unique(("composer", conversation.as_str()));
        // Before the field sees it, and before the files are listed.
        if ui.memory(|memory| memory.has_focus(id)) {
            self.files.paste(ui, conversation);
        }
        if let Some(upload) = self.files.show(ui, conversation) {
            resend = Some(Outgoing {
                body: upload.caption,
                mentions: upload.mentions,
                reply_to: upload.reply_to,
                edit: None,
                files: vec![upload.path],
            });
        }
        self.show_unreacted(ui, conversation);
        // Before the quote, which an Escape also closes, and the field, which
        // would take the keys of the list.
        let offered = self.offered(conversation, members);
        let draft = self.drafts.entry(conversation.clone()).or_default();
        let mut list = std::mem::take(&mut self.mentions);
        list.show(ui, id, conversation, offered, draft);
        if self.edits.contains_key(conversation) {
            self.show_editing(ui, conversation);
        } else {
            self.show_reply(ui, conversation);
        }
        // Up in an empty field rewrites what was last said.
        let empty = self
            .drafts
            .get(conversation)
            .is_none_or(|draft| draft.text.is_empty());
        if let Some(last) = last
            && empty
            && !self.edits.contains_key(conversation)
            && !self.files.has_chosen(conversation)
            && ui.memory(|memory| memory.has_focus(id))
            && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::ArrowUp))
        {
            self.edit(last.clone());
        }
        let draft = self.drafts.entry(conversation.clone()).or_default();
        if self.replaced.take_if(|of| of == conversation).is_some() {
            let mut state = TextEditState::load(ui.ctx(), id).unwrap_or_default();
            let end = CCursor::new(draft.text.chars().count());
            state.cursor.set_char_range(Some(CCursorRange::one(end)));
            state.store(ui.ctx(), id);
            // The picker is not to write where the other text was selected.
            self.selection = None;
        }
        if std::mem::take(&mut self.focus) {
            ui.memory_mut(|memory| memory.request_focus(id));
        }
        // Taken before the field sees it: Shift+Enter is what breaks lines.
        let entered = ui.memory(|memory| memory.has_focus(id)) && ui.input_mut(take_enter);
        let before = draft.text.clone();
        let mut clicked = false;
        let mut picked = None;
        let editing = self.edits.contains_key(conversation);
        // Bottom-aligned: the buttons stay by the last line as the text grows.
        // The row is as tall as the field was, which is known after drawing it.
        let field_height = id.with("height");
        let height = ui.data(|data| data.get_temp(field_height).unwrap_or(ROW_HEIGHT));
        let bar = Frame::new()
            .fill(colors.field)
            .corner_radius(theme::BAR_RADIUS)
            .inner_margin(Margin::symmetric(6, 5));
        bar.show(ui, |ui| {
            let row = vec2(ui.available_width(), height);
            ui.allocate_ui_with_layout(row, Layout::left_to_right(Align::Max), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                // An edit replaces a text: no file can go with it.
                let attach = ui.add_enabled_ui(!editing, |ui| {
                    icons::button(ui, icons::ATTACH, "Attach files", ROW_HEIGHT)
                });
                if attach.inner.clicked() {
                    self.files.pick(ui.ctx(), conversation);
                }
                picked = picker(ui, &mut self.search);
                let spacing = ui.spacing().item_spacing.x;
                let width = (ui.available_width() - ROW_HEIGHT - spacing).max(0.0);
                ui.allocate_ui(vec2(width, height), |ui| {
                    ScrollArea::vertical()
                        .max_height(MAX_HEIGHT)
                        .min_scrolled_height(ROW_HEIGHT)
                        .show(ui, |ui| {
                            let margin = Margin::symmetric(6, 9);
                            // Cut rather than wrapped in a narrow window.
                            let mut hint = LayoutJob::simple_singleline(
                                "Write a message".into(),
                                theme::regular(14.5),
                                colors.muted_text,
                            );
                            let room = width - f32::from(margin.left + margin.right);
                            hint.wrap = TextWrapping::truncate_at_width(room.max(0.0));
                            let hint = ui.painter().layout_job(hint);
                            let field = TextEdit::multiline(&mut draft.text)
                                .id(id)
                                .desired_rows(1)
                                .min_size(vec2(0.0, ROW_HEIGHT))
                                .desired_width(width)
                                // The bar is its frame.
                                .frame(Frame::new().inner_margin(margin))
                                .font(theme::regular(14.5))
                                .hint_text(hint)
                                .return_key(KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter));
                            let response = ui.add(field);
                            let now = response.rect.height().min(MAX_HEIGHT);
                            if now != height {
                                ui.data_mut(|data| data.insert_temp(field_height, now));
                                ui.request_repaint();
                            }
                            self.wrote |= response.changed();
                            name(ui, &response, Role::MultilineTextInput, "Message");
                            if response.has_focus()
                                && let Some(range) = TextEditState::load(ui.ctx(), id)
                                    .and_then(|state| state.cursor.char_range())
                            {
                                self.selection = Some((id, range));
                            }
                        });
                });
                clicked = icons::primary_button(ui, icons::SEND, "Send", ROW_HEIGHT).clicked();
            });
        });
        if let Some(emoji) = picked {
            let selection = self.selection.take_if(|(of, _)| *of == id);
            insert(
                ui,
                id,
                &mut draft.text,
                selection.map(|(_, range)| range),
                emoji,
            );
            self.wrote = true;
        }
        if clicked {
            ui.memory_mut(|memory| memory.request_focus(id));
        }
        rebase_mentions(&mut draft.mentions, &before, &draft.text);
        let offered = self.offered(conversation, members);
        let draft = self.drafts.entry(conversation.clone()).or_default();
        list.keep_keys(ui, id, conversation, offered, draft);
        self.mentions = list;
        let text = draft.text.trim();
        let files = !editing && self.files.has_chosen(conversation);
        if (entered || clicked) && (!text.is_empty() || files) {
            let text = text.to_owned();
            let lead = draft.text.len() - draft.text.trim_start().len();
            let mentions = std::mem::take(&mut draft.mentions)
                .into_iter()
                .map(|mention| Mention {
                    range: mention.range.start - lead..mention.range.end - lead,
                    ..mention
                })
                .collect();
            draft.text.clear();
            self.wrote = false;
            if let Some(original) = self.edits.get(conversation).map(|e| &e.message) {
                let same = original.body.trim() == text;
                let edit = Some(original.id.clone());
                self.end_edit(conversation);
                self.focus = true;
                if same {
                    return resend;
                }
                return Some(Outgoing {
                    body: text,
                    mentions,
                    reply_to: None,
                    edit,
                    files: Vec::new(),
                });
            }
            let reply_to = self.replies.remove(conversation).map(|message| message.id);
            return Some(Outgoing {
                body: text,
                mentions,
                reply_to,
                edit: None,
                files: self.files.take(conversation),
            });
        }
        resend
    }

    /// The members to offer for an `@`: none while a message being edited
    /// reads as it did, so that Enter closes the edit.
    fn offered<'a>(&self, conversation: &ConversationId, members: &'a [Member]) -> &'a [Member] {
        let text = self.drafts.get(conversation).map(|draft| &draft.text);
        let untouched = self
            .edits
            .get(conversation)
            .is_some_and(|editing| text == Some(&editing.message.body));
        if untouched { &[] } else { members }
    }

    fn show_unreacted(&mut self, ui: &mut Ui, conversation: &ConversationId) {
        let colors = theme::colors(ui.visuals());
        let Some(error) = self.unreacted.get(conversation) else {
            return;
        };
        let text = format!("Reaction not sent ({error})");
        ui.add(Label::new(RichText::new(text).color(colors.warning)).truncate());
        if ui.button("Dismiss").clicked() {
            self.unreacted.remove(conversation);
        }
    }

    /// The quote of the message being answered, and the way to drop it.
    fn show_reply(&mut self, ui: &mut Ui, conversation: &ConversationId) {
        let Some(message) = self.replies.get(conversation) else {
            return;
        };
        let who = if message.outgoing {
            "You"
        } else {
            &message.sender_name
        };
        let mut text = match message.location {
            Some(_) => message.preview().text,
            None => message.body.replace('\n', " "),
        };
        if text.is_empty() {
            text = "Original message not loaded".into();
        }
        let label = format!("Replying to {who}: {text}");
        if quoted(ui, who, &text, &label, "Cancel reply") || self.escaped(ui) {
            self.replies.remove(conversation);
        }
    }

    /// The message being rewritten, and the way to leave it as it was.
    fn show_editing(&mut self, ui: &mut Ui, conversation: &ConversationId) {
        let Some(editing) = self.edits.get(conversation) else {
            return;
        };
        let text = editing.message.body.replace('\n', " ");
        let label = format!("Editing: {text}");
        if quoted(ui, "Edit message", &text, &label, "Cancel edit") || self.escaped(ui) {
            self.end_edit(conversation);
            self.focus = true;
        }
    }

    /// Whether an Escape is for what is above the field: it closes an open menu
    /// or picker first.
    fn escaped(&self, ui: &Ui) -> bool {
        !self.keep_reply
            && !Popup::is_any_open(ui.ctx())
            && ui.input(|input| input.key_pressed(Key::Escape))
    }

    /// Lists the texts of `conversation` that were not sent, and returns one to
    /// send again.
    fn show_failed(&mut self, ui: &mut Ui, conversation: &ConversationId) -> Option<Outgoing> {
        let colors = theme::colors(ui.visuals());
        let mut resend = None;
        let mut discard = None;
        ScrollArea::vertical()
            .id_salt("failed")
            .max_height(MAX_HEIGHT)
            .show(ui, |ui| {
                let failed = self.failed.iter().enumerate();
                for (index, failed) in failed.filter(|(_, f)| f.conversation == *conversation) {
                    let what = if failed.edit.is_some() {
                        "Edit not sent"
                    } else {
                        "Not sent"
                    };
                    let text = format!("{what} ({}): {}", failed.error, failed.body);
                    ui.add(Label::new(RichText::new(text).color(colors.warning)).truncate());
                    ui.horizontal(|ui| {
                        if ui.button("Send again").clicked() {
                            resend = Some(index);
                        }
                        if ui.button("Discard").clicked() {
                            discard = Some(index);
                        }
                    });
                }
            });
        if let Some(index) = discard {
            self.failed.remove(index);
        }
        resend.map(|index| {
            let failed = self.failed.remove(index);
            Outgoing {
                body: failed.body,
                mentions: failed.mentions,
                reply_to: failed.reply_to,
                edit: failed.edit,
                files: Vec::new(),
            }
        })
    }
}

/// A message quoted above the field, named `label`, and whether its `close`
/// button was pressed.
fn quoted(ui: &mut Ui, title: &str, text: &str, label: &str, close: &str) -> bool {
    let colors = theme::colors(ui.visuals());
    let mut closed = false;
    ui.horizontal(|ui| {
        let block = ui.vertical(|ui| {
            ui.set_width((ui.available_width() - 40.0).max(0.0));
            ui.indent("quoted", |ui| {
                let title = RichText::new(title).font(theme::semibold(12.5));
                ui.add(Label::new(title.color(colors.accent)).truncate());
                let text = RichText::new(text).font(theme::regular(12.5));
                ui.add(Label::new(text.color(colors.muted_text)).truncate());
            });
        });
        let area = block.response.rect;
        let bar = Rect::from_min_size(area.min, vec2(3.0, area.height()));
        ui.painter()
            .rect_filled(bar, CornerRadius::same(2), colors.accent);
        let id = ui.scope_id().with("quoted");
        let response = ui.interact(area, id, Sense::hover());
        name(ui, &response, Role::Label, label);
        let button = ui.button("×");
        name(ui, &button, Role::Button, close);
        closed = button.clicked();
    });
    closed
}

/// Removes a press of Enter alone from the input, and says whether there was one.
fn take_enter(input: &mut eframe::egui::InputState) -> bool {
    let before = input.events.len();
    input.events.retain(|event| {
        !matches!(event, Event::Key { key: Key::Enter, pressed: true, modifiers, .. }
            if modifiers.is_none())
    });
    input.events.len() < before
}

/// The button that opens the picker, and the emoji chosen in it.
fn picker(ui: &mut Ui, search: &mut String) -> Option<&'static str> {
    let button = icons::button(ui, icons::EMOJI, "Emoji", ROW_HEIGHT);
    let mut picked = None;
    Popup::from_toggle_button_response(&button)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| picked = emoji_list(ui, search));
    if picked.is_some() {
        search.clear();
    }
    picked
}

/// The contents of a picker: a search and the emoji that match it.
pub(crate) fn emoji_list(ui: &mut Ui, search: &mut String) -> Option<&'static str> {
    let mut picked = None;
    ui.set_width(280.0);
    let field = TextEdit::singleline(search)
        .hint_text("Search emoji")
        .desired_width(f32::INFINITY);
    let response = ui.add(field);
    name(ui, &response, Role::TextInput, "Search emoji");
    ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            for (emoji, description) in emoji::matching(search) {
                let response = cell(ui, emoji).on_hover_text(description);
                name(ui, &response, Role::Button, description);
                if response.clicked() {
                    picked = Some(emoji);
                    ui.close();
                }
            }
        });
    });
    picked
}

/// One emoji of the picker, all of them the same size.
pub(crate) fn cell(ui: &mut Ui, emoji: &str) -> Response {
    let colors = theme::colors(ui.visuals());
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(CELL), Sense::click());
    if ui.is_rect_visible(rect) {
        if response.hovered() {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(6), colors.selected);
        }
        fastframe_emoji::paint_cluster(ui, emoji, rect.shrink(4.0));
    }
    response
}

/// Gives a widget the name that screen readers, and tests, know it by.
pub(crate) fn name(ui: &Ui, response: &Response, role: Role, name: &str) {
    ui.ctx()
        .accesskit_node_builder(response.id, |node| node.set_label(name));
    response.widget_info(|| WidgetInfo::labeled(role, ui.is_enabled(), name));
}

/// Puts `text` in place of the selection of the field `id`, or at its end, and
/// lets the writing go on after it.
fn insert(ui: &Ui, id: Id, draft: &mut String, selection: Option<CCursorRange>, text: &str) {
    let mut state = TextEditState::load(ui.ctx(), id).unwrap_or_default();
    let length = draft.chars().count();
    let selection = selection.or_else(|| state.cursor.char_range());
    let (start, end) = selection.map_or((length, length), |range| {
        let [start, end] = range.sorted_cursors();
        (start.index.0.min(length), end.index.0.min(length))
    });
    let byte = |index| {
        draft
            .char_indices()
            .nth(index)
            .map_or(draft.len(), |(byte, _)| byte)
    };
    draft.replace_range(byte(start)..byte(end), text);
    let after = CCursor::new(start + text.chars().count());
    state.cursor.set_char_range(Some(CCursorRange::one(after)));
    state.store(ui.ctx(), id);
    ui.memory_mut(|memory| memory.request_focus(id));
}
