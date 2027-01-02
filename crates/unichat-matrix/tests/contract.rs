//! The adapter against a fake homeserver: no real account, bridge, or backend.

use std::{
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

use fake_homeserver::{Homeserver, PASSWORD, TOKEN, USER};
use serde_json::{Value, json};
use unichat_core::{
    AttachmentId, AttachmentKind, BackendError, Change, ChangeKind,
    ConnectionState::{Connected, Connecting, Disconnected, SignedOut},
    ContactId, Conversation, ConversationId, DELETED_TEXT, DomainEvent, Mention, Message,
    MessageId, MessagingBackend, Network, PageToken, Secret, Timestamp, UPLOAD_LIMIT, Upload,
};
use unichat_matrix::{
    LoginError, MatrixBackend, RetryDelay, ServerInfo, Session, login, logout, server_info,
};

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
    client.backend.send_text(&room, "One", &[], None).unwrap();
    client.backend.send_text(&room, "Two", &[], None).unwrap();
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
fn a_mention_is_sent_as_a_link_that_the_bridge_reads() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    let room = ConversationId::new("!tg:synthetic.test");
    let body = "Hi <all>\n@Ana Example & @Ana Example";
    let user = ContactId::new("@telegram_7:synthetic.test");
    let mentions = [9..21, 24..36].map(|range| Mention {
        user: user.clone(),
        range,
    });
    client
        .backend
        .send_text(&room, body, &mentions, Some(&MessageId::new("$asked")))
        .unwrap();
    let started = Instant::now();
    while server.sent().is_empty() && started.elapsed() < PATIENCE {
        std::thread::sleep(Duration::from_millis(5));
    }
    let link = r#"<a href="https://matrix.to/#/@telegram_7:synthetic.test">Ana Example</a>"#;
    assert_eq!(
        server.sent()[0].2,
        json!({
            "msgtype": "m.text",
            "body": body,
            "format": "org.matrix.custom.html",
            "formatted_body": format!("Hi &lt;all&gt;<br>{link} &amp; {link}"),
            "m.mentions": {"user_ids": ["@telegram_7:synthetic.test"]},
            "m.relates_to": {"m.in_reply_to": {"event_id": "$asked"}},
        })
    );
}

#[test]
fn a_refused_text_is_reported_with_its_body() {
    let server = Homeserver::start();
    server.refuse_sends();
    let client = Client::connected(&server);
    let room = ConversationId::new("!tg:synthetic.test");
    client.backend.send_text(&room, "Lost?", &[], None).unwrap();
    match client.next() {
        DomainEvent::SendFailed {
            conversation_id,
            body,
            error,
            ..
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
    client
        .backend
        .send_text(&room, "In flight", &[], None)
        .unwrap();
    client
        .backend
        .send_text(&room, "Queued", &[], None)
        .unwrap();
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
        client.backend.send_text(&unknown, "Hi", &[], None),
        Err(BackendError::UnknownConversation(unknown.clone()))
    );
    client.backend.stop();
    let known = ConversationId::new("!tg:synthetic.test");
    assert!(matches!(
        client.backend.send_text(&known, "Hi", &[], None),
        Err(BackendError::Unavailable(_))
    ));
}

// History

const TG: &str = "!tg:synthetic.test";
const WA: &str = "!wa:synthetic.test";

fn room(id: &str) -> ConversationId {
    ConversationId::new(id)
}

fn member(user: &str, name: &str) -> Value {
    json!({"type": "m.room.member", "state_key": user,
           "content": {"membership": "join", "displayname": name}})
}

/// Messages `$1` to `$n`, message `i` sent at time `i`.
fn history(count: i64) -> Vec<Value> {
    (1..=count)
        .map(|i| {
            text(
                &format!("${i}"),
                "@sam:synthetic.test",
                i,
                &format!("Message {i}"),
            )
        })
        .collect()
}

struct Page {
    conversation: ConversationId,
    before: Option<PageToken>,
    messages: Vec<Message>,
    older: Option<PageToken>,
}

impl Page {
    fn ids(&self) -> Vec<&str> {
        self.messages.iter().map(|m| m.id.as_str()).collect()
    }
}

impl Client {
    fn next_page(&self) -> Page {
        match self.next() {
            DomainEvent::HistoryLoaded {
                conversation_id,
                before,
                messages,
                older,
            } => Page {
                conversation: conversation_id,
                before,
                messages,
                older,
            },
            other => panic!("expected a page of history, got {other:?}"),
        }
    }

    fn load(&self, id: &str, before: Option<&PageToken>) {
        self.backend.load_messages(&room(id), before).unwrap();
    }
}

#[test]
fn history_is_paged_oldest_first_back_to_the_beginning() {
    let server = Homeserver::start();
    server.set_history(TG, vec![], history(120));
    let client = Client::connected(&server);

    let mut before = None;
    let mut seen = Vec::new();
    for expected in [71..=120, 21..=70, 1..=20] {
        client.load(TG, before.as_ref());
        let page = client.next_page();
        assert_eq!(page.conversation, room(TG));
        assert_eq!(page.before, before);
        let times: Vec<_> = page
            .messages
            .iter()
            .map(|m| m.sent_at.as_millis())
            .collect();
        assert_eq!(times, expected.collect::<Vec<i64>>());
        before = page.older;
        seen.push(before.is_some());
    }
    assert_eq!(seen, [true, true, false]);

    let queries = server.message_queries();
    assert_eq!(queries[0].0, TG);
    let first = &queries[0].1;
    assert_eq!(first["dir"], "b");
    assert_eq!(first["limit"], "50");
    assert_eq!(first["filter"], r#"{"lazy_load_members":true}"#);
    assert!(!first.contains_key("from"));
    assert_eq!(queries[1].1["from"], "70");
}

#[test]
fn an_end_equal_to_the_start_is_the_beginning_and_a_short_page_is_not() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    server.queue_messages(
        TG,
        200,
        json!({"chunk": [text("$a", USER, 1, "Only one")], "end": "t1"}),
    );
    client.load(TG, None);
    let page = client.next_page();
    assert_eq!(page.older, Some(PageToken::new("t1")));
    server.queue_messages(
        TG,
        200,
        json!({"chunk": [text("$b", USER, 1, "Before")], "state": null, "end": "t1"}),
    );
    client.load(TG, page.older.as_ref());
    assert_eq!(client.next_page().older, None);
}

#[test]
fn a_page_without_readable_messages_continues_a_bounded_number_of_times() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    server.queue_messages(
        TG,
        200,
        json!({"chunk": [{"type": "m.reaction"}], "end": "t1"}),
    );
    server.queue_messages(TG, 200, json!({"chunk": null, "end": "t2"}));
    server.queue_messages(TG, 200, json!({"chunk": [text("$a", USER, 1, "Found")]}));
    client.load(TG, None);
    let page = client.next_page();
    assert_eq!(page.ids(), ["$a"]);
    assert_eq!((page.before, page.older), (None, None));
    let froms: Vec<_> = server
        .message_queries()
        .iter()
        .map(|(_, query)| query.get("from").cloned())
        .collect();
    assert_eq!(froms, [None, Some("t1".into()), Some("t2".into())]);

    for n in 0..30 {
        server.queue_messages(TG, 200, json!({"chunk": [], "end": format!("e{n}")}));
    }
    client.load(TG, None);
    let page = client.next_page();
    assert!(page.messages.is_empty());
    let asked = server.message_queries().len() - froms.len();
    assert!((2..10).contains(&asked), "asked {asked} times");
    assert_eq!(page.older, Some(PageToken::new(format!("e{}", asked - 1))));
}

