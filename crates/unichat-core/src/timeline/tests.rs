use super::*;
use crate::{ContactId, Timestamp};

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
        sent_at: Timestamp::from_millis(n),
        body: format!("Message {n}"),
        spans: Vec::new(),
        attachments: Vec::new(),
        reactions: Vec::new(),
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
