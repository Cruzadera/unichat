use super::*;
use crate::{Change, ChangeKind, ContactId, DELETED_TEXT, LinkPreview, Reply, Timestamp};

fn room() -> ConversationId {
    ConversationId::new("room")
}

/// Message `n` was sent at time `n`.
fn message(n: i64) -> Message {
    Message {
        id: MessageId::new(n.to_string()),
        conversation_id: room(),
        sender: ContactId::new("sam"),
        sender_name: "Sam".into(),
        outgoing: false,
        for_owner: false,
        sent_at: Timestamp::from_millis(n),
        body: format!("Message {n}"),
        spans: Vec::new(),
        attachments: Vec::new(),
        reactions: Vec::new(),
        reply: None,
        is_text: true,
        edited: false,
        link_preview: None,
        location: None,
        deleted: false,
    }
}

fn token(n: i64) -> PageToken {
    PageToken::new(n.to_string())
}

/// The page of the messages in `range`, whose `older` token is its first one.
fn loaded(before: Option<i64>, range: std::ops::Range<i64>) -> DomainEvent {
    DomainEvent::HistoryLoaded {
        conversation_id: room(),
        before: before.map(token),
        older: (range.start > 0).then(|| token(range.start)),
        messages: range.map(message).collect(),
    }
}

fn failed(before: Option<i64>) -> DomainEvent {
    DomainEvent::HistoryFailed {
        conversation_id: room(),
        before: before.map(token),
        error: BackendError::Unavailable("synthetic".into()),
    }
}

fn live(n: i64) -> DomainEvent {
    DomainEvent::MessageReceived(message(n))
}

fn missed() -> DomainEvent {
    DomainEvent::MessagesMissed(room())
}

fn shown(timeline: &Timeline) -> Vec<i64> {
    timeline
        .messages()
        .map(|message| message.sent_at.as_millis())
        .collect()
}

fn range(range: std::ops::Range<i64>) -> Vec<i64> {
    range.collect()
}

/// A timeline that showed its newest page, of the messages in `range`.
fn opened(range: std::ops::Range<i64>) -> Timeline {
    let mut timeline = Timeline::new(room());
    assert_eq!(timeline.take_request(), Some(None));
    timeline.apply(&loaded(None, range));
    timeline
}

/// Loads the 50 messages before the oldest one shown.
fn load_older(timeline: &mut Timeline) {
    let first = shown(timeline)[0];
    timeline.load_older();
    assert_eq!(timeline.take_request(), Some(Some(token(first))));
    timeline.apply(&loaded(Some(first), first - 50..first));
}

#[test]
fn asks_for_the_newest_page_once_and_shows_it() {
    let mut timeline = Timeline::new(room());
    assert_eq!(timeline.load(), Load::Loading { older: false });
    assert_eq!(timeline.take_request(), Some(None));
    assert_eq!(timeline.take_request(), None);
    timeline.apply(&loaded(None, 50..100));
    assert_eq!(shown(&timeline), range(50..100));
    assert_eq!(timeline.load(), Load::Idle);
    assert!(timeline.has_older() && timeline.is_at_latest());
}

#[test]
fn older_pages_go_in_front_until_the_beginning() {
    let mut timeline = opened(50..100);
    load_older(&mut timeline);
    assert_eq!(shown(&timeline), range(0..100));
    assert!(!timeline.has_older());
    timeline.load_older();
    assert_eq!(timeline.take_request(), None);
}

#[test]
fn ignores_other_conversations_and_pages_it_did_not_ask_for() {
    let mut timeline = opened(50..100);
    timeline.apply(&loaded(Some(50), 0..50));
    timeline.apply(&loaded(None, 0..10));
    let mut other = message(200);
    other.conversation_id = ConversationId::new("other");
    timeline.apply(&DomainEvent::MessageReceived(other));
    timeline.apply(&DomainEvent::MessagesMissed(ConversationId::new("other")));
    assert_eq!(shown(&timeline), range(50..100));
    assert_eq!(timeline.take_request(), None);
}