#[test]
fn senders_are_named_after_the_answers_members_or_their_localpart() {
    let server = Homeserver::start();
    server.set_history(
        TG,
        vec![member("@sam:synthetic.test", "Sam Specimen")],
        vec![
            text("$1", "@sam:synthetic.test", 1, "Named"),
            text("$2", "@noor:synthetic.test", 2, "Unnamed"),
        ],
    );
    let client = Client::connected(&server);
    client.load(TG, None);
    let names: Vec<_> = client
        .next_page()
        .messages
        .iter()
        .map(|m| m.sender_name.clone())
        .collect();
    assert_eq!(names, ["Sam Specimen", "noor"]);
}

#[test]
fn a_live_message_is_named_after_the_rooms_members() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    server.queue_sync(joined(
        "s2",
        TG,
        json!({
            "state": {"events": [member("@sam:synthetic.test", "Sam Specimen")]},
            "timeline": {"events": [text("$3", "@sam:synthetic.test", 300, "New")]},
        }),
    ));
    client.next_updated();
    assert_eq!(client.next_message().sender_name, "Sam Specimen");
}

#[test]
fn formatting_becomes_spans_and_no_html_leaves_the_adapter() {
    let server = Homeserver::start();
    let event = json!({"type": "m.room.message", "event_id": "$f", "sender": "@sam:synthetic.test",
        "origin_server_ts": 1, "content": {"msgtype": "m.text", "body": "**Hi** there",
        "format": "org.matrix.custom.html", "formatted_body": "<b>Hi</b> there"}});
    server.set_history(TG, vec![], vec![event.clone()]);
    let client = Client::connected(&server);
    client.load(TG, None);
    let message = client.next_page().messages.remove(0);
    assert_eq!(message.body, "**Hi** there");
    let spans: Vec<_> = message
        .spans
        .iter()
        .map(|s| (s.text.as_str(), s.style.bold))
        .collect();
    assert_eq!(spans, [("Hi ", true), ("there", false)]);

    let mut live = event;
    live["origin_server_ts"] = json!(300);
    server.queue_sync(joined("s2", TG, json!({"timeline": {"events": [live]}})));
    client.next_updated();
    assert_eq!(client.next_message().spans, message.spans);
}

#[test]
fn a_limited_timeline_reports_the_gap_before_its_messages() {
    let server = Homeserver::start();
    let limited = |mut sync: Value| {
        for room in sync["rooms"]["join"].as_object_mut().unwrap().values_mut() {
            room["timeline"]["limited"] = json!(true);
        }
        sync
    };
    // Every room of a first sync is limited, and nothing was shown yet.
    server.queue_sync(limited(first_sync()));
    let client = Client::start(&server);
    while !matches!(client.next(), DomainEvent::ConversationsReplaced(_)) {}
    server.queue_sync(limited(joined(
        "s2",
        TG,
        json!({"timeline": {"events": [text("$3", "@sam:synthetic.test", 300, "New")]}}),
    )));
    client.next_updated();
    assert_eq!(client.next(), DomainEvent::MessagesMissed(room(TG)));
    client.next_message();
}

#[test]
fn conversations_load_concurrently_without_delaying_sync_or_sending() {
    let server = Homeserver::start();
    server.set_history(TG, vec![], history(1));
    server.set_history(WA, vec![], history(2));
    let client = Client::connected(&server);
    server.hold_messages(TG);
    client.load(TG, None);
    client.load(WA, None);
    assert_eq!(client.next_page().conversation, room(WA));
    client
        .backend
        .send_text(&room(TG), "Still sends", &[], None)
        .unwrap();
    server.queue_sync(json!({"next_batch": "s2", "rooms": {"leave": {WA: {}}}}));
    assert!(matches!(client.next(), DomainEvent::ConversationRemoved(_)));
    let started = Instant::now();
    while server.sent().is_empty() {
        assert!(started.elapsed() < PATIENCE);
        std::thread::sleep(Duration::from_millis(5));
    }
    server.release_messages(TG);
    assert_eq!(client.next_page().conversation, room(TG));
}

#[test]
fn a_failed_page_is_reported_and_not_retried() {
    let server = Homeserver::start();
    server.set_history(TG, vec![], history(1));
    let client = Client::connected(&server);
    server.queue_messages(
        TG,
        500,
        json!({"errcode": "M_UNKNOWN", "error": "Synthetic"}),
    );
    client.load(TG, Some(&PageToken::new("t9")));
    match client.next() {
        DomainEvent::HistoryFailed {
            conversation_id,
            before,
            error,
        } => {
            assert_eq!(conversation_id, room(TG));
            assert_eq!(before, Some(PageToken::new("t9")));
            assert!(!error.to_string().contains(TOKEN));
        }
        other => panic!("expected a failed page, got {other:?}"),
    }
    client.load(TG, None);
    client.next_page();
    assert_eq!(server.message_queries().len(), 2);
}

#[test]
fn stopping_abandons_the_pages_under_way() {
    let server = Homeserver::start();
    let abandoned = server.abandoned_messages();
    server.hold_messages(TG);
    let client = Client::connected(&server);
    client.load(TG, None);
    let started = Instant::now();
    while server.message_queries().is_empty() {
        assert!(started.elapsed() < PATIENCE, "the page was never asked for");
        std::thread::sleep(Duration::from_millis(5));
    }
    client.backend.stop();
    abandoned.recv_timeout(PATIENCE).unwrap();
    assert!(client.events.try_recv().is_err());
}

#[test]
fn loading_needs_a_running_backend_and_a_known_conversation() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    let unknown = room("!unknown:synthetic.test");
    assert_eq!(
        client.backend.load_messages(&unknown, None),
        Err(BackendError::UnknownConversation(unknown.clone()))
    );
    client.backend.stop();
    assert!(matches!(
        client.backend.load_messages(&room(TG), None),
        Err(BackendError::Unavailable(_))
    ));
}

// Unread counts

fn incoming(id: &str, at: i64) -> Value {
    text(id, "@maria:synthetic.test", at, "Incoming")
}

fn receipt(kind: &str, event: &str, user: &str, at: i64) -> Value {
    json!({"ephemeral": {"events": [
        {"type": "m.receipt", "content": {event: {kind: {user: {"ts": at}}}}},
    ]}})
}

fn account_data(kind: &str, content: Value) -> Value {
    json!({"account_data": {"events": [{"type": kind, "content": content}]}})
}

impl Client {
    /// The unread count of the next update, skipping the messages.
    fn next_unread(&self) -> u32 {
        loop {
            match self.next() {
                DomainEvent::ConversationUpdated(conversation) => {
                    return conversation.unread_count;
                }
                DomainEvent::MessageReceived(_) => {}
                other => panic!("expected an update, got {other:?}"),
            }
        }
    }
}

/// Queues what the next sync brings for the WhatsApp room.
fn update(server: &Homeserver, next: &str, content: Value) {
    server.queue_sync(joined(next, WA, content));
}

