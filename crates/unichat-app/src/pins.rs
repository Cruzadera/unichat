//! The conversations kept at the top of the list.

use std::path::PathBuf;

use unichat_core::{Conversation, ConversationId};
use unichat_store::{load_pins, save_pins};

pub(crate) struct Pins {
    /// `None` keeps them for this run only.
    path: Option<PathBuf>,
    /// The latest pinned first.
    ids: Vec<ConversationId>,
    pub(crate) error: Option<String>,
    /// The file could not be read: nothing is saved over it.
    damaged: bool,
}

impl Pins {
    pub(crate) fn load(path: Option<PathBuf>) -> Self {
        let loaded = path.as_deref().map_or_else(|| Ok(Vec::new()), load_pins);
        let (ids, error) = match loaded {
            Ok(ids) => (ids, None),
            Err(error) => (Vec::new(), Some(error)),
        };
        Self {
            path,
            ids,
            damaged: error.is_some(),
            error: error.map(|error| format!("The pins could not be read: {error}")),
        }
    }

    pub(crate) fn contains(&self, id: &ConversationId) -> bool {
        self.ids.contains(id)
    }

    pub(crate) fn set(&mut self, id: &ConversationId, pinned: bool) {
        self.ids.retain(|other| other != id);
        if pinned {
            self.ids.insert(0, id.clone());
        }
        if let Some(path) = self.path.as_deref().filter(|_| !self.damaged) {
            let saved = save_pins(path, &self.ids);
            self.error = saved
                .err()
                .map(|error| format!("The pins could not be saved: {error}"));
        }
    }

    /// Moves the pinned ones to the top; the others keep their order.
    pub(crate) fn sort(&self, conversations: &mut [&Conversation]) {
        conversations.sort_by_key(|conversation| {
            let place = self.ids.iter().position(|id| *id == conversation.id);
            place.unwrap_or(usize::MAX)
        });
    }
}