#[test]
fn no_message_appears_twice() {
    let mut timeline = opened(50..100);
    timeline.apply(&live(99));
    timeline.load_older();
    timeline.take_request();
    timeline.apply(&loaded(Some(50), 40..60));
    assert_eq!(shown(&timeline), range(40..100));
}

#[test]
fn an_empty_page_moves_on_to_its_older_token() {
    let mut timeline = opened(50..100);
    timeline.load_older();
    timeline.take_request();
    timeline.apply(&DomainEvent::HistoryLoaded {
        conversation_id: room(),
        before: Some(token(50)),
        messages: Vec::new(),
        older: Some(token(20)),
    });
    timeline.load_older();
    assert_eq!(timeline.take_request(), Some(Some(token(20))));
}

#[test]
fn a_live_message_that_arrives_while_the_newest_page_loads_is_kept() {
    let mut timeline = Timeline::new(room());
    timeline.take_request();
    timeline.apply(&live(100));
    timeline.apply(&live(99));
    timeline.apply(&loaded(None, 50..100));
    assert_eq!(shown(&timeline), range(50..101));
}

#[test]
fn loading_older_pages_past_the_limit_evicts_the_newest() {
    let mut timeline = opened(950..1000);
    for _ in 0..7 {
        load_older(&mut timeline);
    }
    assert_eq!(shown(&timeline), range(600..1000));
    assert!(timeline.is_at_latest());
    load_older(&mut timeline);
    assert_eq!(shown(&timeline), range(550..950));
    assert!(!timeline.is_at_latest());

    timeline.apply(&live(1000));
    timeline.apply(&missed());
    assert_eq!(shown(&timeline), range(550..950));
    assert_eq!(timeline.take_request(), None);

    timeline.load_latest();
    assert_eq!(timeline.take_request(), Some(None));
    timeline.apply(&loaded(None, 951..1001));
    assert_eq!(shown(&timeline), range(951..1001));
    assert!(timeline.is_at_latest());
}

#[test]
fn live_messages_past_the_limit_evict_the_oldest_page() {
    let mut timeline = opened(950..1000);
    for _ in 0..7 {
        load_older(&mut timeline);
    }
    timeline.apply(&live(1000));
    assert_eq!(shown(&timeline), range(650..1001));
    // The evicted page is asked for again with the token that loads it.
    timeline.load_older();
    assert_eq!(timeline.take_request(), Some(Some(token(650))));
}

#[test]
fn an_older_page_asked_for_before_an_eviction_is_no_longer_wanted() {
    let mut timeline = opened(950..1000);
    for _ in 0..7 {
        load_older(&mut timeline);
    }
    timeline.load_older();
    timeline.take_request();
    timeline.apply(&live(1000));
    timeline.apply(&loaded(Some(600), 550..600));
    assert_eq!(shown(&timeline), range(650..1001));
}

#[test]
fn when_no_page_can_be_evicted_the_newest_is_asked_for_again() {
    let mut timeline = opened(0..50);
    for n in 50..=400 {
        timeline.apply(&live(n));
    }
    assert_eq!(shown(&timeline), range(1..401));
    assert_eq!(timeline.take_request(), Some(None));
    timeline.apply(&loaded(None, 351..401));
    assert_eq!(shown(&timeline), range(351..401));
}

#[test]
fn a_gap_asks_for_the_newest_page_and_replaces_the_content() {
    let mut timeline = opened(50..100);
    timeline.apply(&missed());
    assert_eq!(timeline.take_request(), Some(None));
    timeline.apply(&live(130));
    assert_eq!(shown(&timeline).len(), 51);
    timeline.apply(&loaded(None, 80..130));
    assert_eq!(shown(&timeline), range(80..131));
}

#[test]
fn a_gap_while_the_newest_page_loads_asks_for_it_once_more() {
    let mut timeline = Timeline::new(room());
    timeline.take_request();
    timeline.apply(&missed());
    assert_eq!(timeline.take_request(), None);
    timeline.apply(&live(100));
    timeline.apply(&loaded(None, 0..50));
    assert_eq!(timeline.take_request(), Some(None));
    timeline.apply(&loaded(None, 50..100));
    assert_eq!(shown(&timeline), range(50..101));
    assert_eq!(timeline.take_request(), None);
}

