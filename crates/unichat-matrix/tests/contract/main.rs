//! The adapter against a fake homeserver: no real account, bridge, or backend.

mod homeserver;

use std::{
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

use homeserver::{Homeserver, PASSWORD, TOKEN, USER};
use serde_json::{Value, json};
use unichat_core::{
    AttachmentKind, BackendError,
    ConnectionState::{Connected, Connecting, Disconnected, SignedOut},
    Conversation, ConversationId, DomainEvent, Message, MessagingBackend, Network, Secret,
};
use unichat_matrix::{LoginError, MatrixBackend, RetryDelay, Session, login, logout};

const PATIENCE: Duration = Duration::from_secs(5);

fn session(server: &Homeserver) -> Session {
    login(&server.url, "owner", &Secret::new(PASSWORD)).unwrap()
}

struct Client {
    backend: MatrixBackend,
    events: mpsc::Receiver<DomainEvent>,
}

impl Client {
    fn start(server: &Homeserver) -> Self {
        let retry = RetryDelay {
            first: Duration::from_millis(20),
            max: Duration::from_millis(80),
        };
        let backend = MatrixBackend::new(session(server)).with_retry_delay(retry);
        let (sender, events) = mpsc::channel();
        backend
            .start(Arc::new(move |event: DomainEvent| {
                let _ = sender.send(event);
            }))
            .unwrap();
        Self { backend, events }
    }

    fn next(&self) -> DomainEvent {
        self.events.recv_timeout(PATIENCE).expect("no event came")
    }

    /// Skips the events of a first sync with [`first_sync`].
    fn connected(server: &Homeserver) -> Self {
        server.queue_sync(first_sync());
        let client = Self::start(server);
        assert_eq!(client.next(), DomainEvent::ConnectionChanged(Connecting));
        assert_eq!(client.next(), DomainEvent::ConnectionChanged(Connected));
        assert!(matches!(
            client.next(),
            DomainEvent::ConversationsReplaced(_)
        ));
        client
    }

    fn next_updated(&self) -> Conversation {
        match self.next() {
            DomainEvent::ConversationUpdated(conversation) => conversation,
            other => panic!("expected an updated conversation, got {other:?}"),
        }
    }

    fn next_message(&self) -> Message {
        match self.next() {
            DomainEvent::MessageReceived(message) => message,
            other => panic!("expected a message, got {other:?}"),
        }
    }
}

fn state(kind: &str, key: &str, content: Value) -> Value {
    json!({"type": kind, "state_key": key, "event_id": format!("${kind}{key}"),
           "sender": "@bot:synthetic.test", "origin_server_ts": 1, "content": content})
}

fn text(id: &str, sender: &str, at: i64, body: &str) -> Value {
    json!({"type": "m.room.message", "event_id": id, "sender": sender, "origin_server_ts": at,
           "content": {"msgtype": "m.text", "body": body}})
}

fn whole_room(name: &str, protocol: &str, timeline: Vec<Value>) -> Value {
    json!({
        "state": {"events": [
            state("m.room.create", "", json!({})),
            state("m.room.name", "", json!({"name": name})),
            state("m.bridge", "synthetic://portal", json!({"protocol": {"id": protocol}})),
        ]},
        "timeline": {"events": timeline},
    })
}

fn joined(next: &str, room: &str, content: Value) -> Value {
    json!({"next_batch": next, "rooms": {"join": {room: content}}})
}

fn first_sync() -> Value {
    json!({"next_batch": "s1", "rooms": {"join": {
        "!wa:synthetic.test": whole_room("María Sample", "whatsapp", vec![text("$1", "@maria:synthetic.test", 100, "Hi")]),
        "!tg:synthetic.test": whole_room("Rust Study Group", "telegram", vec![text("$2", "@sam:synthetic.test", 200, "Hello")]),
    }}})
}

// Login and session

#[test]
fn login_creates_a_device_of_its_own() {
    let server = Homeserver::start();
    let session = session(&server);
    assert_eq!(session.user_id(), USER);
    let request = &server.logins()[0];
    assert_eq!(request["initial_device_display_name"], "UniChat");
    assert_eq!(request.get("device_id"), None);
}

#[test]
fn a_wrong_password_is_told_apart_from_an_unreachable_server() {
    let server = Homeserver::start();
    let wrong = login(&server.url, "owner", &Secret::new("nope"));
    assert_eq!(wrong.unwrap_err(), LoginError::WrongCredentials);

    let unused = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", unused.local_addr().unwrap());
    drop(unused);
    let unreachable = login(&url, "owner", &Secret::new(PASSWORD));
    assert!(matches!(unreachable, Err(LoginError::Unavailable(_))));
}

#[test]
fn only_loopback_addresses_are_accepted() {
    for address in [
        "http://192.0.2.1:8008",
        "http://matrix.example",
        "http://localhost.example",
        "https://127.0.0.1:8008",
        "http://user:pass@127.0.0.1:8008",
        "nonsense",
    ] {
        let result = login(address, "owner", &Secret::new(PASSWORD));
        let error = result.expect_err(address);
        assert!(
            matches!(error, LoginError::UnsupportedAddress),
            "{address} gave {error:?}"
        );
        // The address may hold a password.
        assert!(!format!("{error:?} {error}").contains("pass@"), "{error:?}");
    }
}

#[test]
fn a_session_survives_the_secret_store_and_never_prints_its_token() {
    let server = Homeserver::start();
    let session = session(&server);
    let stored = session.to_secret();
    assert!(stored.expose().contains(TOKEN));
    let restored = Session::from_secret(&stored).unwrap();
    assert_eq!(restored, session);

    let backend = MatrixBackend::new(restored);
    for printed in [
        format!("{session:?}"),
        format!("{stored:?}"),
        format!("{backend:?}"),
    ] {
        assert!(!printed.contains(TOKEN), "{printed}");
    }
    assert_eq!(Session::from_secret(&Secret::new("{}")), None);
}

#[test]
fn a_stored_session_cannot_point_outside_loopback() {
    let server = Homeserver::start();
    let stored = session(&server).to_secret();
    let tampered = stored.expose().replace(&server.url, "http://192.0.2.1");
    assert_eq!(Session::from_secret(&Secret::new(tampered)), None);
}

#[test]
fn logout_ends_the_session_on_the_server() {
    let server = Homeserver::start();
    logout(&session(&server)).unwrap();
    assert_eq!(server.logouts(), 1);
}

// Sync

#[test]
fn the_first_sync_lists_both_networks_without_announcing_old_messages() {
    let server = Homeserver::start();
    server.queue_sync(first_sync());
    server.queue_sync(joined(
        "s2",
        "!wa:synthetic.test",
        json!({"timeline": {"events": [text("$3", USER, 300, "On my way")]}}),
    ));
    let client = Client::start(&server);
    assert_eq!(client.next(), DomainEvent::ConnectionChanged(Connecting));
    assert_eq!(client.next(), DomainEvent::ConnectionChanged(Connected));
    let DomainEvent::ConversationsReplaced(mut conversations) = client.next() else {
        panic!("expected the first snapshot");
    };
    conversations.sort_by(|a, b| a.name.cmp(&b.name));
    let seen: Vec<_> = conversations
        .iter()
        .map(|c| {
            let last = c.last_message.as_ref().unwrap();
            (c.name.as_str(), c.network, last.text.as_str())
        })
        .collect();
    assert_eq!(
        seen,
        [
            ("María Sample", Network::WhatsApp, "Hi"),
            ("Rust Study Group", Network::Telegram, "Hello"),
        ]
    );

    let updated = client.next_updated();
    assert_eq!(updated.last_message.unwrap().text, "On my way");
    let message = client.next_message();
    assert_eq!(message.body, "On my way");
    assert_eq!(message.sent_at.as_millis(), 300);
    assert!(message.outgoing);
}

#[test]
fn each_sync_continues_from_the_previous_one() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    server.queue_sync(json!({"next_batch": "s2"}));
    server.queue_sync(joined(
        "s3",
        "!tg:synthetic.test",
        json!({"timeline": {"events": [text("$3", "@sam:synthetic.test", 300, "New")]}}),
    ));
    client.next_updated();
    client.next_message();
    let since: Vec<_> = server
        .sync_queries()
        .iter()
        .take(3)
        .map(|query| query.get("since").cloned())
        .collect();
    assert_eq!(since, [None, Some("s1".into()), Some("s2".into())]);
    assert_eq!(server.sync_queries()[1]["timeout"], "30000");
}

