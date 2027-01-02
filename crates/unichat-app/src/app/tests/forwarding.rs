//! Forwarding a message to other conversations.

use eframe::egui::Key;
use unichat_core::DELETED_TEXT;

use super::*;

const PICKER: &str = "Forward to…";
const MARIA_CHAT: &str = "María Sample";
const RUST_CHAT: &str = "Rust Study Group";
const ROOM_CHAT: &str = "Unlabelled Room";

fn forwards(backend: &Scripted) -> Vec<String> {
    let mut requests = backend.requests();
    requests.retain(|request| request.contains(": forward "));
    requests
}

/// The chats the picker lists.
fn offered(window: &Window) -> Vec<String> {
    let rows = window.query_all_by_role(Role::CheckBox);
    rows.filter_map(|row| row.accesskit_node().label())
        .collect()
}

fn choose(window: &mut Window, chat: &str) {
    window.get_by_role_and_label(Role::CheckBox, chat).click();
    window.run();
}

/// The conversation with two messages, and the picker open for the first.
fn picking() -> (Window, Scripted) {
    let (mut window, backend) = talking();
    on_message(&mut window, "Message 1.", "Forward");
    window.get_by_label(PICKER);
    (window, backend)
}

#[test]
fn a_message_is_forwarded_to_each_chat_chosen() {
    let (mut window, backend) = picking();
    assert_eq!(offered(&window), [MARIA_CHAT, RUST_CHAT, ROOM_CHAT]);

    choose(&mut window, ROOM_CHAT);
    choose(&mut window, RUST_CHAT);
    click(&mut window, "Forward");

    assert_eq!(
        forwards(&backend),
        [
            "3: forward 1-1 \"Message 1.\"",
            "2: forward 1-1 \"Message 1.\""
        ]
    );
    assert!(window.query_by_label(PICKER).is_none());
    assert!(window.query_by_label_contains("Not forwarded").is_none());
}

#[test]
fn the_picker_searches_by_name_and_keeps_what_was_chosen() {
    let (mut window, backend) = picking();
    choose(&mut window, RUST_CHAT);
    window.get_by_label("Search chats").focus();
    window.run();
    window.get_by_label("Search chats").type_text("mari");
    window.run();
    assert_eq!(offered(&window), [MARIA_CHAT]);

    choose(&mut window, MARIA_CHAT);
    click(&mut window, "Forward");

    assert_eq!(forwards(&backend).len(), 2);
    assert!(forwards(&backend)[0].starts_with("2: "));
    assert!(forwards(&backend)[1].starts_with("1: "));
}

#[test]
fn cancelling_sends_nothing() {
    let (mut window, backend) = picking();
    choose(&mut window, RUST_CHAT);
    click(&mut window, "Cancel");
    assert!(window.query_by_label(PICKER).is_none());

    on_message(&mut window, "Message 1.", "Forward");
    // Nothing is left chosen, so nothing can be sent yet.
    assert!(
        window
            .get_by_label("Forward")
            .accesskit_node()
            .is_disabled()
    );
    choose(&mut window, RUST_CHAT);
    window.key_press(Key::Escape);
    window.run();

    assert!(window.query_by_label(PICKER).is_none());
    assert_eq!(forwards(&backend), Vec::<String>::new());
}

#[test]
fn each_chat_that_did_not_get_the_message_is_named() {
    let (mut window, backend) = picking();
    *backend.refuses.lock().unwrap() = true;
    choose(&mut window, RUST_CHAT);
    choose(&mut window, ROOM_CHAT);
    click(&mut window, "Forward");

    window.get_by_label("Not forwarded to Rust Study Group on Telegram: refused");
    window.get_by_label("Not forwarded to Unlabelled Room: refused");

    // One the network refuses later.
    backend.emit(
        &mut window,
        DomainEvent::ForwardFailed {
            conversation_id: ConversationId::new("1"),
            error: BackendError::Rejected("you cannot write here".into()),
        },
    );
    window.get_by_label("Not forwarded to María Sample on WhatsApp: you cannot write here");

    click(&mut window, "Dismiss");
    assert!(window.query_by_label_contains("Not forwarded").is_none());
}

#[test]
fn a_file_is_forwarded_without_asking_where_to_save_it() {
    let (mut window, backend) = talking();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let names = asked.clone();
    window.state_mut().saves.saver = Arc::new(move |name, _| {
        names.lock().unwrap().push(name.to_owned());
        None
    });
    let mut report = message("1", 3);
    report.body = String::new();
    report.attachments = vec![file("report", AttachmentKind::File, "report.pdf", None)];
    backend.emit(&mut window, DomainEvent::MessageReceived(report));

    let mut named = window.query_all_by_label_contains("report.pdf");
    named.next().unwrap().hover();
    drop(named);
    window.run();
    click(&mut window, "Forward this message");
    choose(&mut window, RUST_CHAT);
    click(&mut window, "Forward");

    assert_eq!(forwards(&backend), ["2: forward 1-3 \"\""]);
    assert!(asked.lock().unwrap().is_empty());
    let fetched = backend.requests();
    assert!(!fetched.iter().any(|request| request.contains("report")));
}

#[test]
fn a_message_edited_while_choosing_goes_with_its_new_text() {
    let (mut window, backend) = picking();
    let edit = ChangeKind::Edit {
        body: "Corrected.".into(),
        spans: Vec::new(),
        preview: None,
        hidden: false,
        location: None,
    };
    backend.emit(&mut window, changed(1, edit));
    choose(&mut window, RUST_CHAT);
    click(&mut window, "Forward");

    assert_eq!(forwards(&backend), ["2: forward 1-1 \"Corrected.\""]);
}

#[test]
fn a_message_deleted_while_choosing_is_not_forwarded() {
    let (mut window, backend) = picking();
    backend.emit(&mut window, changed(1, ChangeKind::Removal));

    assert!(window.query_by_label(PICKER).is_none());
    window.get_by_label_contains(DELETED_TEXT).click_secondary();
    window.run();
    assert!(window.query_by_label("Forward").is_none());
    assert_eq!(forwards(&backend), Vec::<String>::new());
}

#[test]
fn a_forwarded_message_shows_in_the_chat_it_went_to() {
    let (mut window, calls) = window(both_networks());
    open(&mut window, RUST);
    on_message(&mut window, "Synthetic message", "Forward");
    choose(&mut window, RUST_CHAT);
    click(&mut window, "Forward");

    assert!(calls.lock().unwrap().contains(&"forward"));
    window.get_by_label_contains("You: Synthetic message");
}

/// A change to message `n` of the first conversation, by its sender.
fn changed(n: i64, kind: ChangeKind) -> DomainEvent {
    DomainEvent::MessageChanged {
        conversation_id: ConversationId::new("1"),
        change: Change {
            id: MessageId::new(format!("change-{n}")),
            target: MessageId::new(format!("1-{n}")),
            sender: ContactId::new("sam"),
            sent_at: Timestamp::from_millis(10 * 60_000),
            kind,
        },
    }
}
