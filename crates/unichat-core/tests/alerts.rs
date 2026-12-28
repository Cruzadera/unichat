use std::time::{Duration, Instant};

use unichat_core::{ConversationId, Cue, RepeatLimit, Throttle, cue};

fn chat(id: &str) -> ConversationId {
    ConversationId::new(id)
}

#[test]
fn messages_in_quick_succession_are_announced_once_per_chat() {
    let (mut throttle, start) = (Throttle::default(), Instant::now());
    let at = |seconds| start + Duration::from_secs(seconds);
    assert!(throttle.admit(&chat("1"), false, false, at(0)));
    assert!(!throttle.admit(&chat("1"), false, false, at(4)));
    assert!(throttle.admit(&chat("2"), false, false, at(4)));
    // What was held back does not extend the wait.
    assert!(throttle.admit(&chat("1"), false, false, at(5)));
}

#[test]
fn a_limited_chat_stays_quiet_for_ten_minutes_or_until_read() {
    let (mut throttle, start) = (Throttle::default(), Instant::now());
    let at = |seconds| start + Duration::from_secs(seconds);
    assert!(throttle.admit(&chat("1"), false, true, at(0)));
    assert!(!throttle.admit(&chat("1"), false, true, at(599)));
    assert!(throttle.admit(&chat("1"), false, true, at(600)));
    throttle.reset(&chat("1"));
    assert!(throttle.admit(&chat("1"), false, true, at(601)));
}

#[test]
fn what_addresses_the_owner_gets_through_and_starts_a_wait() {
    let (mut throttle, start) = (Throttle::default(), Instant::now());
    let at = |seconds| start + Duration::from_secs(seconds);
    assert!(throttle.admit(&chat("1"), false, true, at(0)));
    assert!(throttle.admit(&chat("1"), true, true, at(1)));
    // Mentions in quick succession are one too, and so is what follows.
    assert!(!throttle.admit(&chat("1"), true, true, at(2)));
    assert!(throttle.admit(&chat("1"), true, true, at(6)));
    assert!(!throttle.admit(&chat("1"), false, false, at(7)));
}

#[test]
fn the_limit_in_force_is_the_one_that_holds() {
    let (mut throttle, start) = (Throttle::default(), Instant::now());
    let at = |seconds| start + Duration::from_secs(seconds);
    assert!(throttle.admit(&chat("1"), false, true, at(0)));
    assert!(throttle.admit(&chat("1"), false, false, at(6)));
}

#[test]
fn each_limit_covers_its_kind_of_chat() {
    let covered = |limit: RepeatLimit| (limit.covers(false), limit.covers(true));
    assert_eq!(covered(RepeatLimit::Off), (false, false));
    assert_eq!(covered(RepeatLimit::Direct), (true, false));
    assert_eq!(covered(RepeatLimit::Groups), (false, true));
    assert_eq!(covered(RepeatLimit::All), (true, true));
}

#[test]
fn each_message_has_its_cue() {
    for (is_group, for_owner, group_sounds, expected) in [
        (false, false, false, Some(Cue::Message)),
        (true, false, true, Some(Cue::Message)),
        (true, false, false, None),
        (true, true, false, Some(Cue::Mention)),
        (false, true, true, Some(Cue::Mention)),
    ] {
        assert_eq!(cue(is_group, for_owner, group_sounds), expected);
    }
}
