//! The members offered above the field while an `@` is written.

use eframe::egui::{
    Button, EventFilter, Id, Key, Modifiers, RichText, Role, ScrollArea, Ui,
    text::{CCursor, CCursorRange},
    text_edit::TextEditState,
};
use unichat_core::{
    ContactId, ConversationId, Member, Mention, matching, mention_query, rebase_mentions,
};

use crate::{composer::name, theme};

const ROW_HEIGHT: f32 = 26.0;
/// Five members, and the list scrolls to the others.
const MAX_HEIGHT: f32 = 5.0 * (ROW_HEIGHT + 3.0);

/// What is written in a conversation and not sent.
#[derive(Default)]
pub(crate) struct Draft {
    pub(crate) text: String,
    pub(crate) mentions: Vec<Mention>,
}

#[derive(Default)]
pub(crate) struct MentionList {
    /// The `@` the list was last open for, and the member marked in it.
    selected: Option<(ConversationId, usize, usize)>,
    /// The `@` whose list was closed with Escape.
    dismissed: Option<(ConversationId, usize)>,
    /// The pointer was over the list, which a click there takes the focus to.
    hovered: bool,
    /// Someone was chosen: the field is to have the focus again.
    refocus: bool,
}

/// An `@` with members to offer.
struct Asked<'a> {
    at: usize,
    cursor: usize,
    found: Vec<&'a Member>,
}

impl MentionList {
    /// Handles the keys and clicks of the list of the field `id`, before the
    /// field sees them, and draws it.
    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        id: Id,
        conversation: &ConversationId,
        members: &[Member],
        draft: &mut Draft,
    ) {
        let focused = ui.memory(|memory| memory.has_focus(id));
        let Some(asked) = self.asked(ui, id, conversation, members, draft) else {
            self.selected = None;
            self.hovered = false;
            return;
        };
        if !focused && !self.hovered {
            return;
        }
        let count = asked.found.len();
        let mut selected = match &self.selected {
            Some((of, at, index)) if of == conversation && *at == asked.at => *index,
            _ => 0,
        }
        .min(count - 1);
        let mut moved = false;
        let mut chosen = None;
        if focused {
            let pressed = |key| ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
            if pressed(Key::Escape) {
                self.dismissed = Some((conversation.clone(), asked.at));
                self.selected = None;
                self.hovered = false;
                return;
            }
            if pressed(Key::ArrowDown) {
                selected = (selected + 1) % count;
                moved = true;
            }
            if pressed(Key::ArrowUp) {
                selected = (selected + count - 1) % count;
                moved = true;
            }
            if pressed(Key::Enter) || pressed(Key::Tab) {
                chosen = Some(selected);
            }
        }
        // A pointer resting over the list does not take the mark from the keys.
        let pointed = ui.input(|input| input.pointer.is_moving());
        let list = ScrollArea::vertical()
            .id_salt("mentions")
            .max_height(MAX_HEIGHT)
            .show(ui, |ui| {
                for (index, member) in asked.found.iter().enumerate() {
                    let mut text = RichText::new(&member.name).font(theme::regular(13.5));
                    if let Some(phone) = &member.phone {
                        text = RichText::new(format!("{}  +{phone}", member.name))
                            .font(theme::regular(13.5));
                    }
                    let row = Button::selectable(index == selected, text);
                    let response = ui.add_sized([ui.available_width(), ROW_HEIGHT], row);
                    name(
                        ui,
                        &response,
                        Role::Button,
                        &format!("Mention {}", member.name),
                    );
                    if moved && index == selected {
                        response.scroll_to_me(None);
                    }
                    if pointed && response.hovered() {
                        selected = index;
                    }
                    if response.clicked() {
                        chosen = Some(index);
                    }
                }
            });
        self.hovered = ui.rect_contains_pointer(list.inner_rect);
        self.selected = Some((conversation.clone(), asked.at, selected));
        if let Some(index) = chosen {
            insert(ui, id, draft, asked.at, asked.cursor, asked.found[index]);
            self.selected = None;
            self.hovered = false;
            self.refocus = true;
        }
    }

    /// Keeps Tab, the arrows and Escape for the list, rather than for moving
    /// the focus, while there is one. Call after the field is drawn.
    pub(crate) fn keep_keys(
        &mut self,
        ui: &Ui,
        id: Id,
        conversation: &ConversationId,
        members: &[Member],
        draft: &Draft,
    ) {
        // After the field, which gives the focus up on a click elsewhere.
        if std::mem::take(&mut self.refocus) {
            ui.memory_mut(|memory| memory.request_focus(id));
        }
        if self.asked(ui, id, conversation, members, draft).is_none() {
            return;
        }
        let filter = EventFilter {
            tab: true,
            horizontal_arrows: true,
            vertical_arrows: true,
            escape: true,
        };
        ui.memory_mut(|memory| memory.set_focus_lock_filter(id, filter));
    }

    fn asked<'a>(
        &mut self,
        ui: &Ui,
        id: Id,
        conversation: &ConversationId,
        members: &'a [Member],
        draft: &Draft,
    ) -> Option<Asked<'a>> {
        if members.is_empty() {
            return None;
        }
        let range = TextEditState::load(ui.ctx(), id)?.cursor.char_range()?;
        let [start, end] = range.sorted_cursors();
        if start.index != end.index {
            return None;
        }
        let cursor = draft
            .text
            .char_indices()
            .nth(end.index.0)
            .map_or(draft.text.len(), |(byte, _)| byte);
        let query = mention_query(&draft.text[..cursor]).filter(|(at, _)| {
            !draft
                .mentions
                .iter()
                .any(|mention| mention.range.contains(at))
        });
        let Some((at, query)) = query else {
            self.dismissed = None;
            return None;
        };
        if self
            .dismissed
            .as_ref()
            .is_some_and(|(of, closed)| of == conversation && *closed == at)
        {
            return None;
        }
        let found = matching(members, query);
        (!found.is_empty()).then_some(Asked { at, cursor, found })
    }
}

/// Writes `@Name` over the `@` and what was searched, and remembers who it is.
fn insert(ui: &Ui, id: Id, draft: &mut Draft, at: usize, cursor: usize, member: &Member) {
    let shown = format!("@{}", member.name.replace(['\n', '\r'], " "));
    let mut written = shown.clone();
    if !draft.text[cursor..].starts_with(char::is_whitespace) {
        written.push(' ');
    }
    let before = draft.text.clone();
    draft.text.replace_range(at..cursor, &written);
    rebase_mentions(&mut draft.mentions, &before, &draft.text);
    draft.mentions.push(Mention {
        user: ContactId::new(member.id.as_str()),
        range: at..at + shown.len(),
    });
    let after = draft.text[..at + written.len()].chars().count();
    let mut state = TextEditState::load(ui.ctx(), id).unwrap_or_default();
    state
        .cursor
        .set_char_range(Some(CCursorRange::one(CCursor::new(after))));
    state.store(ui.ctx(), id);
}
