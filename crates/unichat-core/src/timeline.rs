//! The messages of the open conversation.

use std::collections::{HashMap, HashSet, VecDeque};

use crate::{
    BackendError, Change, ChangeKind, ConversationId, DELETED_TEXT, DomainEvent, Message,
    MessageId, PageToken, Quote, Reaction,
};

/// How many messages a [`Timeline`] keeps in memory at most.
pub const MAX_MESSAGES: usize = 400;

/// How many edits and reactions of one message are remembered at most.
/// Reactions are forgotten before edits.
const MAX_CHANGES: usize = 200;

/// The page of history a [`Timeline`] is busy with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Load<'a> {
    Idle,
    Loading {
        older: bool,
    },
    Failed {
        older: bool,
        error: &'a BackendError,
    },
}

/// The messages of one open conversation, kept by pages so that an evicted one
/// can be asked for again. It performs no I/O: the caller sends what
/// [`take_request`](Self::take_request) returns and hands the events back.
#[derive(Debug)]
pub struct Timeline {
    conversation: ConversationId,
    /// Oldest first.
    pages: VecDeque<Page>,
    /// The one page wanted, under way, or failed.
    request: Option<Request>,
    /// The newest messages were evicted.
    detached: bool,
    /// Live messages that arrived since the newest page was wanted, which that
    /// page may not hold.
    arrived: Vec<Message>,
    /// The newest page under way may predate a gap.
    stale: bool,
    /// The requests since the last page with messages, to notice a circle.
    fruitless: Vec<PageToken>,
    /// Edits and reactions by the message they change, also of messages not
    /// kept: they may load later.
    changes: HashMap<MessageId, Vec<Change>>,
    /// What each known change changes.
    targets: HashMap<MessageId, MessageId>,
    /// What was taken back. Never forgotten: deleted content must not return.
    removed: HashSet<MessageId>,
    /// The edits the network refused.
    refused: HashSet<MessageId>,
    /// The quoted messages as they arrived, kept past their eviction.
    quoted: HashMap<MessageId, Message>,
    /// The kept messages that look different from how they arrived.
    changed: HashMap<MessageId, Message>,
}

#[derive(Debug)]
struct Page {
    /// Asks for the page before this one.
    older: Option<PageToken>,
    messages: Vec<Message>,
}

#[derive(Debug)]
struct Request {
    /// `None` for the newest page.
    before: Option<PageToken>,
    state: State,
}

#[derive(Debug)]
enum State {
    Wanted,
    Sent,
    Failed(BackendError),
}

impl Timeline {
    /// Starts by wanting the newest page.
    pub fn new(conversation: ConversationId) -> Self {
        let mut timeline = Self {
            conversation,
            pages: VecDeque::new(),
            request: None,
            detached: false,
            arrived: Vec::new(),
            stale: false,
            fruitless: Vec::new(),
            changes: HashMap::new(),
            targets: HashMap::new(),
            removed: HashSet::new(),
            refused: HashSet::new(),
            quoted: HashMap::new(),
            changed: HashMap::new(),
        };
        timeline.want(None);
        timeline
    }

    pub fn conversation(&self) -> &ConversationId {
        &self.conversation
    }

    /// Oldest first, as they are now.
    pub fn messages(&self) -> impl Iterator<Item = &Message> {
        self.arrived_messages()
            .map(|message| self.changed.get(&message.id).unwrap_or(message))
    }

    /// Oldest first, as they arrived.
    fn arrived_messages(&self) -> impl Iterator<Item = &Message> {
        self.pages.iter().flat_map(|page| &page.messages)
    }