#[test]
fn a_failed_page_waits_to_be_retried() {
    let mut timeline = opened(50..100);
    timeline.load_older();
    timeline.take_request();
    timeline.apply(&failed(Some(50)));
    assert!(matches!(timeline.load(), Load::Failed { older: true, .. }));
    timeline.load_older();
    assert_eq!(timeline.take_request(), None);
    timeline.retry();
    assert_eq!(timeline.take_request(), Some(Some(token(50))));

    let mut timeline = Timeline::new(room());
    timeline.take_request();
    timeline.apply(&failed(None));
    assert!(matches!(timeline.load(), Load::Failed { older: false, .. }));
    assert_eq!(timeline.take_request(), None);
    timeline.retry();
    assert_eq!(timeline.take_request(), Some(None));
}

#[test]
fn a_live_message_from_before_the_newest_page_leaves_no_hidden_gap() {
    let mut timeline = Timeline::new(room());
    timeline.take_request();
    timeline.apply(&live(100));
    timeline.apply(&missed());
    timeline.apply(&loaded(None, 51..101));
    assert_eq!(timeline.take_request(), Some(None));
    timeline.apply(&loaded(None, 200..250));
    assert_eq!(shown(&timeline), range(200..250));

    timeline.load_older();
    timeline.take_request();
    timeline.apply(&loaded(Some(200), 50..200));
    assert_eq!(shown(&timeline), range(50..250));
}

#[test]
fn older_messages_never_evict_the_ones_next_to_them() {
    let mut timeline = opened(950..1000);
    for n in 1000..1350 {
        timeline.apply(&live(n));
    }
    load_older(&mut timeline);
    assert_eq!(shown(&timeline), range(900..1300));
    assert!(!timeline.is_at_latest());
}

#[test]
fn live_messages_do_not_retry_a_failed_newest_page() {
    let mut timeline = opened(0..50);
    for n in 50..=400 {
        timeline.apply(&live(n));
    }
    assert_eq!(timeline.take_request(), Some(None));
    timeline.apply(&failed(None));
    for n in 401..410 {
        timeline.apply(&live(n));
        assert_eq!(timeline.take_request(), None);
    }
    timeline.retry();
    assert_eq!(timeline.take_request(), Some(None));
}

#[test]
fn empty_pages_that_lead_in_circles_end_the_history() {
    let mut timeline = opened(100..150);
    let mut requests = 0;
    loop {
        timeline.load_older();
        let Some(before) = timeline.take_request() else {
            break;
        };
        requests += 1;
        assert!(requests < 10, "endless requests");
        let next = if before == Some(token(1)) { 2 } else { 1 };
        timeline.apply(&DomainEvent::HistoryLoaded {
            conversation_id: room(),
            before,
            messages: Vec::new(),
            older: Some(token(next)),
        });
    }
    assert!(!timeline.has_older());
    assert_eq!(shown(&timeline), range(100..150));
}

#[test]
fn a_busy_conversation_does_not_ask_for_the_newest_page_forever() {
    let mut timeline = Timeline::new(room());
    timeline.take_request();
    timeline.apply(&failed(None));
    for n in 1000..1400 {
        timeline.apply(&live(n));
    }
    timeline.retry();
    let mut newest = 1400;
    let mut requests = 0;
    while timeline.take_request().is_some() {
        requests += 1;
        assert!(requests <= 2, "endless requests");
        timeline.apply(&live(newest));
        newest += 1;
        timeline.apply(&loaded(None, newest - 50..newest));
    }
    assert_eq!(shown(&timeline), range(newest - 50..newest));
}

// Changes to messages

fn change(id: &str, target: i64, at: i64, kind: ChangeKind) -> DomainEvent {
    DomainEvent::MessageChanged {
        conversation_id: room(),
        change: Change {
            id: MessageId::new(id),
            target: MessageId::new(target.to_string()),
            sender: ContactId::new("sam"),
            sent_at: Timestamp::from_millis(at),
            kind,
        },
    }
}

