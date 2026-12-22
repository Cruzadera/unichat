use std::sync::Mutex;

use eframe::egui::accesskit::Role;
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};
use unichat_core::{Conversation, EventSink, MessagePreview, MessagingBackend, Network, Timestamp};

use super::*;
use crate::synthetic::SyntheticBackend;

/// Counts what the interface asks of the backend.
struct Recording {
    inner: SyntheticBackend,
    calls: Arc<Mutex<Vec<&'static str>>>,
}

impl MessagingBackend for Recording {
    fn start(&self, events: Arc<dyn EventSink>) -> Result<(), BackendError> {
        self.calls.lock().unwrap().push("start");
        self.inner.start(events)
    }

    fn send_text(&self, id: &ConversationId, body: &str) -> Result<(), BackendError> {
        self.calls.lock().unwrap().push("send_text");
        self.inner.send_text(id, body)
    }

    fn stop(&self) {
        self.calls.lock().unwrap().push("stop");
        self.inner.stop();
    }
}

fn conversation(id: usize, network: Network, name: &str, unread_count: u32) -> Conversation {
    Conversation {
        id: ConversationId::new(id.to_string()),
        network,
        name: name.into(),
        last_message: Some(MessagePreview {
            text: "Synthetic message".into(),
            sent_at: Timestamp::from_millis(-(id as i64)),
        }),
        unread_count,
        muted: false,
    }
}

type Calls = Arc<Mutex<Vec<&'static str>>>;

fn window(conversations: Vec<Conversation>) -> (Harness<'static, UniChatApp>, Calls) {
    let ctx = Context::default();
    theme::install(&ctx);
    let calls = Calls::default();
    let backend = Recording {
        inner: SyntheticBackend::new(conversations),
        calls: calls.clone(),
    };
    let app = UniChatApp::new(
        &ctx,
        Account {
            user: "Synthetic owner".into(),
            backend: Box::new(backend),
            notice: None,
        },
    )
    .unwrap();
    let mut themed = false;
    let mut harness = Harness::builder().with_size([900.0, 600.0]).build_ui_state(
        move |ui, app: &mut UniChatApp| {
            if !themed {
                // New fonts take effect on the next frame.
                theme::install(ui.ctx());
                themed = true;
                ui.ctx().request_repaint();
                return;
            }
            app.receive_events();
            app.show(ui);
        },
        app,
    );
    harness.run();
    (harness, calls)
}

fn both_networks() -> Vec<Conversation> {
    vec![
        conversation(1, Network::WhatsApp, "María Sample", 2),
        conversation(2, Network::Telegram, "Rust Study Group", 0),
        conversation(3, Network::Unknown, "Unlabelled Room", 0),
    ]
}

fn rows(harness: &Harness<'_, UniChatApp>) -> Vec<String> {
    harness
        .query_all_by_role(Role::Button)
        .filter_map(|node| node.accesskit_node().label())
        .filter(|label| label != "Log out")
        .collect()
}

#[test]
fn both_networks_share_one_list_with_their_badges() {
    let (harness, _) = window(both_networks());
    assert_eq!(
        rows(&harness),
        [
            "María Sample, WhatsApp, 2 unread",
            "Rust Study Group, Telegram",
            "Unlabelled Room",
        ]
    );
}

#[test]
fn searching_filters_by_name_without_asking_the_backend() {
    let (mut harness, calls) = window(both_networks());
    let search = harness.get_by_role(Role::TextInput);
    search.focus();
    harness.run();
    harness.get_by_role(Role::TextInput).type_text("maria");
    harness.run();
    assert_eq!(rows(&harness), ["María Sample, WhatsApp, 2 unread"]);
    assert_eq!(*calls.lock().unwrap(), ["start"]);
}

#[test]
fn a_search_without_matches_says_so() {
    let (mut harness, _) = window(both_networks());
    harness.state_mut().query = "nobody".into();
    harness.run();
    assert!(rows(&harness).is_empty());
    harness.get_by_label("No conversations match");
}

#[test]
fn clicking_a_conversation_opens_it() {
    let (mut harness, _) = window(both_networks());
    harness.get_by_label("Rust Study Group, Telegram").click();
    harness.run();
    assert_eq!(harness.state().selected, Some(ConversationId::new("2")));
    harness.get_by_label("Rust Study Group");
}

#[test]
fn a_message_arriving_later_moves_its_conversation_up() {
    let (mut harness, _) = window(both_networks());
    harness
        .state()
        .backend
        .send_text(&ConversationId::new("2"), "Hello")
        .unwrap();
    harness.run();
    assert_eq!(rows(&harness)[0], "Rust Study Group, Telegram");
}

#[test]
fn only_visible_conversations_are_drawn() {
    let many = (0..5_000)
        .map(|id| conversation(id, Network::Telegram, &format!("Chat {id}"), 0))
        .collect();
    let (harness, _) = window(many);
    let drawn = rows(&harness).len();
    assert!((1..30).contains(&drawn), "drew {drawn} rows");
}

#[test]
fn closing_the_window_stops_the_backend() {
    let (harness, calls) = window(both_networks());
    drop(harness);
    assert_eq!(*calls.lock().unwrap(), ["start", "stop"]);
}