#[test]
fn a_photo_arrives_as_an_attachment_with_its_caption() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    let photo = json!({"type": "m.room.message", "event_id": "$p", "sender": "@sam:synthetic.test",
        "origin_server_ts": 300, "content": {"msgtype": "m.image", "body": "Look!",
        "filename": "photo.jpg", "url": "mxc://synthetic.test/abc", "info": {"size": 1234}}});
    server.queue_sync(joined(
        "s2",
        "!tg:synthetic.test",
        json!({"timeline": {"events": [photo]}}),
    ));
    client.next_updated();
    let message = client.next_message();
    assert_eq!(message.body, "Look!");
    let attachment = &message.attachments[0];
    assert_eq!(attachment.id.as_str(), "mxc://synthetic.test/abc");
    assert_eq!(attachment.kind, AttachmentKind::Image);
    assert_eq!(attachment.file_name, "photo.jpg");
    assert_eq!(attachment.size_bytes, Some(1234));
}

#[test]
fn leaving_a_room_removes_its_conversation() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    server.queue_sync(json!({"next_batch": "s2",
        "rooms": {"leave": {"!wa:synthetic.test": {}, "!never-seen:synthetic.test": {}}}}));
    assert_eq!(
        client.next(),
        DomainEvent::ConversationRemoved(ConversationId::new("!wa:synthetic.test"))
    );
}