fn edit(body: &str) -> ChangeKind {
    ChangeKind::Edit {
        body: body.into(),
        spans: Vec::new(),
        preview: None,
        hidden: false,
        location: None,
    }
}

fn reaction(emoji: &str) -> ChangeKind {
    ChangeKind::Reaction {
        emoji: emoji.into(),
        sender_name: "Sam".into(),
        outgoing: false,
    }
}

fn at(timeline: &Timeline, n: i64) -> Message {
    let id = MessageId::new(n.to_string());
    timeline
        .messages()
        .find(|message| message.id == id)
        .cloned()
        .expect("a kept message")
}

fn emojis(message: &Message) -> Vec<&str> {
    message.reactions.iter().map(|r| r.emoji.as_str()).collect()
}

fn open() -> Timeline {
    let mut timeline = Timeline::new(room());
    timeline.take_request();
    timeline
}

#[test]
fn the_newest_edit_by_its_sender_replaces_the_text() {
    let mut timeline = open();
    timeline.apply(&loaded(None, 1..3));
    timeline.apply(&change("e2", 1, 20, edit("Second")));
    timeline.apply(&change("e1", 1, 10, edit("First")));
    let mut forged = change("x", 1, 30, edit("Forged"));
    if let DomainEvent::MessageChanged { change, .. } = &mut forged {
        change.sender = ContactId::new("mallory");
    }
    timeline.apply(&forged);
    let message = at(&timeline, 1);
    assert_eq!((message.body.as_str(), message.edited), ("Second", true));
    assert!(!at(&timeline, 2).edited);

    timeline.apply(&change("r", 0, 40, ChangeKind::Removal));
    let mut removal = change("r2", 0, 41, ChangeKind::Removal);
    if let DomainEvent::MessageChanged { change, .. } = &mut removal {
        change.target = MessageId::new("e2");
    }
    timeline.apply(&removal);
    assert_eq!(at(&timeline, 1).body, "First");
}

#[test]
fn reactions_are_added_once_and_taken_back() {
    let mut timeline = open();
    timeline.apply(&loaded(None, 1..2));
    timeline.apply(&change("a", 1, 10, reaction("👍")));
    timeline.apply(&change("a", 1, 10, reaction("👍")));
    timeline.apply(&change("again", 1, 11, reaction("👍")));
    timeline.apply(&change("b", 1, 12, reaction("🎉")));
    assert_eq!(emojis(&at(&timeline, 1)), ["👍", "🎉"]);
    for (id, target) in [("r1", "a"), ("r2", "again")] {
        let mut removal = change(id, 1, 20, ChangeKind::Removal);
        if let DomainEvent::MessageChanged { change, .. } = &mut removal {
            change.target = MessageId::new(target);
        }
        timeline.apply(&removal);
    }
    assert_eq!(emojis(&at(&timeline, 1)), ["🎉"]);
}

#[test]
fn a_change_known_before_its_message_applies_when_it_loads() {
    let mut timeline = open();
    timeline.apply(&change("e", 1, 10, edit("Fixed")));
    timeline.apply(&loaded(None, 3..5));
    timeline.load_older();
    timeline.take_request();
    timeline.apply(&loaded(Some(3), 1..3));
    assert_eq!(at(&timeline, 1).body, "Fixed");
    // Loading the newest page again keeps it.
    timeline.apply(&missed());
    timeline.take_request();
    timeline.apply(&loaded(None, 1..5));
    assert_eq!(at(&timeline, 1).body, "Fixed");
}

#[test]
fn a_removed_message_keeps_nothing_of_its_content() {
    let mut timeline = open();
    timeline.apply(&loaded(None, 1..2));
    timeline.apply(&change("a", 1, 10, reaction("👍")));
    timeline.apply(&change("r", 1, 11, ChangeKind::Removal));
    timeline.apply(&change("e", 1, 12, edit("Too late")));
    let message = at(&timeline, 1);
    assert!(message.deleted && !message.edited);
    assert_eq!(message.body, "");
    assert!(message.reactions.is_empty());
}