#[test]
fn new_messages_count_until_the_owner_reads_them() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    let messages = json!({"timeline": {"events": [incoming("$a", 300), incoming("$b", 400)]}});
    update(&server, "s2", messages);
    assert_eq!(client.next_unread(), 2);

    update(&server, "s3", receipt("m.read", "$a", USER, 500));
    assert_eq!(client.next_unread(), 1);
    update(&server, "s4", receipt("m.read.private", "$b", USER, 600));
    assert_eq!(client.next_unread(), 0);
}

#[test]
fn the_fully_read_marker_and_own_messages_read_what_came_before() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    let messages = json!({"timeline": {"events": [incoming("$a", 300), incoming("$b", 400)]}});
    update(&server, "s2", messages);
    assert_eq!(client.next_unread(), 2);

    let marker = account_data("m.fully_read", json!({"event_id": "$a"}));
    update(&server, "s3", marker);
    assert_eq!(client.next_unread(), 1);
    // Answering from the phone reads the conversation.
    let answer = text("$c", USER, 500, "On my way");
    update(&server, "s4", json!({"timeline": {"events": [answer]}}));
    assert_eq!(client.next_unread(), 0);
    update(
        &server,
        "s5",
        json!({"timeline": {"events": [incoming("$d", 600)]}}),
    );
    assert_eq!(client.next_unread(), 1);
}

#[test]
fn the_first_sync_counts_what_is_after_the_receipt_and_nothing_without_one() {
    let server = Homeserver::start();
    let mut sync = first_sync();
    let room = &mut sync["rooms"]["join"][WA];
    room["timeline"]["events"] = json!([
        incoming("$a", 100),
        incoming("$b", 200),
        incoming("$c", 300)
    ]);
    room["ephemeral"] = receipt("m.read", "$a", USER, 150)["ephemeral"].clone();
    server.queue_sync(sync);
    let client = Client::start(&server);
    client.next();
    client.next();
    let DomainEvent::ConversationsReplaced(conversations) = client.next() else {
        panic!("expected the list");
    };
    let mut counts: Vec<_> = conversations
        .iter()
        .map(|c| (c.name.as_str(), c.unread_count))
        .collect();
    counts.sort();
    assert_eq!(counts, [("María Sample", 2), ("Rust Study Group", 0)]);
}

#[test]
fn a_receipt_for_an_unknown_event_counts_from_its_time() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    let messages = json!({"timeline": {"events": [incoming("$a", 300), incoming("$b", 400)]}});
    update(&server, "s2", messages);
    assert_eq!(client.next_unread(), 2);
    // Its event was never seen, such as a reaction from long ago.
    update(&server, "s3", receipt("m.read", "$gone", USER, 350));
    assert_eq!(client.next_unread(), 1);
}

#[test]
fn other_peoples_receipts_and_repeated_events_change_nothing() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    update(
        &server,
        "s2",
        json!({"timeline": {"events": [incoming("$a", 300)]}}),
    );
    assert_eq!(client.next_unread(), 1);
    let mut theirs = receipt("m.read", "$a", "@maria:synthetic.test", 500);
    theirs["timeline"] = json!({"events": [incoming("$a", 300)]});
    update(&server, "s3", theirs);
    update(
        &server,
        "s4",
        json!({"timeline": {"events": [incoming("$b", 400)]}}),
    );
    // The next update is the one for the new message.
    assert_eq!(client.next_unread(), 2);
}

#[test]
fn marking_as_unread_shows_one_until_it_is_taken_back() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    let mark = |unread: bool| account_data("m.marked_unread", json!({"unread": unread}));
    update(&server, "s2", mark(true));
    assert_eq!(client.next_unread(), 1);
    update(&server, "s3", mark(false));
    assert_eq!(client.next_unread(), 0);
}

// Read markers

/// Waits until the server has `count` marks.
fn marks(server: &Homeserver, count: usize) -> Vec<(String, String, Value)> {
    let started = Instant::now();
    while server.marks().len() < count {
        assert!(started.elapsed() < PATIENCE, "{:?}", server.marks());
        std::thread::sleep(Duration::from_millis(5));
    }
    server.marks()
}

fn mark(kind: &str, content: Value) -> (String, String, Value) {
    (WA.into(), kind.into(), content)
}

#[test]
fn marking_as_read_tells_the_others_only_with_a_receipt() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    update(
        &server,
        "s2",
        json!({"timeline": {"events": [incoming("$a", 300)]}}),
    );
    assert_eq!(client.next_unread(), 1);

    client.backend.mark_read(&room(WA), true).unwrap();
    client.backend.mark_read(&room(WA), false).unwrap();
    assert_eq!(
        marks(&server, 2),
        [
            mark(
                "read_markers",
                json!({"m.fully_read": "$a", "m.read": "$a"})
            ),
            mark(
                "read_markers",
                json!({"m.fully_read": "$a", "m.read.private": "$a"})
            ),
        ]
    );
}

#[test]
fn marking_as_unread_is_taken_back_by_reading() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    client.backend.mark_unread(&room(WA)).unwrap();
    assert_eq!(
        marks(&server, 1),
        [mark("m.marked_unread", json!({"unread": true}))]
    );
    update(
        &server,
        "s2",
        account_data("m.marked_unread", json!({"unread": true})),
    );
    assert_eq!(client.next_unread(), 1);

    client.backend.mark_read(&room(WA), true).unwrap();
    assert_eq!(
        marks(&server, 3)[1..],
        [
            mark(
                "read_markers",
                json!({"m.fully_read": "$1", "m.read": "$1"})
            ),
            mark("m.marked_unread", json!({"unread": false})),
        ]
    );
}

#[test]
fn marking_needs_a_running_backend_and_a_known_conversation() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    let unknown = room("!nope:synthetic.test");
    assert_eq!(
        client.backend.mark_read(&unknown, true),
        Err(BackendError::UnknownConversation(unknown.clone()))
    );
    client.backend.stop();
    assert!(client.backend.mark_unread(&room(WA)).is_err());
}

#[test]
fn reading_takes_back_a_mark_the_server_has_not_echoed_yet() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    client.backend.mark_unread(&room(WA)).unwrap();
    client.backend.mark_read(&room(WA), true).unwrap();
    assert_eq!(
        marks(&server, 3)[2],
        mark("m.marked_unread", json!({"unread": false}))
    );
}

#[test]
fn a_conversation_that_is_only_marked_unread_says_so() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    update(
        &server,
        "s2",
        account_data("m.marked_unread", json!({"unread": true})),
    );
    assert!(client.next_updated().marked_unread);
    update(
        &server,
        "s3",
        json!({"timeline": {"events": [incoming("$a", 300)]}}),
    );
    let conversation = client.next_updated();
    assert_eq!(
        (conversation.unread_count, conversation.marked_unread),
        (1, false)
    );
}

// Typing

fn typing(users: &[&str]) -> Value {
    json!({"ephemeral": {"events": [
        {"type": "m.typing", "content": {"user_ids": users}},
    ]}})
}

impl Client {
    fn next_typing(&self) -> (ConversationId, Vec<String>) {
        match self.next() {
            DomainEvent::TypingChanged {
                conversation_id,
                names,
            } => (conversation_id, names),
            other => panic!("expected who is typing, got {other:?}"),
        }
    }
}

