//! Where messages are written: the drafts, the emoji picker, and the texts
//! that could not be sent.

use std::collections::HashMap;

use eframe::egui::{
    Button, CornerRadius, Event, Id, Key, KeyboardShortcut, Label, Margin, Modifiers, Popup,
    PopupCloseBehavior, Response, RichText, Role, ScrollArea, Sense, TextEdit, Ui, Vec2,
    WidgetInfo,
    text::{CCursor, CCursorRange},
    text_edit::TextEditState,
    vec2,
};
use unichat_core::{BackendError, ConversationId};

use crate::{emoji, theme};

/// How tall the field and the list of failed texts grow before they scroll.
const MAX_HEIGHT: f32 = 120.0;
const ROW_HEIGHT: f32 = 32.0;
const EMOJI_BUTTON: f32 = 36.0;
const SEND_BUTTON: f32 = 64.0;
/// The side of an emoji in the picker.
const CELL: f32 = 30.0;

#[derive(Default)]
pub(crate) struct Composer {
    /// What was written and not sent in each conversation.
    drafts: HashMap<ConversationId, String>,
    search: String,
    /// The selection of the field while it was last written in. The field
    /// forgets it on losing the focus, as it does to the picker.
    selection: Option<(Id, CCursorRange)>,
    failed: Vec<Failed>,
    /// The owner changed the text since it was last asked.
    wrote: bool,
}

struct Failed {
    conversation: ConversationId,
    body: String,
    error: BackendError,
}

impl Composer {
    /// Keeps a text that was not sent, until the owner decides about it.
    pub(crate) fn failed(
        &mut self,
        conversation: ConversationId,
        body: String,
        error: BackendError,
    ) {
        self.failed.push(Failed {
            conversation,
            body,
            error,
        });
    }

    /// Whether the owner changed a text since the last call.
    pub(crate) fn take_wrote(&mut self) -> bool {
        std::mem::take(&mut self.wrote)
    }

    /// Returns a text to send to `conversation`.
    pub(crate) fn show(&mut self, ui: &mut Ui, conversation: &ConversationId) -> Option<String> {
        let resend = self.show_failed(ui, conversation);
        let id = Id::unique(("composer", conversation.as_str()));
        // Taken before the field sees it: Shift+Enter is what breaks lines.
        let entered = ui.memory(|memory| memory.has_focus(id)) && ui.input_mut(take_enter);
        let draft = self.drafts.entry(conversation.clone()).or_default();
        let mut clicked = false;
        let mut picked = None;
        ui.horizontal(|ui| {
            let spacing = ui.spacing().item_spacing.x;
            let width = ui.available_width() - EMOJI_BUTTON - SEND_BUTTON - 2.0 * spacing;
            let width = width.max(0.0);
            ui.allocate_ui(vec2(width, 0.0), |ui| {
                ScrollArea::vertical()
                    .max_height(MAX_HEIGHT)
                    .show(ui, |ui| {
                        let field = TextEdit::multiline(draft)
                            .id(id)
                            .desired_rows(1)
                            .desired_width(width)
                            .margin(Margin::symmetric(10, 7))
                            .font(theme::regular(14.5))
                            .hint_text("Write a message")
                            .return_key(KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter));
                        let response = ui.add(field);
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
            picked = picker(ui, &mut self.search);
            let send = Button::new(RichText::new("Send").color(theme::ON_ACCENT))
                .min_size(vec2(SEND_BUTTON, ROW_HEIGHT));
            clicked = ui.add(send.fill(theme::ACCENT)).clicked();
        });
        if let Some(emoji) = picked {
            let selection = self.selection.take_if(|(of, _)| *of == id);
            insert(ui, id, draft, selection.map(|(_, range)| range), emoji);
            self.wrote = true;
        }
        if clicked {
            ui.memory_mut(|memory| memory.request_focus(id));
        }
        let text = draft.trim();
        if (entered || clicked) && !text.is_empty() {
            let text = text.to_owned();
            draft.clear();
            self.wrote = false;
            return Some(text);
        }
        resend
    }

    /// Lists the texts of `conversation` that were not sent, and returns one to
    /// send again.
    fn show_failed(&mut self, ui: &mut Ui, conversation: &ConversationId) -> Option<String> {
        let mut resend = None;
        let mut discard = None;
        ScrollArea::vertical()
            .id_salt("failed")
            .max_height(MAX_HEIGHT)
            .show(ui, |ui| {
                let failed = self.failed.iter().enumerate();
                for (index, failed) in failed.filter(|(_, f)| f.conversation == *conversation) {
                    let text = format!("Not sent ({}): {}", failed.error, failed.body);
                    ui.add(Label::new(RichText::new(text).color(theme::WARNING)).truncate());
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
        resend.map(|index| self.failed.remove(index).body)
    }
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
    let button = ui.add(Button::new("🙂").min_size(vec2(EMOJI_BUTTON, ROW_HEIGHT)));
    name(ui, &button, Role::Button, "Emoji");
    let mut picked = None;
    Popup::from_toggle_button_response(&button)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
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
        });
    if picked.is_some() {
        search.clear();
    }
    picked
}

/// One emoji of the picker, all of them the same size.
fn cell(ui: &mut Ui, emoji: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(CELL), Sense::click());
    if ui.is_rect_visible(rect) {
        if response.hovered() {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(6), theme::SELECTED);
        }
        fastframe_emoji::paint_cluster(ui, emoji, rect.shrink(4.0));
    }
    response
}

/// Gives a widget the name that screen readers, and tests, know it by.
fn name(ui: &Ui, response: &Response, role: Role, name: &str) {
    ui.ctx()
        .accesskit_node_builder(response.id, |node| node.set_label(name));
    response.widget_info(|| WidgetInfo::labeled(role, true, name));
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
