//! How many messages of a room the owner has not read. The backend sends no
//! count, only what the owner read, here or on another device.

use std::collections::VecDeque;

use serde_json::Value;

/// How many of the latest events are remembered, which caps the count.
const KEPT: usize = 500;

#[derive(Default)]
pub(crate) struct Unread {
    /// The latest events of the timeline, oldest first. Receipts may point to
    /// any of them, not only to messages.
    events: VecDeque<Seen>,
    /// The event and time of the owner's latest read receipt.
    receipt: Option<(String, i64)>,
    fully_read: Option<String>,
    marked_unread: bool,
}

struct Seen {
    id: String,
    sent_at: i64,
    kind: Kind,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// A message of the owner, which also means they read what came before.
    Own,
    /// A message of someone else.
    Message,
    Other,
}

impl Unread {
    pub(crate) fn event(&mut self, id: &str, sent_at: i64, kind: Kind) {
        if id.is_empty() || self.events.iter().any(|seen| seen.id == id) {
            return;
        }
        if self.events.len() == KEPT {
            self.events.pop_front();
        }
        self.events.push_back(Seen {
            id: id.into(),
            sent_at,
            kind,
        });
    }

    /// Takes in the content of an `m.receipt` event.
    pub(crate) fn receipt(&mut self, content: &Value, owner: &str) {
        for (event_id, receipts) in content.as_object().into_iter().flatten() {
            for kind in ["m.read", "m.read.private"] {
                if let Some(receipt) = receipts[kind].get(owner) {
                    let at = receipt["ts"].as_i64().unwrap_or_default();
                    self.receipt = Some((event_id.clone(), at));
                }
            }
        }
    }

    /// Takes in one account data event of the room.
    pub(crate) fn account_data(&mut self, kind: &str, content: &Value) {
        match kind {
            "m.fully_read" => {
                self.fully_read = content["event_id"].as_str().map(str::to_owned);
            }
            "m.marked_unread" => self.marked_unread = content["unread"] == true,
            _ => {}
        }
    }

    /// Without anything that says otherwise, what the first sync brought was
    /// read.
    pub(crate) fn assume_read(&mut self) {
        if self.receipt.is_none()
            && self.position(self.fully_read.as_deref()).is_none()
            && let Some(last) = self.events.back()
        {
            self.receipt = Some((last.id.clone(), last.sent_at));
        }
    }

    /// The event that reading the whole room points to.
    pub(crate) fn latest(&self) -> Option<&str> {
        self.events.back().map(|seen| seen.id.as_str())
    }

    pub(crate) fn is_marked_unread(&self) -> bool {
        self.marked_unread
    }

    /// Nothing new is waiting: only the mark makes the room count as unread.
    pub(crate) fn only_marked(&self) -> bool {
        self.marked_unread && self.new_messages() == 0
    }

    pub(crate) fn count(&self) -> u32 {
        self.new_messages().max(u32::from(self.marked_unread))
    }

    fn new_messages(&self) -> u32 {
        let receipt = self.receipt.as_ref();
        let by_receipt = receipt.and_then(|(id, _)| self.position(Some(id)));
        let own = self.events.iter().rposition(|seen| seen.kind == Kind::Own);
        let read = by_receipt
            .max(self.position(self.fully_read.as_deref()))
            .max(own);
        // A receipt for an event that is not remembered still tells the time.
        let read_at = receipt.filter(|_| by_receipt.is_none()).map(|(_, at)| *at);
        let unread = self
            .events
            .iter()
            .skip(read.map_or(0, |index| index + 1))
            .filter(|seen| seen.kind == Kind::Message)
            .filter(|seen| read_at.is_none_or(|at| seen.sent_at > at))
            .count();
        u32::try_from(unread).unwrap_or(u32::MAX)
    }

    fn position(&self, id: Option<&str>) -> Option<usize> {
        let id = id?;
        self.events.iter().position(|seen| seen.id == id)
    }
}
