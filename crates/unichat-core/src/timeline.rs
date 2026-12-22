//! The messages of the open conversation.

use std::collections::{HashSet, VecDeque};

use crate::{BackendError, ConversationId, DomainEvent, Message, MessageId, PageToken};

/// How many messages a [`Timeline`] keeps in memory at most.
pub const MAX_MESSAGES: usize = 400;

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
        };
        timeline.want(None);
        timeline
    }

    pub fn conversation(&self) -> &ConversationId {
        &self.conversation
    }

    /// Oldest first.
    pub fn messages(&self) -> impl Iterator<Item = &Message> {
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
        let mut seen: HashSet<&MessageId> = self.messages().map(|message| &message.id).collect();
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

#[cfg(test)]
mod tests;