#[test]
fn a_reply_quotes_the_message_it_answers_as_it_is_now() {
    let mut timeline = open();
    let mut answer = message(2);
    answer.reply = Some(Reply {
        to: MessageId::new("1"),
        quote: None,
    });
    timeline.apply(&loaded(None, 1..2));
    timeline.apply(&DomainEvent::MessageReceived(answer));
    let quoted = |timeline: &Timeline| at(timeline, 2).reply.unwrap().quote.unwrap();
    assert_eq!(quoted(&timeline).text, "Message 1");
    assert_eq!(quoted(&timeline).sender_name, "Sam");
    timeline.apply(&change("e", 1, 10, edit("Edited")));
    assert_eq!(quoted(&timeline).text, "Edited");
    timeline.apply(&change("r", 1, 11, ChangeKind::Removal));
    assert_eq!(quoted(&timeline).text, DELETED_TEXT);
}

#[test]
fn a_removal_is_not_forgotten_however_much_happens_after() {
    let mut timeline = open();
    timeline.apply(&loaded(None, 1..3));
    timeline.apply(&change("gone", 1, 10, ChangeKind::Removal));
    for n in 0..3000 {
        timeline.apply(&change(&format!("n{n}"), 2, 20 + n, reaction("👍")));
    }
    assert!(at(&timeline, 1).deleted);
}

#[test]
fn a_quote_outlives_its_original_and_still_follows_it() {
    let mut timeline = open();
    let mut answer = message(300);
    answer.reply = Some(Reply {
        to: MessageId::new("1"),
        quote: None,
    });
    timeline.apply(&loaded(None, 1..2));
    for n in 2..300 {
        timeline.apply(&live(n));
    }
    timeline.apply(&DomainEvent::MessageReceived(answer));
    for n in 301..450 {
        timeline.apply(&live(n));
    }
    assert!(!shown(&timeline).contains(&1), "evicted");
    let quoted = |timeline: &Timeline| at(timeline, 300).reply.unwrap().quote.unwrap().text;
    if shown(&timeline).contains(&300) {
        assert_eq!(quoted(&timeline), "Message 1");
        timeline.apply(&change("r", 1, 5000, ChangeKind::Removal));
        assert_eq!(quoted(&timeline), DELETED_TEXT);
    } else {
        panic!("the answer is gone too");
    }
}

#[test]
fn reactions_never_push_the_edit_of_a_message_out() {
    let mut timeline = open();
    timeline.apply(&loaded(None, 1..2));
    timeline.apply(&change("e", 1, 5, edit("Redacted by its sender")));
    for n in 0..500 {
        timeline.apply(&change(&format!("n{n}"), 1, 20 + n, reaction("👍")));
    }
    assert_eq!(at(&timeline, 1).body, "Redacted by its sender");
}

#[test]
fn a_refused_edit_gives_back_the_text_it_had_replaced() {
    let mut timeline = open();
    timeline.apply(&loaded(None, 1..2));
    timeline.apply(&change("e1", 1, 5, edit("First correction")));
    timeline.apply(&change("e2", 1, 6, edit("Second correction")));
    timeline.apply(&change("f2", 0, 7, ChangeKind::Refusal));
    // Its target is not an edit: nothing happens.
    assert_eq!(at(&timeline, 1).body, "Second correction");
    let refusal = |id: &str, of: &str| DomainEvent::MessageChanged {
        conversation_id: room(),
        change: Change {
            id: MessageId::new(id),
            target: MessageId::new(of),
            sender: ContactId::new("bot"),
            sent_at: Timestamp::from_millis(8),
            kind: ChangeKind::Refusal,
        },
    };
    timeline.apply(&refusal("f3", "e2"));
    assert_eq!(at(&timeline, 1).body, "First correction");
    timeline.apply(&refusal("f4", "e1"));
    let message = at(&timeline, 1);
    assert_eq!(
        (message.body.as_str(), message.edited),
        ("Message 1", false)
    );
}