#[test]
fn others_typing_is_reported_by_name_without_the_owner() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    let name = member("@ada:synthetic.test", "Ada");
    update(&server, "s2", json!({"state": {"events": [name]}}));
    update(&server, "s3", typing(&["@ada:synthetic.test", USER]));
    assert_eq!(client.next_typing(), (room(WA), vec!["Ada".to_owned()]));
    update(&server, "s4", typing(&[]));
    assert_eq!(client.next_typing(), (room(WA), Vec::new()));
}

#[test]
fn who_was_already_typing_follows_the_first_snapshot() {
    let server = Homeserver::start();
    let mut first = first_sync();
    first["rooms"]["join"][WA]["ephemeral"] = typing(&["@ada:synthetic.test"])["ephemeral"].clone();
    server.queue_sync(first);
    let client = Client::start(&server);
    client.next();
    client.next();
    assert!(matches!(
        client.next(),
        DomainEvent::ConversationsReplaced(_)
    ));
    assert_eq!(client.next_typing().0, room(WA));
}

#[test]
fn the_owners_typing_is_told_and_taken_back() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    client.backend.set_typing(&room(WA), true).unwrap();
    client.backend.set_typing(&room(WA), false).unwrap();
    assert_eq!(
        marks(&server, 2),
        [
            mark("typing", json!({"typing": true, "timeout": 30000})),
            mark("typing", json!({"typing": false})),
        ]
    );
    let unknown = room("!nope:synthetic.test");
    assert!(client.backend.set_typing(&unknown, true).is_err());
}

// Replies, edits, and reactions

const MARIA: &str = "@maria:synthetic.test";

fn related(id: &str, kind: &str, at: i64, content: Value) -> Value {
    json!({"type": kind, "event_id": id, "sender": MARIA, "origin_server_ts": at, "content": content})
}

fn edit_of(id: &str, target: &str, body: &str) -> Value {
    let content = json!({"msgtype": "m.text", "body": format!("* {body}"),
        "m.new_content": {"msgtype": "m.text", "body": body},
        "m.relates_to": {"rel_type": "m.replace", "event_id": target}});
    related(id, "m.room.message", 400, content)
}

fn reaction_to(id: &str, target: &str, key: &str) -> Value {
    let content =
        json!({"m.relates_to": {"rel_type": "m.annotation", "event_id": target, "key": key}});
    related(id, "m.reaction", 410, content)
}

fn redaction_of(id: &str, target: &str) -> Value {
    let mut event = related(id, "m.room.redaction", 420, json!({}));
    event["redacts"] = json!(target);
    event
}

fn reply_to(id: &str, target: &str, body: &str) -> Value {
    let content = json!({"msgtype": "m.text", "body": body,
        "m.relates_to": {"m.in_reply_to": {"event_id": target}}});
    related(id, "m.room.message", 430, content)
}

impl Client {
    fn next_change(&self) -> Change {
        loop {
            if let DomainEvent::MessageChanged { change, .. } = self.next() {
                return change;
            }
        }
    }
}

#[test]
fn live_edits_reactions_and_removals_change_their_message() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    let events = json!([
        edit_of("$e", "$1", "Hi there"),
        reaction_to("$r", "$1", "👍"),
        redaction_of("$x", "$r"),
    ]);
    update(&server, "s2", json!({"timeline": {"events": events}}));

    let edit = client.next_change();
    assert_eq!((edit.id.as_str(), edit.target.as_str()), ("$e", "$1"));
    assert!(matches!(&edit.kind, ChangeKind::Edit { body, .. } if body == "Hi there"));
    let reaction = client.next_change();
    assert!(matches!(
        &reaction.kind,
        ChangeKind::Reaction { emoji, sender_name, outgoing: false }
            if emoji == "👍" && sender_name == "maria"
    ));
    let removal = client.next_change();
    assert_eq!(removal.target.as_str(), "$r");
    assert_eq!(removal.kind, ChangeKind::Removal);
}

#[test]
fn the_list_shows_the_latest_message_as_edited_or_deleted() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    let preview = |client: &Client| client.next_updated().last_message.unwrap().text;
    update(
        &server,
        "s2",
        json!({"timeline": {"events": [edit_of("$e", "$1", "Hi there")]}}),
    );
    assert_eq!(preview(&client), "Hi there");
    client.next_change();
    update(
        &server,
        "s3",
        json!({"timeline": {"events": [redaction_of("$x", "$1")]}}),
    );
    assert_eq!(preview(&client), DELETED_TEXT);
}

#[test]
fn a_reply_names_its_original_without_repeating_it() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    let quoted = "> <@sam:synthetic.test> Hello\n> again\n\nSure";
    update(
        &server,
        "s2",
        json!({"timeline": {"events": [reply_to("$a", "$1", quoted)]}}),
    );
    client.next_updated();
    let message = client.next_message();
    assert_eq!(message.body, "Sure");
    assert_eq!(message.reply.unwrap().to.as_str(), "$1");
}

#[test]
fn history_brings_the_changes_and_never_asks_for_an_original() {
    let server = Homeserver::start();
    let mut events = vec![text("$old", MARIA, 1, "The original")];
    events.extend(history(60));
    events.push(reply_to("$a", "$old", "An answer"));
    events.push(reaction_to("$r", "$a", "👍"));
    server.set_history(TG, vec![], events);
    let client = Client::connected(&server);

    client.load(TG, None);
    assert_eq!(client.next_change().id.as_str(), "$r");
    let page = client.next_page();
    // What the server holds may since have been deleted.
    assert_eq!(
        page.messages.last().unwrap().reply.clone().unwrap().quote,
        None
    );
}

#[test]
fn a_deleted_text_never_returns_to_the_list() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    let preview = |client: &Client| client.next_updated().last_message.unwrap().text;
    let send = |next: &str, event: Value| {
        update(&server, next, json!({"timeline": {"events": [event]}}));
    };
    send("s2", edit_of("$e", "$1", "Secret"));
    assert_eq!(preview(&client), "Secret");
    client.next_change();
    send("s3", redaction_of("$x", "$e"));
    assert_eq!(preview(&client), "Hi");
    client.next_change();
    send("s4", redaction_of("$y", "$1"));
    assert_eq!(preview(&client), DELETED_TEXT);
    client.next_change();
    send("s5", edit_of("$f", "$1", "Again"));
    // The list does not change: the next event is the edit itself.
    assert_eq!(client.next_change().id.as_str(), "$f");
}

#[test]
fn a_huge_reaction_is_cut_to_one_short_line() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    let key = format!("{}\n{}", "x".repeat(60_000), "y");
    send_reaction(&server, &key);
    let ChangeKind::Reaction { emoji, .. } = client.next_change().kind else {
        panic!("a reaction");
    };
    assert_eq!(emoji, "x".repeat(16));
}

fn send_reaction(server: &Homeserver, key: &str) {
    let events = json!([reaction_to("$r", "$1", key)]);
    update(server, "s2", json!({"timeline": {"events": events}}));
}

// Replying and reacting

fn sent_contents(server: &Homeserver, count: usize) -> Vec<Value> {
    let started = Instant::now();
    while server.sent().len() < count {
        assert!(started.elapsed() < PATIENCE, "{:?}", server.sent());
        std::thread::sleep(Duration::from_millis(5));
    }
    server.sent().into_iter().map(|sent| sent.2).collect()
}

