//! When a new message is announced, and which sound it calls for.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use crate::ConversationId;

/// Messages of a chat this close together are announced once.
const BURST: Duration = Duration::from_secs(5);
/// How long a limited chat stays quiet after being announced.
const QUIET: Duration = Duration::from_secs(10 * 60);

/// The sound a message calls for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cue {
    Message,
    /// A mention of the owner, or a reply to them.
    Mention,
}

/// The sound of a new message; `None` for a group message that does not
/// address the owner while group sounds are off.
pub fn cue(is_group: bool, for_owner: bool, group_sounds: bool) -> Option<Cue> {
    if for_owner {
        Some(Cue::Mention)
    } else {
        (!is_group || group_sounds).then_some(Cue::Message)
    }
}

/// The chats that are announced once and then stay quiet for a while.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RepeatLimit {
    #[default]
    Off,
    Direct,
    Groups,
    All,
}

impl RepeatLimit {
    pub fn covers(self, is_group: bool) -> bool {
        match self {
            Self::Off => false,
            Self::Direct => !is_group,
            Self::Groups => is_group,
            Self::All => true,
        }
    }
}

/// When each chat was last announced.
#[derive(Default)]
pub struct Throttle {
    announced: HashMap<ConversationId, Announced>,
}

#[derive(Clone, Copy)]
struct Announced {
    at: Instant,
    /// The last time for something addressing the owner.
    for_owner: Option<Instant>,
}

impl Throttle {
    /// Whether to announce a message of `conversation` arriving at `now`.
    /// What addresses the owner is only held back by the like just before it.
    pub fn admit(
        &mut self,
        conversation: &ConversationId,
        for_owner: bool,
        limited: bool,
        now: Instant,
    ) -> bool {
        let last = self.announced.get(conversation).copied();
        let (since, wait) = if for_owner {
            (last.and_then(|last| last.for_owner), BURST)
        } else {
            let wait = if limited { QUIET } else { BURST };
            (last.map(|last| last.at), wait)
        };
        if since.is_some_and(|since| now < since + wait) {
            return false;
        }
        let for_owner = if for_owner {
            Some(now)
        } else {
            last.and_then(|last| last.for_owner)
        };
        let announced = Announced { at: now, for_owner };
        self.announced.insert(conversation.clone(), announced);
        true
    }

    /// The chat was read: its next message is announced.
    pub fn reset(&mut self, conversation: &ConversationId) {
        self.announced.remove(conversation);
    }
}