    pub fn load(&self) -> Load<'_> {
        let Some(request) = &self.request else {
            return Load::Idle;
        };
        let older = request.before.is_some();
        match &request.state {
            State::Wanted | State::Sent => Load::Loading { older },
            State::Failed(error) => Load::Failed { older, error },
        }
    }

    pub fn has_older(&self) -> bool {
        self.pages.front().is_some_and(|page| page.older.is_some())
    }

    /// Whether the newest messages are kept, or still to come.
    pub fn is_at_latest(&self) -> bool {
        !self.detached
    }

    /// The `before` of the page to ask the backend for now, if any.
    pub fn take_request(&mut self) -> Option<Option<PageToken>> {
        let request = self.request.as_mut()?;
        if !matches!(request.state, State::Wanted) {
            return None;
        }
        request.state = State::Sent;
        Some(request.before.clone())
    }

    /// Wants the page before the oldest message, unless one is under way or
    /// failed.
    pub fn load_older(&mut self) {
        if self.request.is_none()
            && let Some(older) = self.pages.front().and_then(|page| page.older.clone())
        {
            self.want(Some(older));
        }
    }

    /// Wants the newest page, instead of an older one if need be.
    pub fn load_latest(&mut self) {
        let under_way = matches!(
            &self.request,
            Some(Request {
                before: None,
                state: State::Wanted | State::Sent,
            })
        );
        if !under_way {
            self.want(None);
        }
    }

    /// Wants the failed page again.
    pub fn retry(&mut self) {
        if let Some(request) = &mut self.request
            && matches!(request.state, State::Failed(_))
        {
            request.state = State::Wanted;
        }
    }

    /// Takes in an event. Those of other conversations, and pages that are not
    /// under way, change nothing.
    pub fn apply(&mut self, event: &DomainEvent) {
        match event {
            DomainEvent::MessageChanged {
                conversation_id,
                change,
            } if *conversation_id == self.conversation => self.take_in(change),
            DomainEvent::HistoryLoaded {
                conversation_id,
                before,
                messages,
                older,
            } if self.is_under_way(conversation_id, before) => {
                self.request = None;
                if let Some(before) = before {
                    self.add_older(before, messages, older.clone());
                } else {
                    self.replace(messages, older.clone());
                }
                self.show_changes();
            }
            DomainEvent::HistoryFailed {
                conversation_id,
                before,
                error,
            } if self.is_under_way(conversation_id, before) => {
                self.stale = false;
                self.request = Some(Request {
                    before: before.clone(),
                    state: State::Failed(error.clone()),
                });
            }
            DomainEvent::MessageReceived(message)
                if message.conversation_id == self.conversation =>
            {
                self.receive(message);
                self.show_changes();
            }
            DomainEvent::MessagesMissed(id) if *id == self.conversation => match &self.request {
                Some(Request {
                    before: None,
                    state,
                }) => self.stale |= matches!(state, State::Sent),
                // The gap is after the messages kept.
                _ if self.detached => {}
                _ => self.want(None),
            },
            _ => {}
        }
    }

    fn take_in(&mut self, change: &Change) {
        let target = change.target.clone();
        if change.kind == ChangeKind::Removal {
            if !self.removed.insert(target.clone()) {
                return;
            }
        } else if change.kind == ChangeKind::Refusal {
            if !self.refused.insert(target.clone()) {
                return;
            }
        } else {
            if self.targets.contains_key(&change.id) {
                return;
            }
            self.targets.insert(change.id.clone(), target.clone());
            let changes = self.changes.entry(target.clone()).or_default();
            if changes.len() == MAX_CHANGES {
                // A reaction goes first: losing the newest edit would bring
                // back text its sender replaced.
                let reaction = |c: &Change| matches!(c.kind, ChangeKind::Reaction { .. });
                changes.remove(changes.iter().position(reaction).unwrap_or(0));
            }
            let at = changes.partition_point(|known| known.sent_at <= change.sent_at);
            changes.insert(at, change.clone());
        }
        // A removed or refused edit or reaction changes what it had changed.
        let changed = self.targets.get(&target).unwrap_or(&target).clone();
        self.show_again(&changed);
    }

    /// Works out anew how `id` and the replies to it look.
    fn show_again(&mut self, id: &MessageId) {
        let affected: Vec<MessageId> = self
            .arrived_messages()
            .filter(|message| {
                message.id == *id || message.reply.as_ref().is_some_and(|r| r.to == *id)
            })
            .map(|message| message.id.clone())
            .collect();
        for id in affected {
            let Some(message) = self.arrived_messages().find(|m| m.id == id) else {
                continue;
            };
            match self.as_now(message) {
                Some(now) => self.changed.insert(id, now),
                None => self.changed.remove(&id),
            };
        }
    }

    /// Works out how all the kept messages look, when the pages change.
    fn show_changes(&mut self) {
        let wanted: HashSet<&MessageId> = self
            .arrived_messages()
            .filter_map(|message| Some(&message.reply.as_ref()?.to))
            .collect();
        let found: Vec<Message> = self
            .arrived_messages()
            .filter(|m| wanted.contains(&m.id) && !self.quoted.contains_key(&m.id))
            .cloned()
            .collect();
        self.quoted.extend(
            found
                .into_iter()
                .map(|message| (message.id.clone(), message)),
        );
        self.changed = self
            .arrived_messages()
            .filter_map(|message| Some((message.id.clone(), self.as_now(message)?)))
            .collect();
    }

    /// `message` as it looks now, unless it looks as it arrived.
    fn as_now(&self, message: &Message) -> Option<Message> {
        let mut now = self.changed_alone(message);
        if let Some(reply) = &message.reply
            && !self.removed.contains(&message.id)
        {
            let original = self.quoted.get(&reply.to);
            let quoted = match original {
                Some(original) => Some(quote(
                    self.changed_alone(original).as_ref().unwrap_or(original),
                )),
                // Known to be deleted without ever being seen.
                None => self.removed.contains(&reply.to).then(|| Quote {
                    sender_name: String::new(),
                    outgoing: false,
                    text: DELETED_TEXT.into(),
                }),
            };
            if let Some(quoted) = quoted {
                let now = now.get_or_insert_with(|| message.clone());
                if let Some(reply) = &mut now.reply {
                    reply.quote = Some(quoted);
                }
            }
        }
        now
    }

    /// The same, leaving its own quote aside.
    fn changed_alone(&self, message: &Message) -> Option<Message> {
        if self.removed.contains(&message.id) {
            return Some(deleted(message));
        }
        let changes = self.changes.get(&message.id)?;
        let kept: Vec<&Change> = changes
            .iter()
            .filter(|change| !self.removed.contains(&change.id))
            .filter(|change| {
                !matches!(change.kind, ChangeKind::Edit { .. })
                    || !self.refused.contains(&change.id)
            })
            .collect();
        Some(with(message, &kept))
    }

    fn want(&mut self, before: Option<PageToken>) {
        self.request = Some(Request {
            before,
            state: State::Wanted,
        });
    }

    fn is_under_way(&self, conversation: &ConversationId, before: &Option<PageToken>) -> bool {
        *conversation == self.conversation
            && self.request.as_ref().is_some_and(|request| {
                request.before == *before && matches!(request.state, State::Sent)
            })
    }

    fn len(&self) -> usize {
        self.pages.iter().map(|page| page.messages.len()).sum()
    }

    fn contains(&self, id: &MessageId) -> bool {
        self.messages().any(|message| message.id == *id)
    }

    fn receive(&mut self, message: &Message) {
        if let Some(Request {
            before: None,
            state,
        }) = &self.request
        {
            if self.arrived.len() == MAX_MESSAGES {
                self.arrived.remove(0);
                self.stale |= matches!(state, State::Sent);
            }
            self.arrived.push(message.clone());
        }
        if self.detached || self.contains(&message.id) {
            return;
        }
        if let Some(newest) = self.pages.back_mut() {
            newest.messages.push(message.clone());
            self.evict_oldest();
        }
    }

    /// Replaces everything with the newest page.
    fn replace(&mut self, messages: &[Message], older: Option<PageToken>) {
        self.pages.clear();
        self.detached = false;
        self.fruitless.clear();
        let mut messages = self.unknown(messages);
        messages.drain(..messages.len().saturating_sub(MAX_MESSAGES));
        let mut missing = Vec::new();
        for message in self.arrived.drain(..) {
            if messages.iter().any(|known| known.id == message.id) {
                continue;
            }
            let after = messages
                .iter()
                .rposition(|known| known.sent_at <= message.sent_at);
            // Between it and the page others may be missing; it comes with
            // the older pages.
            if after.is_none() && older.is_some() && !messages.is_empty() {
                continue;
            }
            messages.insert(after.map_or(0, |index| index + 1), message.clone());
            missing.push(message);
        }
        self.pages.push_back(Page { older, messages });
        if std::mem::take(&mut self.stale) {
            // The next answer may miss them too.
            self.arrived = missing;
            self.want(None);
        }
        self.evict_oldest();
    }

    fn add_older(&mut self, before: &PageToken, messages: &[Message], older: Option<PageToken>) {
        let mut messages = self.unknown(messages);
        if messages.is_empty() {
            self.fruitless.push(before.clone());
            if let Some(oldest) = self.pages.front_mut() {
                oldest.older = older.filter(|older| !self.fruitless.contains(older));
            }
            return;
        }
        self.fruitless.clear();
        messages.drain(..messages.len().saturating_sub(MAX_MESSAGES));
        self.pages.push_front(Page { older, messages });
        // Only as many as needed: the page may be on screen.
        let mut excess = self.len().saturating_sub(MAX_MESSAGES);
        if excess > 0 {
            self.detached = true;
            self.arrived.clear();
        }
        while excess > 0
            && let Some(newest) = self.pages.back_mut()
        {
            let kept = newest.messages.len().saturating_sub(excess);
            excess -= newest.messages.len() - kept;
            newest.messages.truncate(kept);
            if kept == 0 {
                self.pages.pop_back();
            }
        }
    }

    /// The `messages` that are not kept yet, each of them once.
    fn unknown(&self, messages: &[Message]) -> Vec<Message> {
        let mut seen: HashSet<&MessageId> =
            self.arrived_messages().map(|message| &message.id).collect();
        messages
            .iter()
            .filter(|message| seen.insert(&message.id))
            .cloned()
            .collect()
    }

    /// Evicts the oldest pages while there are too many messages. When a single
    /// page is too long, drops its start and asks for the newest page again.
    fn evict_oldest(&mut self) {
        while self.len() > MAX_MESSAGES {
            if self.pages.len() > 1 {
                self.pages.pop_front();
                // It was to go before the evicted page.
                if self.request.as_ref().is_some_and(|r| r.before.is_some()) {
                    self.request = None;
                }
            } else if let Some(page) = self.pages.front_mut() {
                page.messages.drain(..page.messages.len() - MAX_MESSAGES);
                // A failed one waits for its retry.
                if self.request.as_ref().is_none_or(|r| r.before.is_some()) {
                    self.want(None);
                }
            }
        }
    }
}