#[test]
fn a_reply_a_reaction_and_its_removal_reach_the_server_in_order() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    let message = MessageId::new("$1");
    client
        .backend
        .send_text(&room(WA), "Sure", &[], Some(&message))
        .unwrap();
    client.backend.react(&room(WA), &message, "👍").unwrap();
    client
        .backend
        .unreact(&room(WA), &MessageId::new("$r"))
        .unwrap();
    assert_eq!(
        sent_contents(&server, 3),
        [
            json!({"msgtype": "m.text", "body": "Sure",
                   "m.relates_to": {"m.in_reply_to": {"event_id": "$1"}}}),
            json!({"type": "m.reaction", "content": {"m.relates_to":
                   {"rel_type": "m.annotation", "event_id": "$1", "key": "👍"}}}),
            json!({"redacts": "$r"}),
        ]
    );
}

#[test]
fn a_refused_reply_or_reaction_is_reported() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    server.refuse_sends();
    let message = MessageId::new("$1");
    client
        .backend
        .send_text(&room(WA), "Sure", &[], Some(&message))
        .unwrap();
    client.backend.react(&room(WA), &message, "👍").unwrap();
    client.backend.unreact(&room(WA), &message).unwrap();
    assert!(matches!(
        client.next(),
        DomainEvent::SendFailed { reply_to: Some(to), .. } if to == message
    ));
    for _ in 0..2 {
        assert!(matches!(client.next(), DomainEvent::ReactionFailed { .. }));
    }
}

#[test]
fn a_mute_made_elsewhere_mutes_the_conversation_until_it_ends() {
    let server = Homeserver::start();
    server.set_first_sync(first_sync());
    let client = Client::connected(&server);
    let mute = |until: i64| account_data("com.beeper.mute", json!({"muted_until": until}));
    let muted = || loop {
        if let DomainEvent::ConversationUpdated(conversation) = client.next() {
            return conversation.muted;
        }
    };
    update(&server, "s2", mute(-1));
    assert!(muted());
    // One that already ended.
    update(&server, "s3", mute(1_000));
    assert!(!muted());
    update(&server, "s4", mute(i64::MAX));
    assert!(muted());
}

// Attachments

#[test]
fn an_attachment_is_downloaded_and_a_missing_or_huge_one_reported() {
    let server = Homeserver::start();
    server.set_media("synthetic.test/small", vec![7; 32]);
    server.set_media("synthetic.test/huge", vec![0; 101 * 1024 * 1024]);
    let client = Client::connected(&server);
    let ask = |media: &str| {
        let id = AttachmentId::new(format!("mxc://synthetic.test/{media}"));
        client.backend.load_media(&id).unwrap();
        loop {
            match client.next() {
                DomainEvent::MediaLoaded { bytes, .. } => return Some(bytes.len()),
                DomainEvent::MediaFailed { .. } => return None,
                _ => {}
            }
        }
    };
    assert_eq!(ask("small"), Some(32));
    assert_eq!(ask("huge"), None);
    assert_eq!(ask("missing"), None);
    assert_eq!(ask(".."), None);
    // What a URL parser would read as a step up.
    server.set_media("synthetic.test/x", vec![1]);
    for sneaky in [".\t.", ".\n.", "."] {
        assert_eq!(ask(sneaky), None, "{sneaky:?}");
    }
}

// Uploads

#[test]
fn a_file_is_uploaded_and_sent_or_reported() {
    let server = Homeserver::start();
    server.load_sample(1_700_000_000_000);
    let client = Client::connected(&server);
    let directory = std::env::temp_dir().join(format!("unichat-upload-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let file = |name: &str, size: u64| {
        let path = directory.join(name);
        let file = std::fs::File::create(&path).unwrap();
        file.set_len(size).unwrap();
        path
    };
    let room = ConversationId::new("!rust:synthetic.test");
    let send = |path: std::path::PathBuf, caption: &str| {
        let upload = Upload {
            path,
            caption: caption.into(),
            mentions: Vec::new(),
            reply_to: None,
        };
        client.backend.send_file(&room, &upload).unwrap();
        loop {
            match client.next() {
                DomainEvent::FileSent { .. } => return Ok(()),
                DomainEvent::FileFailed { error, .. } => return Err(error.to_string()),
                _ => {}
            }
        }
    };

    assert_eq!(send(file("a.png", 32), ""), Ok(()));
    let limit = UPLOAD_LIMIT;
    assert_eq!(send(file("edge.bin", limit), "Whole"), Ok(()));
    let too_large = send(file("over.bin", limit + 1), "");
    assert_eq!(too_large, Err("larger than 100 MB".into()));
    assert_eq!(
        server.uploads(),
        [
            ("a.png".into(), "image/png".into(), 32),
            (
                "edge.bin".into(),
                "application/octet-stream".into(),
                limit as usize
            ),
        ]
    );
    let sent = server.sent();
    assert_eq!(sent[0].2["msgtype"], "m.image");
    assert_eq!(sent[0].2["body"], "a.png");
    assert_eq!(sent[1].2["body"], "Whole");
    assert_eq!(sent[1].2["filename"], "edge.bin");

    server.set_upload_limit(2 << 20);
    let refused = send(file("b.pdf", 3 << 20), "");
    assert_eq!(refused, Err("larger than 2 MB".into()));
    assert!(
        send(directory.join("absent"), "")
            .unwrap_err()
            .starts_with("cannot be read")
    );
    assert_eq!(send(directory.clone(), ""), Err("not a file".into()));
    server.refuse_sends();
    assert!(send(file("c.txt", 1), "").is_err());
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn a_server_says_who_it_is_and_whether_it_lists_pins() {
    let server = Homeserver::start();
    server.set_versions(Some(fake_homeserver::backend_versions("a0b659a")));
    let expected = ServerInfo {
        name: Some("unichat-backend".into()),
        version: Some("a0b659a".into()),
        pinned_messages: true,
    };
    assert_eq!(server_info(&server.url).unwrap(), expected);

    // One that says neither, such as TuiMessenger.
    server.set_versions(Some(json!({"versions": ["v1.11"]})));
    let unnamed = ServerInfo {
        name: None,
        version: None,
        pinned_messages: false,
    };
    assert_eq!(server_info(&server.url).unwrap(), unnamed);

    server.set_versions(None);
    let down = server_info(&server.url).unwrap_err();
    assert!(matches!(down, LoginError::Unavailable(_)), "{down:?}");
    let away = server_info("http://192.0.2.1:28008").unwrap_err();
    assert_eq!(away, LoginError::UnsupportedAddress);
}

#[test]
fn a_session_knows_the_backend_it_belongs_to() {
    let server = Homeserver::start();
    let session = session(&server);
    let port = server.url.rsplit(':').next().unwrap();
    assert!(session.is_at(&server.url));
    assert!(session.is_at(&format!("http://localhost:{port}")));
    assert!(!session.is_at("http://127.0.0.1:1"));
}

// Editing

/// A message of the owner, and the edit of it the server took.
fn own_message_and_its_edit(server: &Homeserver) {
    let original = text("$own", USER, 300, "Helo");
    update(server, "s2", json!({"timeline": {"events": [original]}}));
    let mut edit = edit_of("$edit", "$own", "Hello");
    edit["sender"] = json!(USER);
    update(server, "s3", json!({"timeline": {"events": [edit]}}));
}

fn status_of(event: &str, status: &str, message: &str) -> Value {
    let content = json!({"m.relates_to": {"rel_type": "m.reference", "event_id": event},
        "status": status, "message": message});
    related("$status", "com.beeper.message_send_status", 500, content)
}

#[test]
fn an_edit_replaces_the_text_and_names_whom_it_names() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    let mentions = [Mention {
        user: ContactId::new("@ana:synthetic.test"),
        range: 3..7,
    }];
    client
        .backend
        .edit_text(&room(WA), &MessageId::new("$1"), "Hi @Ana", &mentions)
        .unwrap();
    let html = "Hi <a href=\"https://matrix.to/#/@ana:synthetic.test\">Ana</a>";
    assert_eq!(
        sent_contents(&server, 1),
        [json!({"msgtype": "m.text", "body": "* Hi @Ana",
            "m.new_content": {"msgtype": "m.text", "body": "Hi @Ana",
                "format": "org.matrix.custom.html", "formatted_body": html,
                "m.mentions": {"user_ids": ["@ana:synthetic.test"]}},
            "m.relates_to": {"rel_type": "m.replace", "event_id": "$1"}})]
    );
}

#[test]
fn an_edit_the_server_refuses_is_reported_with_its_text() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    server.refuse_sends();
    let message = MessageId::new("$1");
    client
        .backend
        .edit_text(&room(WA), &message, "Corrected", &[])
        .unwrap();
    assert!(matches!(
        client.next(),
        DomainEvent::EditFailed { message: of, body, .. } if of == message && body == "Corrected"
    ));
}

