use std::cmp::Reverse;

use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

use crate::{Conversation, ConversationId, DomainEvent};

/// Conversations from every network, most recent first.
#[derive(Clone, Debug, Default)]
pub struct ConversationList {
    conversations: Vec<Conversation>,
}

impl ConversationList {
    /// Updates the list. Events about unknown conversations change nothing,
    /// except `ConversationUpdated`, which adds the conversation.
    pub fn apply(&mut self, event: &DomainEvent) {
        match event {
            DomainEvent::ConversationsReplaced(conversations) => {
                self.conversations.clone_from(conversations);
            }
            DomainEvent::ConversationUpdated(updated) => match self.find_mut(&updated.id) {
                Some(known) => known.clone_from(updated),
                None => self.conversations.push(updated.clone()),
            },
            DomainEvent::ConversationRemoved(id) => {
                self.conversations.retain(|known| known.id != *id);
            }
            DomainEvent::MessageReceived(message) => {
                let Some(conversation) = self.find_mut(&message.conversation_id) else {
                    return;
                };
                let is_latest = conversation
                    .last_message
                    .as_ref()
                    .is_none_or(|last| last.sent_at <= message.sent_at);
                if is_latest {
                    conversation.last_message = Some(message.preview());
                }
            }
            DomainEvent::ConnectionChanged(_)
            | DomainEvent::SendFailed { .. }
            | DomainEvent::EditFailed { .. }
            | DomainEvent::ForwardFailed { .. }
            | DomainEvent::ReactionFailed { .. }
            | DomainEvent::NetworksLoaded(_)
            | DomainEvent::NetworksFailed(_)
            | DomainEvent::NetworkEnabled(_)
            | DomainEvent::AccountDisconnected { .. }
            | DomainEvent::NetworkFailed { .. }
            | DomainEvent::TelegramKeysSaved
            | DomainEvent::TelegramKeysFailed(_)
            | DomainEvent::LoginStepped { .. }
            | DomainEvent::LoginInputRefused { .. }
            | DomainEvent::LoginExpired { .. }
            | DomainEvent::LoginFailed { .. }
            | DomainEvent::FileSent { .. }
            | DomainEvent::FileFailed { .. }
            | DomainEvent::MediaLoaded { .. }
            | DomainEvent::MediaFailed { .. }
            | DomainEvent::TypingChanged { .. }
            | DomainEvent::MessageChanged { .. }
            | DomainEvent::HistoryLoaded { .. }
            | DomainEvent::HistoryFailed { .. }
            | DomainEvent::MessagesMissed(_) => return,
        }
        // Stable, so conversations with equal times keep their places.
        self.conversations
            .sort_by_key(|c| Reverse(c.last_message.as_ref().map(|last| last.sent_at)));
    }

    pub fn conversations(&self) -> &[Conversation] {
        &self.conversations
    }

    /// Conversations whose name contains `query`, ignoring case and accents.
    /// A blank query matches all of them.
    pub fn search(&self, query: &str) -> Vec<&Conversation> {
        let query = fold(query.trim());
        self.conversations
            .iter()
            .filter(|conversation| fold(&conversation.name).contains(&query))
            .collect()
    }

    fn find_mut(&mut self, id: &ConversationId) -> Option<&mut Conversation> {
        self.conversations.iter_mut().find(|known| known.id == *id)
    }
}

fn fold(text: &str) -> String {
    text.nfd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .collect()
}