#[test]
fn a_refusal_known_before_its_edit_still_counts_and_never_removes_a_message() {
    let mut timeline = open();
    timeline.apply(&change("f1", 2, 5, ChangeKind::Refusal));
    timeline.apply(&loaded(None, 1..3));
    assert!(!at(&timeline, 2).deleted, "a refusal is no removal");
    assert_eq!(at(&timeline, 2).body, "Message 2");

    let refusal = DomainEvent::MessageChanged {
        conversation_id: room(),
        change: Change {
            id: MessageId::new("f"),
            target: MessageId::new("e"),
            sender: ContactId::new("bot"),
            sent_at: Timestamp::from_millis(9),
            kind: ChangeKind::Refusal,
        },
    };
    timeline.apply(&refusal);
    timeline.apply(&change("e", 1, 5, edit("Too late")));
    assert_eq!(at(&timeline, 1).body, "Message 1");
}

fn preview(title: &str) -> LinkPreview {
    LinkPreview {
        address: "https://example.test".into(),
        title: title.into(),
        description: String::new(),
        image: None,
    }
}

fn edit_with(body: &str, title: &str, hidden: bool) -> ChangeKind {
    ChangeKind::Edit {
        body: body.into(),
        spans: Vec::new(),
        preview: Some(preview(title)),
        hidden,
        location: None,
    }
}

#[test]
fn a_hidden_edit_brings_the_preview_without_marking_the_message_edited() {
    let mut timeline = open();
    timeline.apply(&loaded(None, 1..3));
    timeline.apply(&change("late", 1, 10, edit_with("Message 1", "Late", true)));
    let message = at(&timeline, 1);
    assert_eq!(message.link_preview, Some(preview("Late")));
    assert!(!message.edited);

    // A later hidden one does not undo that somebody rewrote it.
    timeline.apply(&change("e", 1, 20, edit("Rewritten")));
    timeline.apply(&change(
        "later",
        1,
        30,
        edit_with("Rewritten", "Later", true),
    ));
    assert!(at(&timeline, 1).edited);
}

#[test]
fn an_edit_replaces_the_preview_and_a_deletion_drops_it() {
    let mut timeline = open();
    let mut first = message(1);
    first.link_preview = Some(preview("First"));
    timeline.apply(&DomainEvent::HistoryLoaded {
        conversation_id: room(),
        before: None,
        older: None,
        messages: vec![first],
    });
    timeline.apply(&change("e", 1, 10, edit("No link now")));
    assert_eq!(at(&timeline, 1).link_preview, None);

    timeline.apply(&change(
        "e2",
        1,
        20,
        edit_with("A link again", "Again", false),
    ));
    assert_eq!(at(&timeline, 1).link_preview, Some(preview("Again")));

    timeline.apply(&change("x", 1, 30, ChangeKind::Removal));
    assert_eq!(at(&timeline, 1).link_preview, None);
}

fn place(latitude: f64) -> crate::Location {
    crate::Location {
        position: crate::Position::new(latitude, 2.0),
        live: true,
        ..Default::default()
    }
}

#[test]
fn a_location_moves_with_its_edits_and_leaves_nothing_when_deleted() {
    let mut timeline = open();
    timeline.apply(&loaded(None, 0..0));
    let mut shared = message(1);
    shared.body = String::new();
    shared.is_text = false;
    shared.location = Some(place(40.0));
    timeline.apply(&DomainEvent::MessageReceived(shared));
    let mut answer = message(2);
    answer.reply = Some(Reply {
        to: MessageId::new("1"),
        quote: None,
    });
    timeline.apply(&DomainEvent::MessageReceived(answer));
    let quoted = |timeline: &Timeline| at(timeline, 2).reply.unwrap().quote.unwrap().text;
    assert_eq!(quoted(&timeline), "Live location");

    let moved = ChangeKind::Edit {
        body: String::new(),
        spans: Vec::new(),
        preview: None,
        hidden: false,
        location: Some(place(41.0)),
    };
    timeline.apply(&change("e", 1, 10, moved));
    let shown = at(&timeline, 1);
    assert_eq!(shown.location, Some(place(41.0)));
    // It is elsewhere; nobody rewrote a text.
    assert!(!shown.edited);

    timeline.apply(&change("r", 1, 20, ChangeKind::Removal));
    assert_eq!(at(&timeline, 1).location, None);
    assert_eq!(quoted(&timeline), DELETED_TEXT);
}