#[test]
fn an_edit_the_network_refuses_is_taken_back_and_reported() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    own_message_and_its_edit(&server);
    let too_old = "the message is too old to be edited";
    let status = status_of("$edit", "FAIL_PERMANENT", too_old);
    update(&server, "s4", json!({"timeline": {"events": [status]}}));

    assert_eq!(client.next_change().id.as_str(), "$edit");
    // The list shows the original again.
    let preview = loop {
        if let DomainEvent::ConversationUpdated(conversation) = client.next() {
            break conversation.last_message.unwrap().text;
        }
    };
    assert_eq!(preview, "Helo");
    let refusal = client.next_change();
    assert_eq!(refusal.target.as_str(), "$edit");
    assert_eq!(refusal.kind, ChangeKind::Refusal);
    assert_eq!(
        client.next(),
        DomainEvent::EditFailed {
            conversation_id: room(WA),
            message: MessageId::new("$own"),
            body: "Hello".into(),
            mentions: Vec::new(),
            error: BackendError::Rejected(too_old.into()),
        }
    );
}

#[test]
fn a_delivered_edit_and_a_failed_message_report_no_edit() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    own_message_and_its_edit(&server);
    let events = json!([
        status_of("$edit", "SUCCESS", ""),
        status_of("$own", "FAIL_RETRIABLE", "not delivered"),
        edit_of("$after", "$1", "Marker"),
    ]);
    update(&server, "s4", json!({"timeline": {"events": events}}));
    assert_eq!(client.next_change().id.as_str(), "$edit");
    // Only the failure is a change; it takes back no edit.
    assert_eq!(client.next_change().target.as_str(), "$own");
    loop {
        match client.next() {
            DomainEvent::MessageChanged { change, .. } => {
                break assert_eq!(change.id.as_str(), "$after");
            }
            DomainEvent::EditFailed { .. } => panic!("no edit failed"),
            _ => {}
        }
    }
}

#[test]
fn only_plain_texts_are_said_to_be_editable() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    let kinds = [
        ("$text", "m.text", None),
        ("$notice", "m.notice", None),
        ("$place", "m.location", None),
        ("$wapoll", "m.text", Some("fi.mau.whatsapp.poll")),
        ("$contact", "m.text", Some("fi.mau.telegram.contact")),
        ("$dice", "m.text", Some("fi.mau.telegram.dice")),
        (
            "$buttons",
            "m.text",
            Some("fi.mau.whatsapp.buttons_response_message"),
        ),
        ("$list", "m.text", Some("fi.mau.whatsapp.list_reply")),
        (
            "$template",
            "m.text",
            Some("fi.mau.whatsapp.template_button_reply"),
        ),
        (
            "$flow",
            "m.text",
            Some("fi.mau.whatsapp.interactive_response_message"),
        ),
        ("$invite", "m.text", Some("fi.mau.whatsapp.invite")),
        (
            "$business",
            "m.text",
            Some("fi.mau.whatsapp.business_message_type"),
        ),
        ("$rich", "m.text", Some("fi.mau.whatsapp.rich_response_id")),
        // A mark that goes with plain texts too.
        ("$phone", "m.text", Some("fi.mau.double_puppet_source")),
    ];
    // What the bridges write as text without marking it, and a channel post
    // whose text starts with its name.
    let unmarked = [
        (
            "$tgpoll",
            "Poll: Lunch?\n1. Yes\nOpen the Telegram app to vote.",
        ),
        ("$game", "Game: Chess. Open the Telegram app to play."),
        (
            "$pay",
            "Sent a payment. Open WhatsApp to see the details.\n\nThanks",
        ),
        ("$channel", "News: Hello"),
    ];
    let events: Vec<Value> = kinds
        .iter()
        .map(|(id, msgtype, marker)| {
            let mut event = text(id, USER, 300, "Synthetic");
            event["content"]["msgtype"] = json!(msgtype);
            if let Some(marker) = marker {
                event["content"][*marker] = json!({});
            }
            event
        })
        .chain(unmarked.iter().map(|(id, body)| {
            let mut event = text(id, USER, 300, body);
            if *id == "$channel" {
                event["content"]["com.beeper.per_message_profile"] =
                    json!({"displayname": "News", "has_fallback": true});
            }
            event
        }))
        .collect();
    let count = events.len();
    update(&server, "s2", json!({"timeline": {"events": events}}));
    let mut texts = Vec::new();
    for _ in 0..count {
        let message = loop {
            if let DomainEvent::MessageReceived(message) = client.next() {
                break message;
            }
        };
        if message.is_text {
            texts.push(message.id.to_string());
        }
    }
    assert_eq!(texts, ["$text", "$phone"]);
}

// Forwarding

const FORWARDED: &str = "org.matrix.msc4553.forwarded";

/// The message `id` of the WhatsApp room as the application has it.
fn shown(id: &str, body: &str) -> Message {
    Message {
        id: MessageId::new(id),
        conversation_id: room(WA),
        sender: ContactId::new("@maria:synthetic.test"),
        sender_name: "María Sample".into(),
        outgoing: false,
        for_owner: false,
        sent_at: Timestamp::from_millis(100),
        body: body.into(),
        spans: Vec::new(),
        attachments: Vec::new(),
        location: None,
        reactions: Vec::new(),
        reply: None,
        is_text: true,
        edited: false,
        link_preview: None,
        deleted: false,
    }
}

/// Puts an event `id` of type `kind` in the WhatsApp room of `server`.
fn kept(server: &Homeserver, id: &str, kind: &str, content: Value) {
    server.set_event(
        WA,
        json!({"type": kind, "event_id": id, "sender": "@maria:synthetic.test",
               "origin_server_ts": 100, "content": content}),
    );
}