/// What is left of a deleted message.
fn deleted(message: &Message) -> Message {
    Message {
        body: String::new(),
        spans: Vec::new(),
        attachments: Vec::new(),
        reactions: Vec::new(),
        reply: None,
        edited: false,
        link_preview: None,
        location: None,
        deleted: true,
        ..message.clone()
    }
}

/// `message` after its `changes`, which come oldest first.
fn with(message: &Message, changes: &[&Change]) -> Message {
    let mut message = message.clone();
    for change in changes {
        match &change.kind {
            ChangeKind::Edit {
                body,
                spans,
                preview,
                hidden,
                location,
            } if change.sender == message.sender => {
                message.body = body.clone();
                message.spans = spans.clone();
                message.link_preview = preview.clone();
                // A new place is not a rewritten text.
                match location {
                    Some(location) => message.location = Some(location.clone()),
                    None => message.edited |= !hidden,
                }
            }
            ChangeKind::Reaction {
                emoji,
                sender_name,
                outgoing,
            } => {
                let again = |r: &&mut Reaction| r.sender == change.sender && r.emoji == *emoji;
                if let Some(reaction) = message.reactions.iter_mut().find(again) {
                    reaction.ids.push(change.id.clone());
                } else {
                    message.reactions.push(Reaction {
                        ids: vec![change.id.clone()],
                        sender: change.sender.clone(),
                        sender_name: sender_name.clone(),
                        outgoing: *outgoing,
                        emoji: emoji.clone(),
                    });
                }
            }
            ChangeKind::Edit { .. } | ChangeKind::Removal | ChangeKind::Refusal => {}
        }
    }
    message
}

fn quote(original: &Message) -> Quote {
    let text = if original.deleted {
        DELETED_TEXT.into()
    } else {
        original.preview().text
    };
    Quote {
        sender_name: original.sender_name.clone(),
        outgoing: original.outgoing,
        text,
    }
}

#[cfg(test)]
mod tests;
