use unichat_core::{
    ContactId, Conversation, ConversationId, ConversationList, DomainEvent, Message, MessageId,
    MessagePreview, Network, Timestamp,
};

fn conversation(id: &str, network: Network, name: &str, sent_at: i64) -> Conversation {
    Conversation {
        id: ConversationId::new(id),
        network,
        name: name.into(),
        last_message: Some(MessagePreview {
            text: "Synthetic".into(),
            sent_at: Timestamp::from_millis(sent_at),
        }),
        unread_count: 0,
        muted: false,
        is_group: false,
        marked_unread: false,
        avatar: None,
        pinned: Vec::new(),
        members: Default::default(),
    }
}

fn message(conversation: &str, body: &str, sent_at: i64) -> Message {
    Message {
        id: MessageId::new("m1"),
        conversation_id: ConversationId::new(conversation),
        sender: ContactId::new("c1"),
        sender_name: "Sam".into(),
        outgoing: false,
        for_owner: false,
        sent_at: Timestamp::from_millis(sent_at),
        body: body.into(),
        spans: vec![],
        attachments: vec![],
        reactions: vec![],
        reply: None,
        is_text: true,
        edited: false,
        link_preview: None,
        location: None,
        deleted: false,
    }
}

fn sample() -> ConversationList {
    let mut list = ConversationList::default();
    list.apply(&DomainEvent::ConversationsReplaced(vec![
        conversation("w1", Network::WhatsApp, "María Sample", 10),
        conversation("t1", Network::Telegram, "Rust Study Group", 30),
        conversation("w2", Network::WhatsApp, "Book Club", 20),
    ]));
    list
}

fn names<'a>(conversations: impl IntoIterator<Item = &'a Conversation>) -> Vec<&'a str> {
    conversations.into_iter().map(|c| c.name.as_str()).collect()
}

#[test]
fn a_snapshot_merges_networks_most_recent_first() {
    assert_eq!(
        names(sample().conversations()),
        ["Rust Study Group", "Book Club", "María Sample"]
    );
}

#[test]
fn a_snapshot_discards_earlier_conversations() {
    let mut list = sample();
    list.apply(&DomainEvent::ConversationsReplaced(vec![conversation(
        "t9",
        Network::Telegram,
        "Only One",
        1,
    )]));
    assert_eq!(names(list.conversations()), ["Only One"]);
}

#[test]
fn conversations_without_messages_go_last() {
    let mut list = sample();
    let mut empty = conversation("t2", Network::Telegram, "Empty", 0);
    empty.last_message = None;
    list.apply(&DomainEvent::ConversationUpdated(empty));
    assert_eq!(names(list.conversations()).last(), Some(&"Empty"));
}

#[test]
fn an_update_replaces_the_known_conversation_and_reorders() {
    let mut list = sample();
    let mut updated = conversation("w1", Network::WhatsApp, "Maria Renamed", 40);
    updated.unread_count = 3;
    list.apply(&DomainEvent::ConversationUpdated(updated.clone()));
    assert_eq!(list.conversations().len(), 3);
    assert_eq!(list.conversations()[0], updated);
}

#[test]
fn a_removed_conversation_disappears() {
    let mut list = sample();
    list.apply(&DomainEvent::ConversationRemoved(ConversationId::new("t1")));
    assert_eq!(names(list.conversations()), ["Book Club", "María Sample"]);
}

#[test]
fn a_new_message_updates_the_preview_and_moves_the_conversation_up() {
    let mut list = sample();
    list.apply(&DomainEvent::MessageReceived(message("w1", "Hello", 50)));
    let first = &list.conversations()[0];
    assert_eq!(first.name, "María Sample");
    assert_eq!(first.last_message.as_ref().unwrap().text, "Hello");
}

#[test]
fn an_older_message_keeps_the_latest_preview() {
    let mut list = sample();
    let before = list.conversations().to_vec();
    list.apply(&DomainEvent::MessageReceived(message("w1", "Late", 5)));
    assert_eq!(list.conversations(), before);
}

#[test]
fn a_message_for_an_unknown_conversation_is_ignored() {
    let mut list = sample();
    list.apply(&DomainEvent::MessageReceived(message("nope", "Hi", 99)));
    assert_eq!(list.conversations().len(), 3);
}

#[test]
fn search_matches_part_of_a_name_ignoring_case_and_accents() {
    let list = sample();
    assert_eq!(names(list.search("maria")), ["María Sample"]);
    assert_eq!(names(list.search("STUDY")), ["Rust Study Group"]);
    assert_eq!(names(list.search("maría")), ["María Sample"]);
}

#[test]
fn a_blank_search_returns_everything_in_order() {
    let list = sample();
    assert_eq!(names(list.search("  ")), names(list.conversations()));
}

#[test]
fn search_ignores_message_content() {
    assert!(sample().search("Synthetic").is_empty());
}

#[test]
fn history_changes_neither_the_list_nor_its_order() {
    let mut list = sample();
    let before = list.conversations().to_vec();
    let mut old = message("w1", "From history", 99);
    old.outgoing = true;
    list.apply(&DomainEvent::HistoryLoaded {
        conversation_id: ConversationId::new("w1"),
        before: None,
        messages: vec![old],
        older: None,
    });
    list.apply(&DomainEvent::MessagesMissed(ConversationId::new("w1")));
    assert_eq!(list.conversations(), before);
}