/// What the server was sent once there are `count` sends: the room and what.
fn sends(server: &Homeserver, count: usize) -> Vec<(String, Value)> {
    let until = Instant::now() + PATIENCE;
    while server.sent().len() < count {
        assert!(Instant::now() < until, "{:?}", server.sent());
        std::thread::sleep(Duration::from_millis(5));
    }
    let sent = server.sent().into_iter();
    sent.map(|(room, _, content)| (room, content)).collect()
}

/// `content` with the mark the WhatsApp bridge reads.
fn marked(content: Value) -> Value {
    let mut marked = content.clone();
    marked[FORWARDED] = json!({"content": content});
    marked
}

/// What arrives when the event `$f` of the WhatsApp room is forwarded.
fn forwarded(kind: &str, content: Value, message: Message) -> Value {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    kept(&server, "$f", kind, content);
    client.backend.forward(&message, &room(TG)).unwrap();
    sends(&server, 1).remove(0).1
}

#[test]
fn a_text_is_forwarded_to_each_chosen_conversation_without_what_tied_it_to_its_own() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    let content = json!({
        "msgtype": "m.text",
        "body": "> <@sam:synthetic.test> Lunch?\n\nYes, *Ana*",
        "format": "org.matrix.custom.html",
        "formatted_body": "<mx-reply><blockquote>Lunch?</blockquote></mx-reply>Yes, <b>Ana</b>",
        "m.relates_to": {"m.in_reply_to": {"event_id": "$q"}},
        "m.mentions": {"user_ids": ["@ana:synthetic.test"]},
        "com.beeper.disappearing_timer": {"type": "after_send", "timer": 1000},
    });
    kept(&server, "$f", "m.room.message", content);

    let message = shown("$f", "Yes, *Ana*");
    client.backend.forward(&message, &room(TG)).unwrap();
    client.backend.forward(&message, &room(WA)).unwrap();

    let expected = marked(json!({
        "msgtype": "m.text",
        "body": "Yes, *Ana*",
        "format": "org.matrix.custom.html",
        "formatted_body": "Yes, <b>Ana</b>",
        "m.mentions": {},
    }));
    assert_eq!(
        sends(&server, 2),
        vec![(TG.to_owned(), expected.clone()), (WA.to_owned(), expected)]
    );
}

#[test]
fn an_attachment_keeps_its_file_and_details_and_is_not_uploaded_again() {
    let voice = json!({
        "msgtype": "m.audio",
        "body": "Voice message.ogg",
        "filename": "Voice message.ogg",
        "url": "mxc://synthetic.test/voice",
        "info": {"mimetype": "audio/ogg", "size": 5, "duration": 2000},
        "org.matrix.msc3245.voice": {},
        "org.matrix.msc1767.audio": {"duration": 2000, "waveform": [1, 2]},
    });
    let mut expected = marked(voice.clone());
    expected["m.mentions"] = json!({});
    expected[FORWARDED]["content"]["m.mentions"] = json!({});
    let server = Homeserver::start();
    let client = Client::connected(&server);
    kept(&server, "$f", "m.room.message", voice);

    let message = shown("$f", "");
    client.backend.forward(&message, &room(TG)).unwrap();

    assert_eq!(sends(&server, 1), vec![(TG.to_owned(), expected)]);
    assert_eq!(server.uploads(), Vec::new());
}

#[test]
fn a_sticker_is_forwarded_as_a_sticker() {
    let sticker = json!({"body": "a cat", "url": "mxc://synthetic.test/cat",
                         "info": {"mimetype": "image/webp"}});

    let sent = forwarded("m.sticker", sticker, shown("$f", ""));

    assert_eq!(sent["type"], "m.sticker");
    assert_eq!(sent["content"]["url"], "mxc://synthetic.test/cat");
    assert_eq!(sent["content"]["body"], "a cat");
}

#[test]
fn a_message_that_was_forwarded_goes_on_without_the_bridge_header() {
    let original = json!({"msgtype": "m.image", "body": "Look", "filename": "a.jpg",
                          "url": "mxc://synthetic.test/a"});
    // As the WhatsApp bridge writes one it received.
    let content = json!({
        "msgtype": "m.image", "body": "↷ Forwarded message\nLook", "filename": "a.jpg",
        "url": "mxc://synthetic.test/a", "format": "org.matrix.custom.html",
        "formatted_body": "<strong>↷ Forwarded message</strong><br><blockquote>Look</blockquote>",
        FORWARDED: {"content": original},
    });

    let sent = forwarded(
        "m.room.message",
        content,
        shown("$f", "↷ Forwarded message\nLook"),
    );

    let mut expected = original;
    expected["m.mentions"] = json!({});
    assert_eq!(sent, marked(expected));
}

#[test]
fn a_telegram_forward_goes_on_without_its_header() {
    let text = json!({
        "msgtype": "m.text",
        "body": "Forwarded message from Sam\n\n> Two\n> lines",
        "format": "org.matrix.custom.html",
        "formatted_body": "Forwarded message from <b>Sam</b><br><blockquote data-telegram-forward>Two<br><blockquote>lines</blockquote></blockquote>",
    });
    let sent = forwarded("m.room.message", text, shown("$f", ""));
    assert_eq!(sent["body"], "Two\nlines");
    assert_eq!(
        sent["formatted_body"],
        "Two<br><blockquote>lines</blockquote>"
    );

    let photo = json!({
        "msgtype": "m.image", "body": "Forwarded message from Sam\n\n\n> ", "filename": "a.jpg",
        "url": "mxc://synthetic.test/a", "format": "org.matrix.custom.html",
        "formatted_body": "Forwarded message from <b>Sam</b>",
    });
    let sent = forwarded("m.room.message", photo, shown("$f", ""));
    assert_eq!(sent["body"], "a.jpg");
    assert_eq!(sent["formatted_body"], Value::Null);

    // Written by someone, not added by the bridge.
    let written = json!({"msgtype": "m.text", "body": "Forwarded message from me"});
    let sent = forwarded("m.room.message", written, shown("$f", ""));
    assert_eq!(sent["body"], "Forwarded message from me");
}

#[test]
fn an_edited_message_is_forwarded_with_the_text_it_shows() {
    let content = json!({"msgtype": "m.text", "body": "Helo", "format": "org.matrix.custom.html",
                         "formatted_body": "<b>Helo</b>"});
    let mut message = shown("$f", "Hello");
    message.edited = true;

    let sent = forwarded("m.room.message", content, message);

    assert_eq!(
        sent,
        marked(json!({"msgtype": "m.text", "body": "Hello", "m.mentions": {}}))
    );

    let photo = json!({"msgtype": "m.image", "body": "a.jpg", "url": "mxc://synthetic.test/a"});
    let mut message = shown("$f", "A caption");
    message.edited = true;
    let sent = forwarded("m.room.message", photo, message);
    assert_eq!(sent["body"], "A caption");
    assert_eq!(sent["filename"], "a.jpg");
}