#[test]
fn a_new_conversation_announces_only_messages_newer_than_the_rest() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    let history = vec![
        text("$old", "@noor:synthetic.test", 50, "Imported"),
        text("$new", "@noor:synthetic.test", 400, "First contact"),
    ];
    server.queue_sync(joined(
        "s2",
        "!new:synthetic.test",
        whole_room("Noor Example", "whatsapp", history),
    ));
    server.queue_sync(json!({"next_batch": "s3", "rooms": {"leave": {"!new:synthetic.test": {}}}}));
    assert_eq!(client.next_updated().name, "Noor Example");
    assert_eq!(client.next_message().body, "First contact");
    assert!(matches!(client.next(), DomainEvent::ConversationRemoved(_)));
}

#[test]
fn receiving_everything_again_announces_nothing() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    server.queue_sync(first_sync());
    server.queue_sync(json!({"next_batch": "s3", "rooms": {"leave": {"!wa:synthetic.test": {}}}}));
    assert!(matches!(client.next(), DomainEvent::ConversationRemoved(_)));
}

#[test]
fn a_malformed_event_does_not_hide_the_others() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    server.queue_sync(joined(
        "s2",
        "!tg:synthetic.test",
        json!({"timeline": {"events": [
            {"type": 7},
            {"type": "m.room.message", "event_id": "$x", "sender": "@sam:synthetic.test", "origin_server_ts": 1, "content": "?"},
            text("$ok", "@sam:synthetic.test", 300, "Still here"),
        ]}}),
    ));
    client.next_updated();
    assert_eq!(client.next_message().body, "Still here");
}

#[test]
fn null_collections_count_as_empty() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    server.queue_sync(json!({"next_batch": "s2", "rooms": null}));
    server.queue_sync(json!({"next_batch": "s3", "rooms": {"join": null, "leave": null}}));
    server.queue_sync(joined(
        "s4",
        "!tg:synthetic.test",
        json!({"state": {"events": null}, "timeline": null, "summary": null}),
    ));
    server.queue_sync(json!({"next_batch": "s5", "rooms": {"leave": {"!wa:synthetic.test": {}}}}));
    assert!(matches!(client.next(), DomainEvent::ConversationRemoved(_)));
}

// Reconnection and cancellation

#[test]
fn stopping_from_the_event_sink_ends_the_events_there() {
    let server = Homeserver::start();
    server.queue_sync(first_sync());
    let backend = Arc::new(MatrixBackend::new(session(&server)));
    let (sender, events) = mpsc::channel();
    let stopper = Arc::downgrade(&backend);
    backend
        .start(Arc::new(move |event: DomainEvent| {
            let is_update = matches!(event, DomainEvent::ConversationUpdated(_));
            let _ = sender.send(event);
            if is_update && let Some(backend) = stopper.upgrade() {
                backend.stop();
            }
        }))
        .unwrap();
    server.queue_sync(joined(
        "s2",
        "!tg:synthetic.test",
        json!({"timeline": {"events": [text("$3", "@sam:synthetic.test", 300, "New")]}}),
    ));
    // Ends when the worker does.
    let seen: Vec<_> = events.iter().collect();
    assert!(
        matches!(seen.last(), Some(DomainEvent::ConversationUpdated(_))),
        "{seen:?}"
    );
}

#[test]
fn a_failing_server_is_retried_with_growing_delays() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    let started = Instant::now();
    for _ in 0..3 {
        server.queue_sync_status(502, json!("bad gateway"));
    }
    server.queue_sync(json!({"next_batch": "s2"}));
    assert_eq!(client.next(), DomainEvent::ConnectionChanged(Disconnected));
    assert_eq!(client.next(), DomainEvent::ConnectionChanged(Connected));
    // 20 + 40 + 80 ms.
    assert!(started.elapsed() >= Duration::from_millis(140));
    let queries = server.sync_queries();
    assert!(queries[1..5].iter().all(|query| query["since"] == "s1"));
}

