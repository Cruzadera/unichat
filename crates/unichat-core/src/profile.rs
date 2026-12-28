//! Profiles: named views of the unified conversation list. Conversations
//! outside the active profile are hidden; with none active, all are shown.

use crate::{Conversation, ConversationId, Network};

/// Which conversations a view shows: every one of its networks, and the ones
/// listed, whatever their network. With neither, every conversation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Profile {
    pub name: String,
    pub networks: Vec<Network>,
    pub conversations: Vec<ConversationId>,
}

impl Profile {
    pub fn shows(&self, conversation: &Conversation) -> bool {
        (self.networks.is_empty() && self.conversations.is_empty())
            || self.networks.contains(&conversation.network)
            || self.conversations.contains(&conversation.id)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Profiles {
    pub list: Vec<Profile>,
    /// The name of the profile in use. `None` shows every conversation.
    pub active: Option<String>,
}

impl Profiles {
    pub fn active_profile(&self) -> Option<&Profile> {
        let active = self.active.as_deref()?;
        self.list.iter().find(|profile| profile.name == active)
    }

    pub fn shows(&self, conversation: &Conversation) -> bool {
        self.active_profile()
            .is_none_or(|profile| profile.shows(conversation))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conversation(id: &str, network: Network) -> Conversation {
        Conversation {
            id: ConversationId::new(id),
            network,
            name: format!("Synthetic {id}"),
            last_message: None,
            unread_count: 1,
            muted: false,
            is_group: false,
            marked_unread: false,
            avatar: None,
            pinned: Vec::new(),
            members: Default::default(),
        }
    }

    fn shown(profiles: &Profiles) -> Vec<String> {
        [
            conversation("!wa", Network::WhatsApp),
            conversation("!tg", Network::Telegram),
            conversation("!work", Network::Telegram),
            conversation("!other", Network::Unknown),
        ]
        .iter()
        .filter(|conversation| profiles.shows(conversation))
        .map(|conversation| conversation.id.to_string())
        .collect()
    }

    fn only(networks: &[Network], rooms: &[&str]) -> Profiles {
        Profiles {
            list: vec![Profile {
                name: "Work".into(),
                networks: networks.to_vec(),
                conversations: rooms.iter().map(|id| ConversationId::new(*id)).collect(),
            }],
            active: Some("Work".into()),
        }
    }

    #[test]
    fn a_profile_hides_what_is_outside_its_networks() {
        assert_eq!(shown(&only(&[Network::Telegram], &[])), ["!tg", "!work"]);
    }

    #[test]
    fn a_profile_hides_what_is_not_on_its_list() {
        assert_eq!(shown(&only(&[], &["!wa", "!work"])), ["!wa", "!work"]);
    }

    #[test]
    fn listed_chats_are_added_to_the_networks() {
        let profiles = only(&[Network::Telegram], &["!wa"]);
        assert_eq!(shown(&profiles), ["!wa", "!tg", "!work"]);
    }

    #[test]
    fn an_empty_profile_hides_nothing() {
        assert_eq!(shown(&only(&[], &[])).len(), 4);
    }

    #[test]
    fn without_an_active_profile_everything_is_shown() {
        let mut profiles = only(&[Network::Telegram], &[]);
        profiles.active = None;
        assert_eq!(shown(&profiles).len(), 4);
        profiles.active = Some("Removed".into());
        assert_eq!(shown(&profiles).len(), 4);
    }
}