#[test]
fn a_forward_that_cannot_be_sent_is_reported_for_each_conversation() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    let refused = |reason: &str, to: &str| DomainEvent::ForwardFailed {
        conversation_id: room(to),
        error: BackendError::Rejected(reason.into()),
    };
    assert_eq!(
        client
            .backend
            .forward(&shown("$f", "Hi"), &room("!gone:synthetic.test")),
        Err(BackendError::UnknownConversation(room(
            "!gone:synthetic.test"
        )))
    );

    // Not on the server.
    client
        .backend
        .forward(&shown("$f", "Hi"), &room(TG))
        .unwrap();
    assert!(matches!(
        client.next(),
        DomainEvent::ForwardFailed { conversation_id, .. } if conversation_id == room(TG)
    ));

    let cases = [
        (
            "$deleted",
            "m.room.message",
            json!({}),
            "the message was deleted",
        ),
        (
            "$once",
            "m.room.message",
            json!({"msgtype": "m.image", "body": "a.jpg", "url": "mxc://synthetic.test/a",
                   "com.beeper.view_limited": {"type": "view_once"}}),
            "a message to be seen once cannot be forwarded",
        ),
        (
            "$poll",
            "org.matrix.msc3381.poll.start",
            json!({"msgtype": "m.text", "body": "Lunch?"}),
            "this kind of message cannot be forwarded",
        ),
    ];
    for (id, kind, content, reason) in cases {
        kept(&server, id, kind, content);
        client.backend.forward(&shown(id, "Hi"), &room(TG)).unwrap();
        assert_eq!(client.next(), refused(reason, TG));
    }
    assert_eq!(server.sent(), Vec::new());

    server.refuse_sends();
    kept(
        &server,
        "$f",
        "m.room.message",
        json!({"msgtype": "m.text", "body": "Hi"}),
    );
    client
        .backend
        .forward(&shown("$f", "Hi"), &room(TG))
        .unwrap();
    client
        .backend
        .forward(&shown("$f", "Hi"), &room(WA))
        .unwrap();
    for to in [TG, WA] {
        assert!(matches!(
            client.next(),
            DomainEvent::ForwardFailed { conversation_id, .. } if conversation_id == room(to)
        ));
    }
}

#[test]
fn a_forward_the_network_refuses_is_reported() {
    let server = Homeserver::start();
    let client = Client::connected(&server);
    let content = marked(json!({"msgtype": "m.text", "body": "Hi"}));
    let mut own = related("$sent", "m.room.message", 400, content);
    own["sender"] = json!(USER);
    update(&server, "s2", json!({"timeline": {"events": [own]}}));
    let closed = "you cannot write in this chat";
    let status = status_of("$sent", "FAIL_PERMANENT", closed);
    update(&server, "s3", json!({"timeline": {"events": [status]}}));

    let failed = loop {
        if let failed @ DomainEvent::ForwardFailed { .. } = client.next() {
            break failed;
        }
    };
    assert_eq!(
        failed,
        DomainEvent::ForwardFailed {
            conversation_id: room(WA),
            error: BackendError::Rejected(closed.into()),
        }
    );
}

/// `content` as the Telegram bridge writes a channel post: it starts with the
/// channel's name.
fn channel_post(mut content: Value) -> Value {
    content["format"] = json!("org.matrix.custom.html");
    content["com.beeper.per_message_profile"] =
        json!({"id": "1", "displayname": "News", "has_fallback": true});
    content
}

const NAMED: &str = "<strong data-mx-profile-fallback>News: </strong>";

/// What an edited message that now shows `body` is forwarded as.
fn edited(content: Value, body: &str) -> Value {
    let mut message = shown("$f", body);
    message.edited = true;
    forwarded("m.room.message", content, message)
}

#[test]
fn a_channel_post_is_forwarded_without_the_name_its_bridge_put_first() {
    let text = channel_post(json!({"msgtype": "m.text", "body": "News: Hello",
        "formatted_body": format!("{NAMED}Hello")}));
    let sent = forwarded("m.room.message", text.clone(), shown("$f", "News: Hello"));
    assert_eq!(
        (&sent["body"], &sent["formatted_body"]),
        (&json!("Hello"), &json!("Hello"))
    );
    assert!(!sent.to_string().contains("News"), "{sent}");
    assert_eq!(edited(text, "News: Bye")["body"], "Bye");

    let photo = channel_post(json!({"msgtype": "m.image", "body": "News: ",
        "filename": "image.jpg", "url": "mxc://synthetic.test/a", "formatted_body": NAMED}));
    let sent = forwarded("m.room.message", photo, shown("$f", ""));
    assert_eq!(sent["body"], "image.jpg");
    assert!(!sent.to_string().contains("News"), "{sent}");

    // One the channel had itself forwarded: the bridge wraps the name too.
    let passed_on = channel_post(json!({"msgtype": "m.text",
        "body": "Forwarded message from Sam\n\n> News: Hi",
        "formatted_body": format!("Forwarded message from <b>Sam</b><br><blockquote data-telegram-forward>{NAMED}Hi</blockquote>")}));
    let sent = forwarded("m.room.message", passed_on, shown("$f", ""));
    assert_eq!(
        (&sent["body"], &sent["formatted_body"]),
        (&json!("Hi"), &json!("Hi"))
    );
}

#[test]
fn what_a_telegram_message_quotes_stays_in_its_conversation() {
    let reply = |body: &str, formatted: &str| {
        json!({"msgtype": "m.text", "body": body, "format": "org.matrix.custom.html",
               "formatted_body": formatted})
    };
    let cases = [
        // Part of a message of the same chat, with a quote of its own.
        reply(
            "I agree",
            "<blockquote data-telegram-partial-reply>Private <blockquote>words</blockquote></blockquote>I agree",
        ),
        // A message of another chat.
        reply(
            "In reply to Private\n\nI agree",
            "<blockquote>In reply to <b>Private</b></blockquote>I agree",
        ),
        reply(
            "In reply to Private\n\nI agree",
            "<blockquote data-telegram-partial-reply>In reply to Private:<br>words</blockquote>I agree",
        ),
        reply(
            "In reply to a story by Private\n\nI agree",
            "<blockquote>In reply to a story by Private</blockquote>I agree",
        ),
    ];
    for content in cases {
        let body = content["body"].as_str().unwrap().to_owned();
        let sent = forwarded("m.room.message", content, shown("$f", &body));
        assert_eq!(
            (&sent["body"], &sent["formatted_body"]),
            (&json!("I agree"), &json!("I agree"))
        );
    }

    let text = reply(
        "In reply to Private\n\nNo",
        "<blockquote>In reply to Private</blockquote>No",
    );
    assert_eq!(
        edited(text, "In reply to Private\n\nNever")["body"],
        "Never"
    );

    let photo = json!({"msgtype": "m.image", "body": "In reply to Private", "filename": "a.jpg",
        "url": "mxc://synthetic.test/a", "format": "org.matrix.custom.html",
        "formatted_body": "<blockquote>In reply to Private</blockquote>"});
    let sent = forwarded("m.room.message", photo, shown("$f", ""));
    assert_eq!(sent["body"], "a.jpg");
    assert_eq!(sent["formatted_body"], Value::Null);

    // A quote someone wrote.
    let written = reply(
        "> In reply to all of you",
        "<blockquote>In reply to all of you</blockquote>",
    );
    let sent = forwarded("m.room.message", written.clone(), shown("$f", ""));
    assert_eq!(sent["formatted_body"], written["formatted_body"]);
}