#[test]
fn a_revoked_session_signs_out_and_stops_retrying() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    server.queue_sync_status(401, json!({"errcode": "M_UNKNOWN_TOKEN", "error": "Gone"}));
    assert_eq!(client.next(), DomainEvent::ConnectionChanged(SignedOut));
    // The channel closes once the worker has ended and let go of the sink.
    assert_eq!(
        client.events.recv_timeout(PATIENCE),
        Err(mpsc::RecvTimeoutError::Disconnected)
    );
    assert_eq!(server.sync_queries().len(), 2);
}

#[test]
fn stopping_abandons_the_open_long_poll_at_once() {
    let server = Homeserver::start();
    let abandoned = server.abandoned_polls();
    let client = Client::connected(&server);
    while server.sync_queries().len() < 2 {
        std::thread::sleep(Duration::from_millis(5));
    }
    let started = Instant::now();
    client.backend.stop();
    client.backend.stop();
    assert!(started.elapsed() < Duration::from_secs(1));
    abandoned.recv_timeout(PATIENCE).unwrap();
    assert!(client.events.try_recv().is_err());
}

#[test]
fn stopping_interrupts_a_long_retry_delay() {
    let server = Homeserver::start();
    server.queue_sync_status(500, json!({}));
    let backend = MatrixBackend::new(session(&server)).with_retry_delay(RetryDelay {
        first: Duration::from_secs(60),
        max: Duration::from_secs(60),
    });
    let (sender, events) = mpsc::channel();
    backend
        .start(Arc::new(move |event: DomainEvent| {
            let _ = sender.send(event);
        }))
        .unwrap();
    while events.recv_timeout(PATIENCE).unwrap() != DomainEvent::ConnectionChanged(Disconnected) {}
    let started = Instant::now();
    backend.stop();
    assert!(started.elapsed() < Duration::from_secs(1));
}

#[test]
fn a_stopped_backend_can_start_again() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    let sink = Arc::new(|_: DomainEvent| {});
    assert!(client.backend.start(sink.clone()).is_err());
    client.backend.stop();
    client.backend.start(sink).unwrap();
}

// Sending

#[test]
fn texts_are_sent_in_order_with_distinct_transactions() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    let room = ConversationId::new("!tg:synthetic.test");
    client.backend.send_text(&room, "One").unwrap();
    client.backend.send_text(&room, "Two").unwrap();
    let started = Instant::now();
    while server.sent().len() < 2 && started.elapsed() < PATIENCE {
        std::thread::sleep(Duration::from_millis(5));
    }
    let sent = server.sent();
    assert_eq!(sent[0].0, "!tg:synthetic.test");
    assert_eq!(sent[0].2, json!({"msgtype": "m.text", "body": "One"}));
    assert_eq!(sent[1].2["body"], "Two");
    assert_ne!(sent[0].1, sent[1].1);
}

#[test]
fn a_refused_text_is_reported_with_its_body() {
    let server = Homeserver::start();
    server.refuse_sends();
    let client = Client::connected(&server);
    let room = ConversationId::new("!tg:synthetic.test");
    client.backend.send_text(&room, "Lost?").unwrap();
    match client.next() {
        DomainEvent::SendFailed {
            conversation_id,
            body,
            error,
        } => {
            assert_eq!(conversation_id, room);
            assert_eq!(body, "Lost?");
            assert!(!error.to_string().contains(TOKEN));
        }
        other => panic!("expected a failed send, got {other:?}"),
    }
}

#[test]
fn texts_pending_when_the_session_is_revoked_are_reported() {
    let server = Homeserver::start();
    server.hold_sends();
    let client = Client::connected(&server);
    let room = ConversationId::new("!tg:synthetic.test");
    client.backend.send_text(&room, "In flight").unwrap();
    client.backend.send_text(&room, "Queued").unwrap();
    while server.sent().is_empty() {
        std::thread::sleep(Duration::from_millis(5));
    }
    server.queue_sync_status(401, json!({"errcode": "M_UNKNOWN_TOKEN", "error": "Gone"}));
    let failed: Vec<_> = client
        .events
        .iter()
        .filter_map(|event| match event {
            DomainEvent::SendFailed { body, .. } => Some(body),
            _ => None,
        })
        .collect();
    assert_eq!(failed, ["In flight", "Queued"]);
}

#[test]
fn sending_needs_a_running_backend_and_a_known_conversation() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    let unknown = ConversationId::new("!unknown:synthetic.test");
    assert_eq!(
        client.backend.send_text(&unknown, "Hi"),
        Err(BackendError::UnknownConversation(unknown.clone()))
    );
    client.backend.stop();
    let known = ConversationId::new("!tg:synthetic.test");
    assert!(matches!(
        client.backend.send_text(&known, "Hi"),
        Err(BackendError::Unavailable(_))
    ));
}
