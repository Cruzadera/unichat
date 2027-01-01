use std::sync::Mutex;

use crate::notify::{Alert, Click, Notifier, Sound};
use crate::settings::SoundChoice;
use eframe::egui::{
    Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, OutputCommand, PointerButton, Shape,
    TextFormat, TouchPhase, ViewportId, accesskit::Role, pos2, vec2,
};
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};
use unichat_core::{
    Attachment, AttachmentId, AttachmentKind, Change, ChangeKind, ContactId, Conversation, Cue,
    EventSink, LinkPreview, Location, Member, Mention, Message, MessageId, MessagePreview,
    MessagingBackend, Network, PageToken, Pinned, Position, Profile, RepeatLimit, Reply, Span,
    Timestamp, Upload,
};

use super::*;
use crate::{settings::Settings, synthetic::SyntheticBackend, time};

mod audio;

/// Counts what the interface asks of the backend.
struct Recording {
    inner: SyntheticBackend,
    calls: Arc<Mutex<Vec<&'static str>>>,
}

impl MessagingBackend for Recording {
    fn send_file(&self, id: &ConversationId, upload: &Upload) -> Result<(), BackendError> {
        self.calls.lock().unwrap().push("send_file");
        self.inner.send_file(id, upload)
    }

    fn edit_text(
        &self,
        id: &ConversationId,
        message: &MessageId,
        body: &str,
        mentions: &[Mention],
    ) -> Result<(), BackendError> {
        self.calls.lock().unwrap().push("edit_text");
        self.inner.edit_text(id, message, body, mentions)
    }

    fn start(&self, events: Arc<dyn EventSink>) -> Result<(), BackendError> {
        self.calls.lock().unwrap().push("start");
        self.inner.start(events)
    }

    fn send_text(
        &self,
        id: &ConversationId,
        body: &str,
        mentions: &[Mention],
        reply_to: Option<&MessageId>,
    ) -> Result<(), BackendError> {
        self.calls.lock().unwrap().push("send_text");
        self.inner.send_text(id, body, mentions, reply_to)
    }

    fn load_media(&self, id: &AttachmentId) -> Result<(), BackendError> {
        self.inner.load_media(id)
    }

    fn load_messages(
        &self,
        id: &ConversationId,
        before: Option<&PageToken>,
    ) -> Result<(), BackendError> {
        self.calls.lock().unwrap().push("load_messages");
        self.inner.load_messages(id, before)
    }

    fn mark_read(&self, id: &ConversationId, receipt: bool) -> Result<(), BackendError> {
        self.inner.mark_read(id, receipt)
    }

    fn mark_unread(&self, id: &ConversationId) -> Result<(), BackendError> {
        self.inner.mark_unread(id)
    }

    fn set_typing(&self, id: &ConversationId, typing: bool) -> Result<(), BackendError> {
        self.inner.set_typing(id, typing)
    }

    fn react(
        &self,
        id: &ConversationId,
        message: &MessageId,
        emoji: &str,
    ) -> Result<(), BackendError> {
        self.inner.react(id, message, emoji)
    }

    fn unreact(&self, id: &ConversationId, reaction: &MessageId) -> Result<(), BackendError> {
        self.inner.unreact(id, reaction)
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
        is_group: false,
        marked_unread: false,
        avatar: None,
        pinned: Vec::new(),
        members: Default::default(),
    }
}

type Calls = Arc<Mutex<Vec<&'static str>>>;

fn window(conversations: Vec<Conversation>) -> (Harness<'static, UniChatApp>, Calls) {
    let calls = Calls::default();
    let backend = Recording {
        inner: SyntheticBackend::new(conversations),
        calls: calls.clone(),
    };
    (window_with(Box::new(backend)), calls)
}

/// Emoji as in any run of the tests: no system font, drawn at once.
pub(crate) fn plain_emoji() {
    fastframe_emoji::EmojiSetup::default()
        .system(false)
        .synchronous(true)
        .install();
}

fn window_with(backend: Box<dyn MessagingBackend>) -> Harness<'static, UniChatApp> {
    window_set(backend, Settings::load(None))
}

fn window_set(
    backend: Box<dyn MessagingBackend>,
    settings: Settings,
) -> Harness<'static, UniChatApp> {
    window_for(account(backend), settings)
}

/// An account without a session, as with synthetic data.
fn account(backend: Box<dyn MessagingBackend>) -> Account {
    Account {
        user: "Synthetic owner".into(),
        backend,
        has_session: false,
        notice: None,
        own_backend: false,
        can_migrate: false,
        down: None,
    }
}

fn window_for(account: Account, settings: Settings) -> Harness<'static, UniChatApp> {
    plain_emoji();
    let ctx = Context::default();
    theme::install(&ctx);
    let app = UniChatApp::new(&ctx, account, settings).unwrap();
    let mut themed = false;
    let mut harness = Harness::builder()
        .allow_missing_glyphs()
        .with_size([900.0, 600.0])
        // Room for the repaints that background threads ask for on a slow or
        // loaded machine, past the default of four frames.
        .with_max_steps(64)
        .build_ui_state(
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
    harness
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
        .filter(|label| {
            !["Settings", "New profile", "Clear search"].contains(&label.as_str())
                && !label.starts_with("Profile ")
        })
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
        .send_text(&ConversationId::new("2"), "Hello", &[], None)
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

// History

/// A backend whose history is answered by the test, one page at a time.
#[derive(Clone, Default)]
struct Scripted {
    sink: Arc<Mutex<Option<Arc<dyn EventSink>>>>,
    asked: Arc<Mutex<Vec<Asked>>>,
    /// The conversations and texts sent.
    sent: Arc<Mutex<Vec<(String, String)>>>,
    refuses: Arc<Mutex<bool>>,
    /// The conversations marked, and how.
    marked: Arc<Mutex<Vec<(String, String)>>>,
    typed: Arc<Mutex<Vec<(String, String)>>>,
    /// Reactions, their removals and the replies sent.
    requests: Arc<Mutex<Vec<String>>>,
}

/// A conversation and the `before` token of a page asked for.
type Asked = (String, Option<String>);

impl MessagingBackend for Scripted {
    fn send_file(&self, id: &ConversationId, upload: &Upload) -> Result<(), BackendError> {
        let request = format!(
            "{id}: file {} captioned {:?}",
            upload.path.display(),
            upload.caption
        );
        self.requests.lock().unwrap().push(request);
        if *self.refuses.lock().unwrap() {
            return Err(BackendError::Rejected("refused".into()));
        }
        Ok(())
    }

    fn edit_text(
        &self,
        id: &ConversationId,
        message: &MessageId,
        body: &str,
        mentions: &[Mention],
    ) -> Result<(), BackendError> {
        let names: String = mentions
            .iter()
            .map(|m| format!(" names {} {}", &body[m.range.clone()], m.user))
            .collect();
        let request = format!("{id}: edit {message} to {body:?}{names}");
        self.requests.lock().unwrap().push(request);
        if *self.refuses.lock().unwrap() {
            return Err(BackendError::Unavailable("synthetic refusal".into()));
        }
        Ok(())
    }

    fn start(&self, events: Arc<dyn EventSink>) -> Result<(), BackendError> {
        events.emit(DomainEvent::ConnectionChanged(ConnectionState::Connected));
        events.emit(DomainEvent::ConversationsReplaced(both_networks()));
        *self.sink.lock().unwrap() = Some(events);
        Ok(())
    }

    fn send_text(
        &self,
        id: &ConversationId,
        body: &str,
        mentions: &[Mention],
        reply_to: Option<&MessageId>,
    ) -> Result<(), BackendError> {
        for mention in mentions {
            let named = &body[mention.range.clone()];
            let request = format!("{id}: {body:?} names {named} {}", mention.user);
            self.requests.lock().unwrap().push(request);
        }
        if let Some(to) = reply_to {
            let request = format!("{id}: {body} answering {to}");
            self.requests.lock().unwrap().push(request);
        }
        if *self.refuses.lock().unwrap() {
            return Err(BackendError::Unavailable("synthetic refusal".into()));
        }
        self.sent
            .lock()
            .unwrap()
            .push((id.to_string(), body.into()));
        Ok(())
    }

    fn mark_read(&self, id: &ConversationId, receipt: bool) -> Result<(), BackendError> {
        let mark = if receipt { "read" } else { "read privately" };
        self.marked
            .lock()
            .unwrap()
            .push((id.to_string(), mark.into()));
        Ok(())
    }

    fn mark_unread(&self, id: &ConversationId) -> Result<(), BackendError> {
        let mark = (id.to_string(), "unread".into());
        self.marked.lock().unwrap().push(mark);
        Ok(())
    }

    fn set_typing(&self, id: &ConversationId, typing: bool) -> Result<(), BackendError> {
        let notice = if typing { "writing" } else { "stopped" };
        let notice = (id.to_string(), notice.into());
        self.typed.lock().unwrap().push(notice);
        Ok(())
    }

    fn react(
        &self,
        id: &ConversationId,
        message: &MessageId,
        emoji: &str,
    ) -> Result<(), BackendError> {
        let request = format!("{id}: {emoji} to {message}");
        self.requests.lock().unwrap().push(request);
        Ok(())
    }

    fn unreact(&self, id: &ConversationId, reaction: &MessageId) -> Result<(), BackendError> {
        let request = format!("{id}: take back {reaction}");
        self.requests.lock().unwrap().push(request);
        Ok(())
    }

    fn load_media(&self, id: &AttachmentId) -> Result<(), BackendError> {
        let request = format!("media {id}");
        self.requests.lock().unwrap().push(request);
        Ok(())
    }

    fn load_messages(
        &self,
        id: &ConversationId,
        before: Option<&PageToken>,
    ) -> Result<(), BackendError> {
        let before = before.map(|token| token.as_str().to_owned());
        self.asked.lock().unwrap().push((id.to_string(), before));
        Ok(())
    }

    fn stop(&self) {}
}

const MARIA: &str = "María Sample, WhatsApp, 2 unread";
const RUST: &str = "Rust Study Group, Telegram";

/// Message `n` of a conversation, sent `n` minutes into 1970.
fn message(conversation: &str, n: i64) -> Message {
    Message {
        id: MessageId::new(format!("{conversation}-{n}")),
        conversation_id: ConversationId::new(conversation),
        sender: ContactId::new("sam"),
        sender_name: "Sam".into(),
        outgoing: n % 3 == 0,
        for_owner: false,
        sent_at: Timestamp::from_millis(n * 60_000),
        body: format!("Message {n}."),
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

type Window = Harness<'static, UniChatApp>;

fn scripted() -> (Window, Scripted) {
    let backend = Scripted::default();
    (window_with(Box::new(backend.clone())), backend)
}

/// The label of a row loses its unread count once the conversation is read.
fn open(window: &mut Window, row: &str) {
    let name = row.split(", ").next().unwrap();
    window
        .query_all_by_role(Role::Button)
        .find(|node| {
            let label = node.accesskit_node().label();
            label.is_some_and(|label| label.starts_with(name))
        })
        .unwrap()
        .click();
    window.run();
}

impl Scripted {
    fn emit(&self, window: &mut Window, event: DomainEvent) {
        self.sink.lock().unwrap().as_ref().unwrap().emit(event);
        window.run();
    }

    /// Answers the page before `before` with the messages in `range`.
    fn answer(
        &self,
        window: &mut Window,
        conversation: &str,
        before: Option<&str>,
        messages: Vec<Message>,
        older: Option<&str>,
    ) {
        let event = DomainEvent::HistoryLoaded {
            conversation_id: ConversationId::new(conversation),
            before: before.map(PageToken::new),
            messages,
            older: older.map(PageToken::new),
        };
        self.emit(window, event);
    }

    fn asked(&self) -> Vec<Asked> {
        self.asked.lock().unwrap().clone()
    }
}

fn messages(conversation: &str, range: std::ops::Range<i64>) -> Vec<Message> {
    range.map(|n| message(conversation, n)).collect()
}

fn newest(conversation: &str) -> Asked {
    (conversation.into(), None)
}

fn top_of(window: &Window, text: &str) -> f32 {
    window.get_by_label_contains(text).rect().top()
}

/// Turns the mouse wheel over the messages; positive goes to older ones.
fn scroll(window: &mut Window, points: f32) {
    window.hover_at(pos2(600.0, 300.0));
    window.event(Event::MouseWheel {
        unit: MouseWheelUnit::Point,
        delta: vec2(0.0, points),
        phase: TouchPhase::Move,
        source: MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    });
    window.run_steps(30);
}

#[test]
fn opening_a_conversation_shows_its_newest_messages_in_order() {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    window.get_by_label("Loading messages…");
    assert_eq!(backend.asked(), [newest("1")]);

    backend.answer(&mut window, "1", None, messages("1", 100..150), Some("t"));
    // At the newest message, with the older ones above the view.
    let viewport = 0.0..600.0;
    let last = top_of(&window, "Message 149.");
    assert!(viewport.contains(&last), "{last}");
    assert!(top_of(&window, "Message 148.") < last);
    assert!(top_of(&window, "Message 100.") < 0.0);
    assert_eq!(backend.asked().len(), 1);

    // It follows new messages while at the bottom.
    backend.emit(&mut window, DomainEvent::MessageReceived(message("1", 150)));
    let newer = top_of(&window, "Message 150.");
    assert!(viewport.contains(&newer), "{newer}");
}

#[test]
fn older_messages_load_near_the_top_without_moving_the_view() {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    backend.answer(
        &mut window,
        "1",
        None,
        messages("1", 100..150),
        Some("t100"),
    );
    scroll(&mut window, 100_000.0);
    let asked = ("1".to_owned(), Some("t100".to_owned()));
    assert_eq!(backend.asked(), [newest("1"), asked]);
    window.get_by_label("Loading older messages…");

    let before = top_of(&window, "Message 101.");
    backend.answer(
        &mut window,
        "1",
        Some("t100"),
        messages("1", 50..100),
        Some("t50"),
    );
    let after = top_of(&window, "Message 101.");
    assert!(
        (after - before).abs() < 1.0,
        "moved from {before} to {after}"
    );
    assert!(top_of(&window, "Message 99.") < after);
    assert_eq!(backend.asked().len(), 2);
}

#[test]
fn evicting_the_newest_messages_offers_to_show_them_again() {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    backend.answer(
        &mut window,
        "1",
        None,
        messages("1", 500..850),
        Some("t500"),
    );
    assert!(window.query_by_label("Show latest messages").is_none());
    scroll(&mut window, 100_000.0);
    backend.answer(
        &mut window,
        "1",
        Some("t500"),
        messages("1", 400..500),
        Some("t400"),
    );
    assert!(window.query_by_label_contains("Message 849.").is_none());

    window.get_by_label("Show latest messages").click();
    window.run();
    assert_eq!(backend.asked().last(), Some(&newest("1")));
    backend.answer(
        &mut window,
        "1",
        None,
        messages("1", 800..851),
        Some("t800"),
    );
    assert!((0.0..600.0).contains(&top_of(&window, "Message 850.")));
}

#[test]
fn a_failed_page_is_retried_only_on_request() {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    let failed = |before: Option<&str>| DomainEvent::HistoryFailed {
        conversation_id: ConversationId::new("1"),
        before: before.map(PageToken::new),
        error: BackendError::Unavailable("synthetic failure".into()),
    };
    backend.emit(&mut window, failed(None));
    window.get_by_label_contains("synthetic failure");
    assert_eq!(backend.asked().len(), 1);
    window.get_by_label("Try again").click();
    window.run();
    assert_eq!(backend.asked(), [newest("1"), newest("1")]);

    backend.answer(&mut window, "1", None, messages("1", 100..150), Some("t"));
    scroll(&mut window, 100_000.0);
    backend.emit(&mut window, failed(Some("t")));
    scroll(&mut window, 100_000.0);
    assert_eq!(backend.asked().len(), 3);
    window.get_by_label("Try again").click();
    window.run();
    assert_eq!(backend.asked().len(), 4);
}

#[test]
fn switching_conversations_while_a_page_loads_keeps_them_apart() {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    open(&mut window, RUST);
    backend.answer(&mut window, "1", None, messages("1", 1..3), None);
    window.get_by_label("Loading messages…");
    assert!(window.query_by_label_contains("Message 2.").is_none());
    backend.answer(&mut window, "2", None, messages("2", 7..8), None);
    window.get_by_label_contains("Message 7.");
    assert_eq!(backend.asked(), [newest("1"), newest("2")]);
}

#[test]
fn reopening_while_a_page_loads_asks_again_only_after_it() {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    open(&mut window, RUST);
    open(&mut window, MARIA);
    assert_eq!(backend.asked(), [newest("1"), newest("2")]);
    // That answer may be older than the second opening.
    backend.answer(&mut window, "1", None, messages("1", 1..3), None);
    window.get_by_label_contains("Message 2.");
    assert_eq!(backend.asked(), [newest("1"), newest("2"), newest("1")]);
    backend.answer(&mut window, "1", None, messages("1", 1..4), None);
    window.get_by_label_contains("Message 3.");
}

#[test]
fn an_empty_history_says_so_and_a_removed_conversation_closes() {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    backend.answer(&mut window, "1", None, Vec::new(), None);
    window.get_by_label("No messages");
    backend.emit(
        &mut window,
        DomainEvent::ConversationRemoved(ConversationId::new("1")),
    );
    window.get_by_label("Select a conversation");
}

#[test]
fn bubbles_show_sides_names_days_and_attachments() {
    let (mut window, backend) = scripted();
    open(&mut window, RUST);
    let mut incoming = messages("2", 1..3);
    let mut mine = message("2", 3);
    mine.body = "Mine".into();
    let mut named = message("2", 1_441);
    named.sender = ContactId::new("group");
    named.sender_name = "Rust Study Group".into();
    let mut photo = message("2", 1_444);
    photo.body = "A caption".into();
    photo.attachments = vec![Attachment {
        id: AttachmentId::new("a"),
        kind: AttachmentKind::Image,
        file_name: "photo.jpg".into(),
        size_bytes: None,
        preview: None,
    }];
    incoming.extend([mine, named, photo]);
    // The headings of the two days, wherever the tests run.
    let now = Zoned::now();
    let days =
        [0, 4].map(|index| time::day(time::date(incoming[index].sent_at, &now).unwrap(), &now));
    backend.answer(&mut window, "2", None, incoming, None);

    let left = |window: &Window, text: &str| window.get_by_label_contains(text).rect().left();
    assert!(left(&window, "Mine") > left(&window, "Message 1.") + 200.0);
    window.get_by_label_contains("A caption");
    // One name for the two consecutive messages; none for the one that
    // repeats the conversation's.
    assert_eq!(window.query_all_by_label("Sam").count(), 2);
    for day in days {
        assert_eq!(window.query_all_by_label(&day).count(), 1, "{day}");
    }
}

#[test]
fn a_bubble_takes_at_most_about_seventy_percent_of_the_width() {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    let mut long = message("1", 1);
    long.body = "word ".repeat(200);
    backend.answer(&mut window, "1", None, vec![long], None);
    let width = window.get_by_label_contains("word word").rect().width();
    // The content is 900 wide, less the 340 of the sidebar and the margins.
    assert!((300.0..=0.71 * 528.0).contains(&width), "{width}");
}

fn opened_urls(window: &mut Window, label: &str) -> Vec<String> {
    let at = window.get_by_label_contains(label).rect().left_center() + vec2(12.0, 0.0);
    window.hover_at(at);
    window.run_steps(2);
    // One frame each; the release completes the click.
    for pressed in [true, false] {
        window.event(Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        window.step();
    }
    window
        .output()
        .platform_output
        .commands
        .iter()
        .filter_map(|command| match command {
            OutputCommand::OpenUrl(open) => Some(open.url.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn links_open_the_address_they_lead_to() {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    let mut marked = message("1", 1);
    marked.body = "tickets".into();
    marked.spans = vec![Span {
        text: "tickets".into(),
        link: Some("https://example.test/tickets".into()),
        ..Span::default()
    }];
    let mut plain = message("1", 2);
    plain.body = "https://example.test/plain".into();
    let mut none = message("1", 3);
    none.body = "no address".into();
    backend.answer(&mut window, "1", None, vec![marked, plain, none], None);

    let text = window.get_by_label_contains("Sam: tickets").rect();
    window.hover_at(text.left_center() + vec2(12.0, 0.0));
    window.run_steps(10);
    window.get_by_label("https://example.test/tickets");

    assert_eq!(
        opened_urls(&mut window, "Sam: tickets"),
        ["https://example.test/tickets"]
    );
    assert_eq!(
        opened_urls(&mut window, "example.test/plain"),
        ["https://example.test/plain"]
    );
    assert!(opened_urls(&mut window, "no address").is_empty());
}

#[test]
fn text_in_a_bubble_can_be_selected_and_copied() {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    backend.answer(&mut window, "1", None, messages("1", 1..2), None);
    let text = window.get_by_label_contains("Message 1.").rect();
    window.drag_at(text.left_center() + vec2(1.0, 0.0));
    window.hover_at(text.right_center() - vec2(1.0, 0.0));
    window.event(Event::PointerButton {
        pos: text.right_center() - vec2(1.0, 0.0),
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    window.run_steps(2);
    window.event(Event::Copy);
    window.step();
    let copied = window.output().platform_output.commands.clone();
    assert!(
        matches!(&copied[..], [OutputCommand::CopyText(text)] if text == "Message 1."),
        "{copied:?}"
    );
}

#[test]
fn the_synthetic_history_can_be_read() {
    let (mut window, _) = window(SyntheticBackend::sample_conversations());
    open(&mut window, "María Sample, WhatsApp, 1 unread");
    assert!((0.0..600.0).contains(&top_of(&window, "See you at the station!")));
}

// Header and bubbles

/// The conversation `id` of `both_networks`, now as a group or not.
fn regrouped(id: usize, is_group: bool) -> DomainEvent {
    let mut conversation = both_networks().remove(id - 1);
    conversation.is_group = is_group;
    DomainEvent::ConversationUpdated(conversation)
}

#[test]
fn the_header_says_the_network_and_whether_it_is_a_group() {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    window.get_by_label("WhatsApp");
    backend.emit(&mut window, regrouped(1, true));
    window.get_by_label("WhatsApp · Group");

    open(&mut window, RUST);
    window.get_by_label("Telegram");
    backend.emit(&mut window, regrouped(2, true));
    window.get_by_label("Telegram · Group");
    // Who is writing takes the place of that line.
    backend.emit(&mut window, typing("2", &["Ada"]));
    window.get_by_label("Ada is typing…");
    assert!(window.query_by_label("Telegram · Group").is_none());
    backend.emit(&mut window, typing("2", &[]));
    window.get_by_label("Telegram · Group");

    open(&mut window, "Unlabelled Room");
    assert!(window.query_by_label("Group").is_none());
    backend.emit(&mut window, regrouped(3, true));
    window.get_by_label("Group");
}

#[test]
fn the_sender_name_is_inside_the_first_bubble_of_a_run() {
    let (mut window, backend) = scripted();
    open(&mut window, RUST);
    backend.answer(&mut window, "2", None, messages("2", 1..3), None);
    // Once for the two messages, over the text of the first and as far in.
    let name = window.get_by_label("Sam").rect();
    let text = window.get_by_label_contains("Message 1.").rect();
    assert!((name.left() - text.left()).abs() < 1.0, "{name:?} {text:?}");
    let gap = text.top() - name.bottom();
    assert!((0.0..6.0).contains(&gap), "{name:?} {text:?}");
}

#[test]
fn short_messages_keep_the_time_on_their_line_and_runs_sit_close() {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    let mut other = message("1", 4);
    other.sender = ContactId::new("ada");
    other.sender_name = "Ada".into();
    let mut history = messages("1", 1..3);
    history.push(other);
    backend.answer(&mut window, "1", None, history, None);
    let top = |text: &str| top_of(&window, text);
    // One line of text and its padding each, 2 apart.
    let run = top("Message 2.") - top("Message 1.");
    assert!((32.0..35.0).contains(&run), "{run}");
    // Another sender: 10 apart, with the padding of both bubbles.
    let name = window.get_by_label("Ada").rect();
    let change = name.top() - window.get_by_label_contains("Message 2.").rect().bottom();
    assert!((23.0..26.0).contains(&change), "{change}");
}

#[test]
fn a_bubble_stays_narrow_in_a_wide_window() {
    let (mut window, backend) = scripted();
    window.set_size(vec2(1600.0, 600.0));
    window.run();
    open(&mut window, MARIA);
    let mut long = message("1", 1);
    long.body = "word ".repeat(200);
    backend.answer(&mut window, "1", None, vec![long], None);
    let width = window.get_by_label_contains("word word").rect().width();
    // 520 at most, padding included.
    assert!((400.0..=498.0).contains(&width), "{width}");
}

// Log out

fn signed_in() -> Window {
    let account = Account {
        has_session: true,
        ..account(Box::new(SyntheticBackend::new(both_networks())))
    };
    let mut window = window_for(account, Settings::load(None));
    // As tall as the app opens: Account is at the foot of Settings.
    window.set_size(vec2(900.0, 720.0));
    window.run();
    window
}

#[test]
fn logging_out_is_asked_from_settings_and_confirmed() {
    let mut window = signed_in();
    assert!(window.query_by_label("Synthetic owner").is_none());
    assert!(window.query_by_label("Log out…").is_none());
    press(&mut window, "Settings");
    window.get_by_label("Account");
    window.get_by_label("Synthetic owner");

    ask_to_log_out(&mut window);
    assert!(!window.state().wants_to_log_out());
    press(&mut window, "Cancel");
    assert!(window.query_by_label("Log out").is_none());
    assert!(!window.state().wants_to_log_out());

    ask_to_log_out(&mut window);
    window.key_press(Key::Escape);
    window.run();
    assert!(window.query_by_label("Log out").is_none());

    ask_to_log_out(&mut window);
    press(&mut window, "Log out");
    assert!(window.state().wants_to_log_out());
}

#[test]
fn without_a_session_no_log_out_is_offered() {
    let (mut window, _) = scripted();
    press(&mut window, "Settings");
    window.get_by_label("Synthetic owner");
    assert!(window.query_by_label("Log out…").is_none());
}

// Composer

impl Scripted {
    fn sent(&self) -> Vec<(String, String)> {
        self.sent.lock().unwrap().clone()
    }
}

fn write(window: &mut Window, text: &str) {
    window.get_by_label("Message").focus();
    window.run();
    window.get_by_label("Message").type_text(text);
    window.run();
}

fn written(window: &Window) -> String {
    window.get_by_label("Message").value().unwrap_or_default()
}

fn text(conversation: &str, body: &str) -> (String, String) {
    (conversation.into(), body.into())
}

#[test]
fn enter_sends_the_text_and_empties_the_field() {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    write(&mut window, " Hello there ");
    window.key_press(Key::Enter);
    window.run();
    assert_eq!(backend.sent(), [text("1", "Hello there")]);
    assert_eq!(written(&window), "");

    // The field keeps the focus for the next message.
    window.get_by_label("Message").type_text("Again");
    window.run();
    window.get_by_label("Send").click();
    window.run();
    assert_eq!(backend.sent()[1..], [text("1", "Again")]);
}

#[test]
fn shift_enter_starts_a_new_line() {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    write(&mut window, "One");
    window.key_press_modifiers(Modifiers::SHIFT, Key::Enter);
    window.run();
    assert!(backend.sent().is_empty());
    window.get_by_label("Message").type_text("Two");
    window.run();
    window.key_press(Key::Enter);
    window.run();
    assert_eq!(backend.sent(), [text("1", "One\nTwo")]);
}

#[test]
fn a_blank_text_is_not_sent() {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    write(&mut window, "  ");
    window.key_press(Key::Enter);
    window.run();
    window.get_by_label("Send").click();
    window.run();
    assert!(backend.sent().is_empty());
}

#[test]
fn every_conversation_keeps_its_own_draft() {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    write(&mut window, "For María");
    open(&mut window, RUST);
    assert_eq!(written(&window), "");
    write(&mut window, "For the group");
    window.key_press(Key::Enter);
    window.run();
    open(&mut window, MARIA);
    assert_eq!(written(&window), "For María");
    assert_eq!(backend.sent(), [text("2", "For the group")]);
}

#[test]
fn a_chosen_emoji_goes_where_the_cursor_is() {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    write(&mut window, "é!");
    window.key_press(Key::ArrowLeft);
    window.run();
    window.get_by_label("Emoji").click();
    window.run();
    window.get_by_label("Search emoji").focus();
    window.run();
    window.get_by_label("Search emoji").type_text("rocket");
    window.run();
    assert!(window.query_by_label("red heart").is_none());
    window.get_by_label("rocket").click();
    window.run();
    assert_eq!(written(&window), "é🚀!");
    // Typing goes on after the emoji.
    window.get_by_label("Message").type_text("?");
    window.run();
    window.key_press(Key::Enter);
    window.run();
    assert_eq!(backend.sent(), [text("1", "é🚀?!")]);
}

#[test]
fn a_text_that_was_not_sent_can_be_sent_again_or_discarded() {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    let failed = |body: &str| DomainEvent::SendFailed {
        reply_to: None,
        conversation_id: ConversationId::new("1"),
        body: body.into(),
        mentions: Vec::new(),
        error: BackendError::Unavailable("synthetic".into()),
    };
    backend.emit(&mut window, failed("Lost text"));
    window.get_by_label_contains("Lost text");
    // It belongs to its conversation only.
    open(&mut window, RUST);
    assert!(window.query_by_label_contains("Lost text").is_none());
    open(&mut window, MARIA);
    window.get_by_label("Send again").click();
    window.run();
    assert_eq!(backend.sent(), [text("1", "Lost text")]);
    assert!(window.query_by_label_contains("Lost text").is_none());

    backend.emit(&mut window, failed("Unwanted text"));
    window.get_by_label("Discard").click();
    window.run();
    assert!(window.query_by_label_contains("Unwanted text").is_none());
    assert_eq!(backend.sent().len(), 1);
}

#[test]
fn a_text_the_backend_refuses_is_not_lost() {
    let (mut window, backend) = scripted();
    *backend.refuses.lock().unwrap() = true;
    open(&mut window, MARIA);
    write(&mut window, "Refused text");
    window.key_press(Key::Enter);
    window.run();
    window.get_by_label_contains("Refused text");
    window.get_by_label_contains("synthetic refusal");
}

#[test]
fn sending_shows_the_latest_messages() {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    backend.answer(&mut window, "1", None, messages("1", 100..150), None);
    scroll(&mut window, 2_000.0);
    assert!(top_of(&window, "Message 149.") > 600.0);
    write(&mut window, "Hello");
    window.key_press(Key::Enter);
    window.run();
    backend.emit(&mut window, DomainEvent::MessageReceived(message("1", 150)));
    assert!((0.0..600.0).contains(&top_of(&window, "Message 150.")));
}

#[test]
fn the_field_fills_the_row_under_the_messages() {
    let (mut window, _) = scripted();
    open(&mut window, MARIA);
    let field = window.get_by_label("Message").rect();
    let send = window.get_by_label("Send").rect();
    assert!(field.width() > 300.0, "{field:?}");
    assert!(field.right() < send.left(), "{field:?} {send:?}");
    assert!(field.bottom() <= 600.0, "{field:?}");
    assert!(
        (field.center().y - send.center().y).abs() < 10.0,
        "{field:?} {send:?}"
    );
}

#[test]
fn the_composer_holds_attach_emoji_field_and_send_in_order() {
    let (mut window, _) = scripted();
    open(&mut window, MARIA);
    let [attach, emoji, field, send] =
        ["Attach files", "Emoji", "Message", "Send"].map(|label| window.get_by_label(label).rect());
    assert!(attach.right() <= emoji.left(), "{attach:?} {emoji:?}");
    assert!(emoji.right() <= field.left(), "{emoji:?} {field:?}");
    assert!(field.right() <= send.left(), "{field:?} {send:?}");
    for label in ["Attach files", "Emoji", "Send"] {
        window.get_by_role_and_label(Role::Button, label);
    }
}

#[test]
fn a_chosen_emoji_replaces_the_selection() {
    let (mut window, _) = scripted();
    open(&mut window, MARIA);
    write(&mut window, "hello world");
    for _ in 0..5 {
        window.key_press_modifiers(Modifiers::SHIFT, Key::ArrowLeft);
        window.run();
    }
    window.get_by_label("Emoji").click();
    window.run();
    window.get_by_label("grinning face").click();
    window.run();
    assert_eq!(written(&window), "hello 😀");
}

#[test]
fn the_composer_fits_the_smallest_window() {
    let (mut window, _) = scripted();
    window.set_size(vec2(480.0, 320.0));
    window.run();
    open(&mut window, MARIA);
    let send = window.get_by_label("Send").rect();
    let field = window.get_by_label("Message").rect();
    assert!(send.right() <= 480.0, "{send:?}");
    assert!(field.width() > 80.0, "{field:?}");
    // The hint of the empty field stays on one line.
    assert!(field.height() < 40.0, "{field:?}");
}

// Read markers

impl Scripted {
    fn marked(&self) -> Vec<(String, String)> {
        self.marked.lock().unwrap().clone()
    }
}

fn focus(window: &mut Window, focused: bool) {
    let viewports = &mut window.input_mut().viewports;
    viewports.entry(ViewportId::ROOT).or_default().focused = Some(focused);
    window.run();
}

/// Right-clicks the row of `name` and chooses `item`.
fn choose(window: &mut Window, name: &str, item: &str) {
    window
        .query_all_by_role(Role::Button)
        .find(|node| {
            let label = node.accesskit_node().label();
            label.is_some_and(|label| label.starts_with(name))
        })
        .unwrap()
        .click_secondary();
    window.run();
    window.get_by_label(item).click();
    window.run();
}

/// What the backend says of María after something happened.
fn marias(unread: u32) -> DomainEvent {
    DomainEvent::ConversationUpdated(conversation(1, Network::WhatsApp, "María Sample", unread))
}

#[test]
fn opening_a_conversation_marks_it_read() {
    let (mut window, backend) = scripted();
    assert!(backend.marked().is_empty());
    open(&mut window, MARIA);
    assert_eq!(backend.marked(), [text("1", "read")]);
    window.get_by_label("María Sample, WhatsApp");
    // A conversation with nothing unread needs no mark.
    open(&mut window, RUST);
    assert_eq!(backend.marked().len(), 1);
}

#[test]
fn what_arrives_is_read_only_while_the_window_has_the_focus() {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    backend.emit(&mut window, marias(1));
    assert_eq!(backend.marked().len(), 2);

    focus(&mut window, false);
    backend.emit(&mut window, marias(3));
    assert_eq!(backend.marked().len(), 2);
    window.get_by_label("María Sample, WhatsApp, 3 unread");

    focus(&mut window, true);
    assert_eq!(backend.marked().len(), 3);
    window.get_by_label("María Sample, WhatsApp");
}

#[test]
fn a_conversation_marked_unread_stays_so_until_it_is_opened_again() {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    choose(&mut window, "María Sample", "Mark as unread");
    assert_eq!(backend.marked()[1..], [text("1", "unread")]);
    window.get_by_label("María Sample, WhatsApp, 1 unread");
    open(&mut window, MARIA);
    assert_eq!(backend.marked()[2..], [text("1", "read")]);
}

#[test]
fn something_new_in_a_conversation_kept_unread_is_read_as_usual() {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    choose(&mut window, "María Sample", "Mark as unread");
    backend.emit(&mut window, DomainEvent::MessageReceived(message("1", 10)));
    backend.emit(&mut window, marias(2));
    assert_eq!(backend.marked().last(), Some(&text("1", "read")));
}

#[test]
fn a_conversation_can_be_marked_read_without_opening_it() {
    let (mut window, backend) = scripted();
    choose(&mut window, "María Sample", "Mark as read");
    assert_eq!(backend.marked(), [text("1", "read")]);
    window.get_by_label("María Sample, WhatsApp");
    assert!(window.query_by_label("Message").is_none());
}

#[test]
fn turning_read_receipts_off_marks_privately_and_is_remembered() {
    let directory = std::env::temp_dir().join(format!("unichat-settings-{}", std::process::id()));
    let path = directory.join("settings.conf");
    let backend = Scripted::default();
    let mut window = window_set(
        Box::new(backend.clone()),
        Settings::load(Some(path.clone())),
    );
    window.get_by_label("Settings").click();
    window.run();
    window.get_by_label("Privacy");
    window.get_by_label("Send read receipts").click();
    window.run();
    open(&mut window, MARIA);
    assert_eq!(backend.marked(), [text("1", "read privately")]);
    assert!(!Settings::load(Some(path)).send_read_receipts);
    std::fs::remove_dir_all(directory).unwrap();
}

/// María with only the mark, as a server or the phone reports it.
fn marias_marked() -> DomainEvent {
    let mut conversation = conversation(1, Network::WhatsApp, "María Sample", 1);
    conversation.marked_unread = true;
    DomainEvent::ConversationUpdated(conversation)
}

#[test]
fn marking_another_conversation_unread_leaves_the_open_one_unread() {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    choose(&mut window, "María Sample", "Mark as unread");
    choose(&mut window, "Rust Study Group", "Mark as unread");
    assert_eq!(
        backend.marked()[1..],
        [text("1", "unread"), text("2", "unread")]
    );
}

#[test]
fn a_mark_made_on_the_phone_is_not_undone_by_the_open_conversation() {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    backend.emit(&mut window, marias_marked());
    assert_eq!(backend.marked().len(), 1);
    window.get_by_label("María Sample, WhatsApp, 1 unread");
    open(&mut window, MARIA);
    assert_eq!(backend.marked()[1..], [text("1", "read")]);
}

// Typing

impl Scripted {
    fn typed(&self) -> Vec<(String, String)> {
        self.typed.lock().unwrap().clone()
    }
}

fn typing(conversation: &str, names: &[&str]) -> DomainEvent {
    DomainEvent::TypingChanged {
        conversation_id: ConversationId::new(conversation),
        names: names.iter().map(|name| (*name).to_owned()).collect(),
    }
}

/// Lets `seconds` of the window's own time pass.
fn wait(window: &mut Window, seconds: f64) {
    let until = window.ctx.input(|input| input.time) + seconds;
    while window.ctx.input(|input| input.time) < until {
        window.step();
    }
}

#[test]
fn someone_typing_shows_in_the_list_the_header_and_below_the_messages() {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    backend.answer(&mut window, "1", None, messages("1", 1..2), None);
    backend.emit(&mut window, typing("1", &["María Sample"]));
    window.get_by_label("María Sample, WhatsApp, typing…");
    window.get_by_label("typing…");
    window.get_by_label("Typing indicator");

    backend.emit(&mut window, typing("1", &[]));
    window.get_by_label("María Sample, WhatsApp");
    assert!(window.query_by_label("typing…").is_none());
    assert!(window.query_by_label("Typing indicator").is_none());
}

#[test]
fn in_a_group_the_typers_are_named() {
    let (mut window, backend) = scripted();
    open(&mut window, RUST);
    backend.emit(&mut window, typing("2", &["Ada"]));
    window.get_by_label("Rust Study Group, Telegram, Ada is typing…");
    window.get_by_label("Ada is typing…");
    backend.emit(&mut window, typing("2", &["Ada", "Grace", "Linus"]));
    window.get_by_label("Ada, Grace and Linus are typing…");
}

#[test]
fn a_message_from_who_was_typing_or_a_lost_connection_ends_the_typing() {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    backend.emit(&mut window, typing("1", &["Sam"]));
    window.get_by_label("Sam is typing…");
    let received = DomainEvent::MessageReceived(message("1", 10));
    backend.emit(&mut window, received);
    assert!(window.query_by_label("Sam is typing…").is_none());

    backend.emit(&mut window, typing("1", &["Sam"]));
    let lost = DomainEvent::ConnectionChanged(ConnectionState::Disconnected);
    backend.emit(&mut window, lost);
    assert!(window.query_by_label("Sam is typing…").is_none());
}

#[test]
fn writing_is_told_once_until_it_pauses() {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    write(&mut window, "Hel");
    write(&mut window, "lo");
    assert_eq!(backend.typed(), [text("1", "writing")]);
    wait(&mut window, 5.0);
    assert_eq!(backend.typed()[1..], [text("1", "stopped")]);
}

#[test]
fn writing_that_goes_on_is_told_again_before_the_notice_runs_out() {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    for _ in 0..12 {
        write(&mut window, "a");
        wait(&mut window, 2.0);
    }
    assert_eq!(
        backend.typed(),
        [text("1", "writing"), text("1", "writing")]
    );
}

#[test]
fn sending_and_leaving_the_conversation_stop_the_notice() {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    write(&mut window, "Hello");
    window.get_by_label("Send").click();
    window.run();
    assert_eq!(backend.typed()[1..], [text("1", "stopped")]);

    write(&mut window, "Again");
    open(&mut window, RUST);
    assert_eq!(
        backend.typed()[2..],
        [text("1", "writing"), text("1", "stopped")]
    );
}

#[test]
fn nothing_is_told_with_typing_turned_off() {
    let (mut window, backend) = scripted();
    window.get_by_label("Settings").click();
    window.run();
    window.get_by_label("Show when you are typing").click();
    window.run();
    open(&mut window, MARIA);
    write(&mut window, "Hello");
    assert!(backend.typed().is_empty());
}

#[test]
fn a_removed_conversation_forgets_who_was_typing() {
    let (mut window, backend) = scripted();
    backend.emit(&mut window, typing("2", &["Ada"]));
    let id = ConversationId::new("2");
    backend.emit(&mut window, DomainEvent::ConversationRemoved(id));
    let back = conversation(2, Network::Telegram, "Rust Study Group", 0);
    backend.emit(&mut window, DomainEvent::ConversationUpdated(back));
    window.get_by_label("Rust Study Group, Telegram");
}

// Replies, edits, and reactions

fn changed(target: i64, id: &str, kind: ChangeKind) -> DomainEvent {
    DomainEvent::MessageChanged {
        conversation_id: ConversationId::new("1"),
        change: Change {
            id: MessageId::new(id),
            target: MessageId::new(format!("1-{target}")),
            sender: ContactId::new("sam"),
            sent_at: Timestamp::from_millis(1_000_000),
            kind,
        },
    }
}

fn reacted(target: i64, id: &str, emoji: &str, name: &str) -> DomainEvent {
    let mut event = changed(
        target,
        id,
        ChangeKind::Reaction {
            emoji: emoji.into(),
            sender_name: name.into(),
            outgoing: name == "Me",
        },
    );
    if let DomainEvent::MessageChanged { change, .. } = &mut event {
        change.sender = ContactId::new(name);
    }
    event
}

fn answering(n: i64, to: i64) -> Message {
    let mut answer = message("1", n);
    answer.reply = Some(Reply {
        to: MessageId::new(format!("1-{to}")),
        quote: None,
    });
    answer
}

#[test]
fn a_reply_quotes_its_original_and_leads_to_it() {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    let mut history = messages("1", 1..40);
    history.push(answering(40, 1));
    backend.answer(&mut window, "1", None, history, None);
    let out_of_sight = top_of(&window, "Message 1.,");
    assert!(out_of_sight < 0.0, "{out_of_sight}");

    window.get_by_label("Reply to Sam: Message 1.").click();
    window.run();
    let now = top_of(&window, "Message 1.,");
    assert!(now > 0.0 && now < 720.0, "{now}");
}

#[test]
fn a_reply_to_a_message_not_loaded_says_so() {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    backend.answer(&mut window, "1", None, vec![answering(40, 1)], None);
    window.get_by_label("Reply: Original message not loaded");
}

#[test]
fn edits_reactions_and_removals_show_on_their_message() {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    backend.answer(&mut window, "1", None, messages("1", 1..3), None);
    let edit = ChangeKind::Edit {
        body: "Corrected.".into(),
        spans: Vec::new(),
        preview: None,
        hidden: false,
        location: None,
    };
    backend.emit(&mut window, changed(1, "e", edit));
    window.get_by_label_contains("Corrected., edited");

    for (id, emoji, name) in [("a", "👍", "Me"), ("b", "👍", "Ada"), ("c", "🎉", "Ada")] {
        backend.emit(&mut window, reacted(1, id, emoji, name));
    }
    window.get_by_label("Reactions: 👍: You, Ada · 🎉: Ada");

    let mut removal = changed(1, "r", ChangeKind::Removal);
    if let DomainEvent::MessageChanged { change, .. } = &mut removal {
        change.target = MessageId::new("1-2");
    }
    backend.emit(&mut window, removal);
    window.get_by_label_contains("Sam: This message was deleted");
    assert!(window.query_by_label_contains("Message 2.").is_none());
}

#[test]
fn clicking_a_quote_of_a_message_not_loaded_never_moves_the_view_later() {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    let mut history = messages("1", 100..139);
    history.push(answering(140, 1));
    backend.answer(&mut window, "1", None, history, Some("p"));
    window
        .get_by_label("Reply: Original message not loaded")
        .click();
    window.run();
    backend.emit(
        &mut window,
        DomainEvent::MessagesMissed(ConversationId::new("1")),
    );
    let mut history = messages("1", 1..139);
    history.push(answering(140, 1));
    backend.answer(&mut window, "1", None, history, None);
    let original = top_of(&window, "Message 1.,");
    assert!(original < 0.0, "the view jumped to it: {original}");
}

// Replying and reacting from the window

fn write_into(window: &mut Window, field: &str, text: &str) {
    window.get_by_label(field).focus();
    window.run();
    window.get_by_label(field).type_text(text);
    window.run();
}

impl Scripted {
    fn requests(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }
}

/// María's conversation with two of her messages.
fn talking() -> (Window, Scripted) {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    backend.answer(&mut window, "1", None, messages("1", 1..3), None);
    (window, backend)
}

/// Right-clicks a message and chooses `item`.
fn on_message(window: &mut Window, text: &str, item: &str) {
    window.get_by_label_contains(text).click_secondary();
    window.run();
    window.get_by_label(item).click();
    window.run();
}

fn press(window: &mut Window, label: &str) {
    window.get_by_label(label).click();
    window.run();
}

/// Opens the log-out question as a screen reader does: the button is at the end
/// of Settings, below what the window shows.
fn ask_to_log_out(window: &mut Window) {
    window.get_by_label("Log out…").click_accesskit();
    window.run();
}

#[test]
fn a_reply_shows_its_quote_above_the_field_and_names_the_original() {
    let (mut window, backend) = talking();
    on_message(&mut window, "Message 1.", "Reply");
    window.get_by_label("Replying to Sam: Message 1.");
    write(&mut window, "Sure");
    press(&mut window, "Send");
    assert_eq!(backend.requests(), ["1: Sure answering 1-1"]);
    assert!(window.query_by_label_contains("Replying to").is_none());
}

#[test]
fn a_reply_can_be_dismissed_and_belongs_to_its_conversation() {
    let (mut window, backend) = talking();
    on_message(&mut window, "Message 1.", "Reply");
    open(&mut window, RUST);
    assert!(window.query_by_label_contains("Replying to").is_none());
    open(&mut window, MARIA);
    window.get_by_label_contains("Replying to");
    press(&mut window, "Cancel reply");
    assert!(window.query_by_label_contains("Replying to").is_none());

    backend.answer(&mut window, "1", None, messages("1", 1..3), None);
    on_message(&mut window, "Message 2.", "Reply");
    window.key_press(Key::Escape);
    window.run();
    assert!(window.query_by_label_contains("Replying to").is_none());
}

#[test]
fn a_double_click_beside_the_text_and_the_hover_button_reply_too() {
    let (mut window, _) = talking();
    let text = window.get_by_label_contains("Message 1.").rect();
    let beside = pos2(text.left() - 4.0, text.center().y);
    // Both clicks in one frame: the harness lets too long pass between frames.
    window.hover_at(beside);
    window.step();
    for pressed in [true, false, true, false] {
        window.input_mut().events.push(Event::PointerButton {
            pos: beside,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    }
    window.run();
    window.get_by_label("Replying to Sam: Message 1.");

    window.get_by_label_contains("Message 2.").hover();
    window.run();
    press(&mut window, "Reply to this message");
    window.get_by_label("Replying to Sam: Message 2.");
}

#[test]
fn a_failed_reply_keeps_its_original_when_sent_again() {
    let (mut window, backend) = talking();
    backend.emit(
        &mut window,
        DomainEvent::SendFailed {
            conversation_id: ConversationId::new("1"),
            body: "Sure".into(),
            mentions: Vec::new(),
            reply_to: Some(MessageId::new("1-1")),
            error: BackendError::Unavailable("synthetic".into()),
        },
    );
    press(&mut window, "Send again");
    assert_eq!(backend.requests(), ["1: Sure answering 1-1"]);
}

#[test]
fn a_reaction_is_added_replaced_and_taken_back() {
    let (mut window, backend) = talking();
    on_message(&mut window, "Message 1.", "👍");
    assert_eq!(backend.requests(), ["1: 👍 to 1-1"]);

    backend.emit(&mut window, reacted(1, "mine", "👍", "Me"));
    on_message(&mut window, "Message 1.", "😂");
    assert_eq!(
        backend.requests()[1..],
        ["1: take back mine", "1: 😂 to 1-1"]
    );
    on_message(&mut window, "Message 1.", "👍");
    assert_eq!(backend.requests()[3..], ["1: take back mine"]);
}

#[test]
fn the_button_beside_a_bubble_and_the_full_picker_react() {
    let (mut window, backend) = talking();
    window.get_by_label_contains("Message 1.").hover();
    window.run();
    press(&mut window, "Add reaction");
    press(&mut window, "React with any emoji");
    write_into(&mut window, "Search emoji", "rocket");
    press(&mut window, "rocket");
    assert_eq!(backend.requests(), ["1: 🚀 to 1-1"]);
}

#[test]
fn a_deleted_message_offers_neither() {
    let (mut window, backend) = talking();
    backend.emit(&mut window, changed(1, "r", ChangeKind::Removal));
    window
        .get_by_label_contains("This message was deleted")
        .click_secondary();
    window.run();
    assert!(window.query_by_label("Reply").is_none());
    assert!(window.query_by_label("👍").is_none());
}

#[test]
fn a_reaction_that_fails_is_reported() {
    let (mut window, backend) = talking();
    let failed = DomainEvent::ReactionFailed {
        conversation_id: ConversationId::new("1"),
        error: BackendError::Unavailable("synthetic".into()),
    };
    backend.emit(&mut window, failed);
    window.get_by_label_contains("Reaction not sent");
    press(&mut window, "Dismiss");
    assert!(
        window
            .query_by_label_contains("Reaction not sent")
            .is_none()
    );
}

#[test]
fn the_synthetic_window_shows_what_is_replied_and_reacted() {
    let (mut window, _) = window(SyntheticBackend::sample_conversations());
    open(&mut window, "María Sample, WhatsApp, 1 unread");
    on_message(&mut window, "See you at the station!", "Reply");
    write(&mut window, "On my way");
    press(&mut window, "Send");
    window.get_by_label("Reply to María Sample: See you at the station!");
    on_message(&mut window, "You: On my way", "😮");
    window.get_by_label("Reactions: 😮: You");
    on_message(&mut window, "You: On my way", "😮");
    assert!(window.query_by_label("Reactions: 😮: You").is_none());
}

#[test]
fn the_quote_above_the_field_never_keeps_a_removed_edit() {
    let (mut window, backend) = talking();
    let edit = ChangeKind::Edit {
        body: "SECRET".into(),
        spans: Vec::new(),
        preview: None,
        hidden: false,
        location: None,
    };
    backend.emit(&mut window, changed(1, "e", edit));
    on_message(&mut window, "SECRET", "Reply");
    let mut removal = changed(1, "x", ChangeKind::Removal);
    if let DomainEvent::MessageChanged { change, .. } = &mut removal {
        change.target = MessageId::new("e");
    }
    backend.emit(&mut window, removal);
    window.get_by_label("Replying to Sam: Message 1.");
    assert!(window.query_by_label_contains("SECRET").is_none());
}

#[test]
fn escape_closes_the_full_picker_and_keeps_the_reply() {
    let (mut window, _) = talking();
    on_message(&mut window, "Message 1.", "Reply");
    on_message(&mut window, "Message 2.", "React with any emoji");
    window.key_press(Key::Escape);
    window.run();
    assert!(window.query_by_label("Search emoji").is_none());
    window.get_by_label("Replying to Sam: Message 1.");
}

// Profiles

/// A window whose settings and profiles are kept in `directory`.
fn kept_in(directory: &std::path::Path) -> Window {
    let backend = SyntheticBackend::new(both_networks());
    let settings = Settings::load(Some(directory.join("settings.conf")));
    window_set(Box::new(backend), settings)
}

fn scratch(name: &str) -> std::path::PathBuf {
    let name = format!("unichat-window-{}-{name}", std::process::id());
    let directory = std::env::temp_dir().join(name);
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// The names of the conversations listed.
fn listed(window: &Window) -> Vec<String> {
    let rows = rows(window).into_iter();
    rows.map(|row| row.split(", ").next().unwrap().to_owned())
        .collect()
}

fn new_profile(window: &mut Window, name: &str, checks: &[&str]) {
    press(window, "New profile");
    write_into(window, "Profile name", name);
    for check in checks {
        window.get_by_role_and_label(Role::CheckBox, check).click();
        window.run();
    }
    press(window, "Save");
}

#[test]
fn a_new_profile_filters_the_list_and_is_there_after_a_reload() {
    let directory = scratch("reload");
    let mut window = kept_in(&directory);
    let all = listed(&window);
    new_profile(&mut window, "Work", &["Telegram"]);
    let work = listed(&window);
    assert!(!work.is_empty() && work.len() < all.len(), "{work:?}");

    let mut window = kept_in(&directory);
    assert_eq!(listed(&window), work);
    press(&mut window, "Profile All");
    assert_eq!(listed(&window), all);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn a_profile_can_be_edited_and_deleted() {
    let directory = scratch("edit");
    let mut window = kept_in(&directory);
    let all = listed(&window);
    let first = all[0].clone();
    new_profile(&mut window, "One", &[&first]);
    assert_eq!(listed(&window), std::slice::from_ref(&first));

    window
        .get_by_label_contains("Profile One")
        .click_secondary();
    window.run();
    press(&mut window, "Edit profile");
    window.get_by_role_and_label(Role::CheckBox, &first).click();
    window.run();
    window
        .get_by_role_and_label(Role::CheckBox, &all[1])
        .click();
    window.run();
    press(&mut window, "Save");
    assert_eq!(listed(&window), [all[1].clone()]);

    window
        .get_by_label_contains("Profile One")
        .click_secondary();
    window.run();
    press(&mut window, "Edit profile");
    press(&mut window, "Delete profile");
    press(&mut window, "Confirm delete");
    assert_eq!(listed(&window), all);
    assert!(
        kept_in(&directory)
            .query_by_label_contains("Profile One")
            .is_none()
    );
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn switching_closes_a_conversation_the_profile_hides() {
    let directory = scratch("hidden");
    let mut window = kept_in(&directory);
    let all = listed(&window);
    new_profile(&mut window, "One", &[&all[0]]);
    press(&mut window, "Profile All");
    let row = rows(&window)
        .into_iter()
        .find(|row| row.starts_with(&all[1]));
    open(&mut window, &row.unwrap());
    window.get_by_label("Message");
    window.get_by_label_contains("Profile One").click();
    window.run();
    assert!(window.query_by_label("Message").is_none());
    window.get_by_label("Select a conversation");
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn a_damaged_profile_file_is_reported_and_left_alone() {
    let directory = scratch("damaged");
    let file = directory.join("profiles.conf");
    std::fs::write(&file, "nonsense\n").unwrap();
    let mut window = kept_in(&directory);
    window.get_by_label_contains("The profiles could not be read");
    press(&mut window, "Profile All");
    assert_eq!(std::fs::read_to_string(file).unwrap(), "nonsense\n");
    assert_eq!(listed(&window).len(), both_networks().len());
    std::fs::remove_dir_all(directory).unwrap();
}

// Pins

fn row_menu(window: &mut Window, name: &str, item: &str) {
    let row = window
        .query_all_by_role(Role::Button)
        .find(|node| {
            let label = node.accesskit_node().label();
            label.is_some_and(|label| label.starts_with(name))
        })
        .unwrap_or_else(|| panic!("no row {name}"));
    row.click_secondary();
    window.run();
    press(window, item);
}

#[test]
fn pinned_conversations_stay_on_top_the_latest_first_and_after_a_reload() {
    let directory = scratch("pins");
    let mut window = kept_in(&directory);
    let [first, second, third] = <[String; 3]>::try_from(listed(&window)).unwrap();

    row_menu(&mut window, &second, "Pin");
    row_menu(&mut window, &third, "Pin");
    let pinned = [third.clone(), second.clone(), first.clone()];
    assert_eq!(listed(&window), pinned);
    assert!(
        rows(&window)[0].ends_with(", pinned"),
        "{:?}",
        rows(&window)
    );

    let mut window = kept_in(&directory);
    assert_eq!(listed(&window), pinned);
    row_menu(&mut window, &third, "Unpin");
    assert_eq!(listed(&window), [second, first, third]);
    std::fs::remove_dir_all(directory).unwrap();
}

// Notifications

/// What was announced and withdrawn, and the clicks waiting to be heard.
#[derive(Clone, Default)]
struct Heard {
    shown: Arc<Mutex<Vec<(String, String)>>>,
    sounds: Arc<Mutex<Vec<Option<Sound>>>>,
    withdrawn: Arc<Mutex<Vec<String>>>,
    clicked: Arc<Mutex<Vec<Click>>>,
}

impl Notifier for Heard {
    fn notify(&self, alert: &Alert) {
        let notification = &alert.notification;
        let heard = (notification.title.clone(), notification.body.clone());
        self.shown.lock().unwrap().push(heard);
        self.sounds.lock().unwrap().push(alert.sound);
    }

    fn withdraw(&self, conversation: &ConversationId) {
        self.withdrawn
            .lock()
            .unwrap()
            .push(conversation.to_string());
    }

    fn clicks(&self) -> Vec<Click> {
        std::mem::take(&mut self.clicked.lock().unwrap())
    }
}

fn listening() -> (Window, Scripted, Heard) {
    let (mut window, backend) = scripted();
    let heard = Heard::default();
    window.state_mut().notifier = Arc::new(heard.clone());
    (window, backend, heard)
}

/// A new message in the conversation `id`.
fn arrives(window: &mut Window, backend: &Scripted, id: &str, outgoing: bool) {
    // The backend counts it before reporting it.
    let id_of = ConversationId::new(id);
    let listed = window.state().conversations.conversations();
    let mut conversation = listed.iter().find(|c| c.id == id_of).unwrap().clone();
    conversation.unread_count += 1;
    backend.emit(window, DomainEvent::ConversationUpdated(conversation));
    let mut message = messages(id, 1..2).remove(0);
    message.outgoing = outgoing;
    message.body = "Hello".into();
    backend.emit(window, DomainEvent::MessageReceived(message));
}

fn count(heard: &Heard) -> usize {
    heard.shown.lock().unwrap().len()
}

#[test]
fn a_new_message_is_announced_unless_it_is_ones_own_or_being_looked_at() {
    let (mut window, backend, heard) = listening();
    arrives(&mut window, &backend, "1", false);
    let announced = ("María Sample".to_owned(), "Hello".to_owned());
    assert_eq!(*heard.shown.lock().unwrap(), [announced]);
    arrives(&mut window, &backend, "1", true);
    open(&mut window, MARIA);
    arrives(&mut window, &backend, "1", false);
    assert_eq!(count(&heard), 1);
    arrives(&mut window, &backend, "2", false);
    assert_eq!(count(&heard), 2);
}

#[test]
fn muted_conversations_and_those_outside_the_profile_stay_quiet() {
    let (mut window, backend, heard) = listening();
    let mut muted = both_networks().remove(0);
    muted.muted = true;
    backend.emit(&mut window, DomainEvent::ConversationUpdated(muted));
    arrives(&mut window, &backend, "1", false);
    assert_eq!(count(&heard), 0);

    new_profile(&mut window, "Work", &["Telegram"]);
    let mut unmuted = both_networks().remove(0);
    unmuted.muted = false;
    backend.emit(&mut window, DomainEvent::ConversationUpdated(unmuted));
    arrives(&mut window, &backend, "1", false);
    assert_eq!(count(&heard), 0);
    arrives(&mut window, &backend, "2", false);
    assert_eq!(count(&heard), 1);
}

#[test]
fn notifications_can_be_turned_off_or_keep_the_text_to_themselves() {
    let (mut window, backend, heard) = listening();
    press(&mut window, "Settings");
    press(&mut window, "Show message text");
    arrives(&mut window, &backend, "1", false);
    assert_eq!(heard.shown.lock().unwrap()[0].1, "New message");
    press(&mut window, "Desktop notifications");
    arrives(&mut window, &backend, "1", false);
    assert_eq!(count(&heard), 1);
}

#[test]
fn what_was_read_elsewhere_or_deleted_at_once_is_not_announced() {
    let (mut window, backend, heard) = listening();
    // Caught up after a gap: read on the phone meanwhile, or only marked.
    for marked_unread in [false, true] {
        let mut read = both_networks().remove(1);
        read.unread_count = u32::from(marked_unread);
        read.marked_unread = marked_unread;
        backend.emit(&mut window, DomainEvent::ConversationUpdated(read));
        let message = messages("2", 1..2).remove(0);
        backend.emit(&mut window, DomainEvent::MessageReceived(message));
    }
    assert_eq!(count(&heard), 0);

    // A message and what takes it back, or changes it, arrive together.
    let edit = ChangeKind::Edit {
        body: "Corrected".into(),
        spans: Vec::new(),
        preview: None,
        hidden: false,
        location: None,
    };
    for kind in [ChangeKind::Removal, edit] {
        let sink = backend.sink.lock().unwrap().clone().unwrap();
        let mut unread = both_networks().remove(0);
        unread.unread_count = 3;
        sink.emit(DomainEvent::ConversationUpdated(unread));
        let message = messages("1", 1..2).remove(0);
        sink.emit(DomainEvent::MessageReceived(message));
        sink.emit(changed(1, "c", kind));
        window.run();
    }
    let announced = heard.shown.lock().unwrap();
    assert_eq!(announced.len(), 1, "{announced:?}");
    assert_eq!(announced[0].1, "Corrected");
}

/// A new message in `id`, from someone else, after changing it with `change`.
fn arrives_as(window: &mut Window, backend: &Scripted, id: &str, for_owner: bool) {
    let id_of = ConversationId::new(id);
    let listed = window.state().conversations.conversations();
    let mut conversation = listed.iter().find(|c| c.id == id_of).unwrap().clone();
    conversation.unread_count += 1;
    backend.emit(window, DomainEvent::ConversationUpdated(conversation));
    let mut message = messages(id, 1..2).remove(0);
    message.outgoing = false;
    message.for_owner = for_owner;
    backend.emit(window, DomainEvent::MessageReceived(message));
}

fn group(window: &mut Window, backend: &Scripted) {
    let mut group = both_networks().remove(1);
    group.is_group = true;
    backend.emit(window, DomainEvent::ConversationUpdated(group));
}

fn sounds(heard: &Heard) -> Vec<Option<Sound>> {
    heard.sounds.lock().unwrap().clone()
}

#[test]
fn mentions_and_replies_sound_differently_and_are_not_held_back() {
    let (mut window, backend, heard) = listening();
    arrives_as(&mut window, &backend, "1", false);
    arrives_as(&mut window, &backend, "1", false);
    arrives_as(&mut window, &backend, "1", true);
    let message = Some(Sound::Bundled(Cue::Message));
    let mention = Some(Sound::Bundled(Cue::Mention));
    assert_eq!(sounds(&heard), [message, mention]);
    // Neither what follows at once nor another mention replaces it.
    arrives_as(&mut window, &backend, "1", false);
    arrives_as(&mut window, &backend, "1", true);
    assert_eq!(count(&heard), 2);
}

#[test]
fn a_group_says_who_wrote_and_can_keep_quiet_unless_addressed() {
    let (mut window, backend, heard) = listening();
    group(&mut window, &backend);
    press(&mut window, "Settings");
    press(&mut window, "Play sounds for group messages");
    arrives_as(&mut window, &backend, "2", false);
    assert_eq!(heard.shown.lock().unwrap()[0].1, "Sam: Message 1.");
    arrives_as(&mut window, &backend, "2", true);
    assert_eq!(sounds(&heard), [None, Some(Sound::Bundled(Cue::Mention))]);
}

#[test]
fn each_sound_can_be_the_systems_or_none() {
    let (mut window, backend, heard) = listening();
    window.state_mut().settings.message_sound = SoundChoice::System;
    window.state_mut().settings.mention_sound = SoundChoice::Off;
    arrives_as(&mut window, &backend, "1", false);
    arrives_as(&mut window, &backend, "1", true);
    assert_eq!(sounds(&heard), [Some(Sound::System), None]);
}

#[test]
fn reading_a_chat_withdraws_its_notification_and_lets_it_notify_again() {
    let (mut window, backend, heard) = listening();
    window.state_mut().settings.limit_repeats = RepeatLimit::All;
    arrives_as(&mut window, &backend, "1", false);
    arrives_as(&mut window, &backend, "1", false);
    assert_eq!(count(&heard), 1);
    assert!(heard.withdrawn.lock().unwrap().is_empty());
    let mut read = both_networks().remove(0);
    read.unread_count = 0;
    backend.emit(&mut window, DomainEvent::ConversationUpdated(read));
    assert_eq!(*heard.withdrawn.lock().unwrap(), ["1"]);
    arrives_as(&mut window, &backend, "1", false);
    assert_eq!(count(&heard), 2);
}

#[test]
fn a_chat_marked_unread_elsewhere_loses_its_notification() {
    let (mut window, backend, heard) = listening();
    arrives_as(&mut window, &backend, "1", false);
    let mut marked = both_networks().remove(0);
    marked.unread_count = 1;
    marked.marked_unread = true;
    backend.emit(&mut window, DomainEvent::ConversationUpdated(marked));
    assert_eq!(*heard.withdrawn.lock().unwrap(), ["1"]);
}

#[test]
fn clicking_a_notification_opens_its_chat() {
    let (mut window, backend, heard) = listening();
    arrives_as(&mut window, &backend, "1", false);
    press(&mut window, "Settings");
    heard.clicked.lock().unwrap().push(Click {
        conversation: ConversationId::new("1"),
        message: MessageId::new("1-1"),
    });
    window.state_mut().receive_events();
    window.run();
    assert_eq!(window.state().selected, Some(ConversationId::new("1")));
    assert!(!window.state().in_settings);
    assert_eq!(*heard.withdrawn.lock().unwrap(), ["1"]);
}

// Pictures

#[test]
fn a_picture_is_asked_for_only_when_on_screen_and_shown_when_it_arrives() {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    let mut history = messages("1", 1..60);
    let photo = |id: &str| Attachment {
        id: AttachmentId::new(id),
        kind: AttachmentKind::Image,
        file_name: format!("{id}.png"),
        size_bytes: None,
        preview: None,
    };
    history[0].attachments = vec![photo("far")];
    history[58].attachments = vec![photo("near")];
    backend.answer(&mut window, "1", None, history, None);
    assert_eq!(backend.requests(), ["media near"]);
    window.get_by_label("Loading photo: near.png");

    let mut bytes = std::io::Cursor::new(Vec::new());
    image::RgbImage::new(40, 30)
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    backend.emit(
        &mut window,
        DomainEvent::MediaLoaded {
            attachment: AttachmentId::new("near"),
            bytes: bytes.into_inner().into(),
        },
    );
    let started = std::time::Instant::now();
    while window.query_by_label("Photo: near.png").is_none() {
        assert!(started.elapsed().as_secs() < 20);
        window.step();
    }
}

#[test]
fn a_thumbnail_is_kept_reused_and_removed_with_its_message_or_the_session() {
    let directory = scratch("thumbnails");
    let cache = || unichat_store::Thumbnails::new(directory.join("cache"));
    let id = AttachmentId::new("near");
    // What is kept, for the photo of the first message.
    let thumbnail = |messages: &[unichat_core::Message]| {
        unichat_store::Thumbnail::new(&ConversationId::new("1"), &messages[0].id, &id)
    };
    let kept = thumbnail(&messages("1", 1..3));
    let talking_with_a_photo = || {
        let (mut window, backend) = scripted();
        window.state_mut().keep_pictures(cache());
        open(&mut window, MARIA);
        let mut history = messages("1", 1..3);
        history[0].attachments = vec![Attachment {
            id: id.clone(),
            kind: AttachmentKind::Image,
            file_name: "near.png".into(),
            size_bytes: None,
            preview: None,
        }];
        backend.answer(&mut window, "1", None, history, None);
        (window, backend)
    };
    let shown = |window: &mut Window| {
        let started = std::time::Instant::now();
        while window.query_by_label("Photo: near.png").is_none() {
            assert!(started.elapsed().as_secs() < 20);
            window.step();
        }
    };

    let (mut window, backend) = talking_with_a_photo();
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::RgbImage::new(40, 30)
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    let loaded = DomainEvent::MediaLoaded {
        attachment: id.clone(),
        bytes: bytes.into_inner().into(),
    };
    backend.emit(&mut window, loaded);
    shown(&mut window);
    assert!(cache().has(&kept));

    let (mut window, backend) = talking_with_a_photo();
    shown(&mut window);
    assert!(backend.requests().is_empty(), "{:?}", backend.requests());

    open(&mut window, "Rust Study Group");
    backend.emit(&mut window, changed(1, "r", ChangeKind::Removal));
    assert!(!cache().has(&kept));

    cache().write(&kept, b"kept").unwrap();
    window.state().drop_kept_data();
    assert!(!directory.join("cache").exists());
    std::fs::remove_dir_all(directory).unwrap();
}

#[derive(Clone, Default)]
struct Opened(Arc<Mutex<Vec<std::path::PathBuf>>>);

impl crate::files::Opener for Opened {
    fn open(&self, path: &std::path::Path) -> bool {
        self.0.lock().unwrap().push(path.to_owned());
        true
    }
}

fn file(id: &str, kind: AttachmentKind, name: &str, preview: Option<&str>) -> Attachment {
    Attachment {
        id: AttachmentId::new(id),
        kind,
        file_name: name.into(),
        size_bytes: Some(2048),
        preview: preview.map(AttachmentId::new),
    }
}

#[test]
fn a_document_or_video_is_downloaded_once_and_handed_to_the_desktop() {
    let directory = scratch("attachments");
    let (mut window, backend) = scripted();
    let opened = Opened::default();
    window.state_mut().files.store = Some(unichat_store::Downloads::new(directory.join("files")));
    window.state_mut().files.opener = Arc::new(opened.clone());
    open(&mut window, MARIA);
    let mut history = messages("1", 1..3);
    history[0].attachments = vec![file("doc", AttachmentKind::File, "notes.pdf", None)];
    history[1].attachments = vec![file("clip", AttachmentKind::Video, "a.mp4", Some("still"))];
    backend.answer(&mut window, "1", None, history, None);
    let asked = format!("{:?}", backend.requests());
    assert!(asked.contains("still") && !asked.contains("doc") && !asked.contains("clip"));

    let card = "Open notes.pdf, File · 2 KB";
    let until = |window: &mut Window, count: usize| {
        let started = std::time::Instant::now();
        while opened.0.lock().unwrap().len() < count {
            assert!(started.elapsed().as_secs() < 20);
            window.step();
        }
    };
    window.get_by_label(card).click();
    window.run();
    assert!(format!("{:?}", backend.requests()).contains("doc"));
    window.get_by_label("Open notes.pdf, File · 2 KB, downloading");
    let loaded = DomainEvent::MediaLoaded {
        attachment: AttachmentId::new("doc"),
        bytes: b"%PDF".to_vec().into(),
    };
    backend.emit(&mut window, loaded);
    until(&mut window, 1);
    let path = opened.0.lock().unwrap()[0].clone();
    assert_eq!(std::fs::read(&path).unwrap(), b"%PDF");

    // Kept: opened again without downloading.
    let before = backend.requests().len();
    window.get_by_label(card).click();
    window.run();
    until(&mut window, 2);
    assert_eq!(backend.requests().len(), before);

    window.get_by_label("Open video: a.mp4").click();
    window.run();
    let failed = DomainEvent::MediaFailed {
        attachment: AttachmentId::new("clip"),
        error: BackendError::Unavailable("gone".into()),
    };
    assert!(format!("{:?}", backend.requests()).contains("clip"));
    backend.emit(&mut window, failed);

    backend.emit(&mut window, changed(1, "r", ChangeKind::Removal));
    assert!(!path.exists());
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn a_program_is_not_opened_and_does_not_hide_behind_a_video_picture() {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    let mut history = messages("1", 1..3);
    history[0].attachments = vec![file("doc", AttachmentKind::File, "a.desktop", None)];
    let exe = file(
        "clip",
        AttachmentKind::Video,
        "holiday.mp4\u{200b}.exe",
        Some("still"),
    );
    history[1].attachments = vec![exe];
    backend.answer(&mut window, "1", None, history, None);
    let before = backend.requests().len();
    for card in [
        "Open a.desktop, File · 2 KB, not opened by UniChat",
        "Open holiday.mp4.exe, Video · 2 KB, not opened by UniChat",
    ] {
        window.get_by_label(card).click();
        window.run();
    }
    assert_eq!(backend.requests().len(), before);
}

#[test]
fn chosen_files_are_sent_with_the_text_as_caption_and_failures_stay() {
    let directory = scratch("outgoing");
    std::fs::create_dir_all(&directory).unwrap();
    let small = directory.join("a.txt");
    let large = directory.join("big.bin");
    std::fs::write(&small, "x").unwrap();
    let file = std::fs::File::create(&large).unwrap();
    file.set_len(unichat_core::UPLOAD_LIMIT + 1).unwrap();
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    let chosen = vec![small.clone(), large];
    window.state_mut().composer.files.picker = Arc::new(move || chosen.clone());

    window.get_by_label("Attach files").click();
    let started = std::time::Instant::now();
    while window.query_by_label("To send: a.txt").is_none() {
        assert!(started.elapsed().as_secs() < 20);
        window.step();
    }
    window.get_by_label("Not sent (larger than 100 MB): big.bin");

    write(&mut window, "Look");
    window.get_by_label("Send").click();
    window.run();
    let asked = backend.requests();
    let expected = format!("1: file {} captioned \"Look\"", small.display());
    assert_eq!(asked.last(), Some(&expected), "{asked:?}");
    window.get_by_label("Sending a.txt…");

    let failed = DomainEvent::FileFailed {
        conversation_id: ConversationId::new("1"),
        upload: Upload {
            path: small,
            caption: "Look".into(),
            mentions: Vec::new(),
            reply_to: None,
        },
        error: BackendError::Rejected("refused".into()),
    };
    backend.emit(&mut window, failed);
    assert!(window.query_by_label("Sending a.txt…").is_none());
    window.get_by_label("Not sent (refused): a.txt");
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn what_is_about_to_be_sent_stays_in_sight_above_the_field() {
    let (mut window, _) = scripted();
    open(&mut window, MARIA);
    let id = ConversationId::new("1");
    let attach = &mut window.state_mut().composer.files;
    for n in 0..6 {
        let upload = Upload {
            path: format!("/synthetic/failed-{n}").into(),
            caption: "Kept words".into(),
            mentions: Vec::new(),
            reply_to: None,
        };
        attach.failed(id.clone(), upload, BackendError::Rejected("refused".into()));
    }
    attach.add(&id, "/synthetic/secret.txt".into());
    attach.add(&id, "/synthetic/secret.txt".into());
    window.run();
    let chosen = window.get_by_label("To send: secret.txt").rect();
    let field = window.get_by_label("Message").rect();
    assert!(chosen.bottom() <= field.top(), "{chosen:?} under {field:?}");
    window.get_by_label("1 file to send");
    assert!(window.query_all_by_label("Caption: Kept words").count() > 0);
}

#[derive(Default)]
struct Entry(std::sync::atomic::AtomicBool);

impl crate::startup::LoginEntry for Entry {
    fn is_on(&self) -> bool {
        self.0.load(std::sync::atomic::Ordering::Relaxed)
    }

    fn set(&self, on: bool) -> std::io::Result<()> {
        self.0.store(on, std::sync::atomic::Ordering::Relaxed);
        Ok(())
    }
}

#[test]
fn starting_at_login_is_off_until_asked_and_shows_the_chosen_profile() {
    let (mut window, _) = scripted();
    let entry = Arc::new(Entry::default());
    window.state_mut().offer_startup(entry.clone());
    window.get_by_label("Settings").click();
    window.run();
    let box_of = "Start UniChat when you log in";
    assert!(!crate::startup::LoginEntry::is_on(&*entry));
    window.get_by_label(box_of).click();
    window.run();
    assert!(crate::startup::LoginEntry::is_on(&*entry));
    window.get_by_label(box_of).click();
    window.run();
    assert!(!crate::startup::LoginEntry::is_on(&*entry));

    let state = window.state_mut();
    state.profiles.profiles.list = vec![Profile {
        name: "Focus".into(),
        ..Profile::default()
    }];
    let choose = |state: &mut UniChatApp, choice| {
        state.settings.startup.as_mut().unwrap().profile = choice;
        state.show_login_profile();
        state.profiles.profiles.active.clone()
    };
    use crate::startup::AtLogin;
    let focus = Some("Focus".to_owned());
    assert_eq!(choose(state, AtLogin::Profile("Focus".into())), focus);
    assert_eq!(choose(state, AtLogin::LastUsed), focus);
    assert_eq!(choose(state, AtLogin::Profile("Gone".into())), focus);
    assert_eq!(choose(state, AtLogin::All), None);
}

#[test]
fn the_login_profile_leaves_the_last_used_one_and_follows_a_rename() {
    use crate::startup::AtLogin;
    let (mut window, _) = scripted();
    let directory = scratch("login-profile");
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("profiles.conf");
    let profile = |name: &str| Profile {
        name: name.into(),
        ..Profile::default()
    };
    let saved = unichat_core::Profiles {
        list: vec![profile("Home"), profile("Work")],
        active: Some("Home".into()),
    };
    unichat_store::save_profiles(&path, &saved).unwrap();
    let state = window.state_mut();
    state.profiles = crate::profiles::ProfileBar::load(Some(path.clone()));
    state.offer_startup(Arc::new(Entry::default()));
    state.settings.startup.as_mut().unwrap().profile = AtLogin::Profile("Work".into());
    state.show_login_profile();
    window.run();

    let edit = |window: &mut Window, chip: &str| {
        window.get_by_label_contains(chip).click_secondary();
        window.run();
        press(window, "Edit profile");
    };
    let active = || unichat_store::load_profiles(&path).unwrap().active;
    // Saving something else does not make the login profile the last used.
    edit(&mut window, "Profile Home");
    press(&mut window, "Save");
    assert_eq!(active().as_deref(), Some("Home"));

    edit(&mut window, "Profile Work");
    write_into(&mut window, "Profile name", " time");
    press(&mut window, "Save");
    let chosen = |window: &Window| {
        let startup = window.state().settings.startup.as_ref().unwrap();
        startup.profile.clone()
    };
    assert_eq!(chosen(&window), AtLogin::Profile("Work time".into()));
    assert_eq!(active().as_deref(), Some("Home"));

    edit(&mut window, "Profile Work time");
    press(&mut window, "Delete profile");
    press(&mut window, "Confirm delete");
    assert_eq!(chosen(&window), AtLogin::LastUsed);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn the_composer_controls_share_a_line() {
    let (mut window, _) = scripted();
    open(&mut window, MARIA);
    let rects = |window: &Window| {
        ["Attach files", "Message", "Emoji", "Send"].map(|label| window.get_by_label(label).rect())
    };
    let one = rects(&window);
    for rect in one {
        assert!((rect.bottom() - one[1].bottom()).abs() < 1.0, "{one:?}");
        assert!((rect.height() - one[1].height()).abs() < 1.0, "{one:?}");
    }
    write_into(&mut window, "Message", "one");
    window.key_press_modifiers(Modifiers::SHIFT, Key::Enter);
    window.run();
    window.get_by_label("Message").type_text("two");
    window.run();
    let two = rects(&window);
    assert!(two[1].height() > one[1].height() + 10.0, "{two:?}");
    for rect in two {
        assert!((rect.bottom() - two[1].bottom()).abs() < 1.0, "{two:?}");
    }
}

#[test]
fn only_the_pictures_of_rows_on_screen_are_asked_for() {
    let (mut window, backend) = scripted();
    let many = (0..200)
        .map(|index| {
            let mut one = conversation(100 + index, Network::Telegram, "Synthetic", 0);
            one.avatar = Some(AttachmentId::new(format!(
                "mxc://synthetic.test/face{index}"
            )));
            one
        })
        .collect();
    backend.emit(&mut window, DomainEvent::ConversationsReplaced(many));
    let asked = backend.requests();
    let faces = asked.iter().filter(|request| request.starts_with("media "));
    let faces = faces.count();
    assert!((1..30).contains(&faces), "{faces} of 200");
}

#[test]
fn profiles_are_imported_once_and_never_replace_one() {
    let (mut window, _) = scripted();
    let directory = scratch("import");
    std::fs::create_dir_all(&directory).unwrap();
    let source = directory.join("tuimessenger.yaml");
    let yaml = "profiles:\n  Work:\n    networks: [telegram]\n  Home:\n    networks: [whatsapp]\n";
    std::fs::write(&source, yaml).unwrap();
    let state = window.state_mut();
    state.profiles.profiles.list = vec![Profile {
        name: "Home".into(),
        ..Profile::default()
    }];
    state.offer_import(source.clone());
    // Tall enough for the list of profiles and what is under it.
    window.set_size(vec2(900.0, 900.0));
    press(&mut window, "Settings");
    press(&mut window, "Import from TuiMessenger");
    window.get_by_label("1 of 2 profiles added.");
    press(&mut window, "Import from TuiMessenger");
    window.get_by_label("0 of 2 profiles added.");
    let profiles = &window.state().profiles.profiles;
    assert_eq!(profiles.list.len(), 2);
    assert!(profiles.list[0].networks.is_empty(), "Home was replaced");
    assert_eq!(profiles.active, None);
    assert_eq!(std::fs::read_to_string(&source).unwrap(), yaml);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn a_pinned_message_is_shown_and_gone_to_loading_older_ones() {
    let (mut window, backend) = scripted();
    let mut pinned = conversation(1, Network::WhatsApp, MARIA, 0);
    pinned.pinned = vec![Pinned {
        id: MessageId::new("1-60"),
        sender_name: "Ada".into(),
        text: "The address".into(),
    }];
    backend.emit(
        &mut window,
        DomainEvent::ConversationsReplaced(vec![pinned]),
    );
    open(&mut window, MARIA);
    backend.answer(
        &mut window,
        "1",
        None,
        messages("1", 100..150),
        Some("t100"),
    );
    assert_eq!(backend.asked().len(), 1);
    let bar = window.get_by_label_contains("Ada: The address");
    assert!(bar.rect().height() > 30.0, "the message has its own row");
    bar.click();
    window.run();
    let older = ("1".to_owned(), Some("t100".to_owned()));
    assert_eq!(backend.asked(), [newest("1"), older]);
    backend.answer(&mut window, "1", Some("t100"), messages("1", 50..100), None);
    window.run();
    let top = top_of(&window, "Message 60.");
    assert!((0.0..700.0).contains(&top), "not in view: {top}");
}

// Previewing images

fn png_bytes(width: u32, height: u32) -> Arc<[u8]> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::RgbImage::new(width, height)
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    bytes.into_inner().into()
}

fn media(window: &mut Window, backend: &Scripted, id: &str, bytes: Arc<[u8]>) {
    let attachment = AttachmentId::new(id);
    backend.emit(window, DomainEvent::MediaLoaded { attachment, bytes });
}

fn wait_for(window: &mut Window, label: &str) {
    let started = std::time::Instant::now();
    while window.query_by_label(label).is_none() {
        assert!(started.elapsed().as_secs() < 20, "no {label}");
        window.step();
    }
    window.run();
}

/// A conversation with one photo, already shown in its bubble.
fn with_photo(name: &str) -> (Window, Scripted) {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    let mut history = messages("1", 1..3);
    history[1].attachments = vec![file("mxc://photo", AttachmentKind::Image, name, None)];
    backend.answer(&mut window, "1", None, history, None);
    media(&mut window, &backend, "mxc://photo", png_bytes(40, 30));
    wait_for(&mut window, &format!("Photo: {name}"));
    (window, backend)
}

fn click(window: &mut Window, label: &str) {
    window.get_by_label(label).click();
    window.run();
}

/// A click that starts work in the background, which `run` cannot wait for.
fn launch(window: &mut Window, label: &str) {
    window.get_by_label(label).click();
    window.step();
}

fn disabled(window: &Window, label: &str) -> bool {
    window.get_by_label(label).accesskit_node().is_disabled()
}

/// Makes the save dialog answer `chosen`, and records the names suggested.
fn saving_to(window: &mut Window, chosen: Option<std::path::PathBuf>) -> Arc<Mutex<Vec<String>>> {
    let suggested = Arc::new(Mutex::new(Vec::new()));
    let names = suggested.clone();
    window.state_mut().saves.saver = Arc::new(move |name, _| {
        names.lock().unwrap().push(name.to_owned());
        chosen.clone()
    });
    suggested
}

#[test]
fn clicking_an_image_previews_its_original_after_loading_it() {
    let (mut window, backend) = with_photo("cat.png");
    click(&mut window, "Photo: cat.png");
    assert_eq!(
        backend.requests(),
        ["media mxc://photo", "media mxc://photo"]
    );
    window.get_by_label("Loading original…");
    assert!(disabled(&window, "Download"));
    media(&mut window, &backend, "mxc://photo", png_bytes(1_600, 900));
    wait_for(&mut window, "Preview: cat.png");
    assert!(!disabled(&window, "Download"));
    let shown = window.get_by_label("Preview: cat.png").rect();
    assert!(shown.width() > 260.0, "not larger: {shown}");
    assert!((shown.width() / shown.height() - 16.0 / 9.0).abs() < 0.01);
}

#[test]
fn the_preview_closes_with_escape_its_button_or_a_click_outside_the_image() {
    let (mut window, backend) = with_photo("cat.png");
    for way in ["escape", "button", "outside"] {
        click(&mut window, "Photo: cat.png");
        media(&mut window, &backend, "mxc://photo", png_bytes(40, 30));
        wait_for(&mut window, "Preview: cat.png");
        click(&mut window, "Preview: cat.png");
        window.get_by_label("Preview: cat.png");
        match way {
            "escape" => window.key_press(Key::Escape),
            "button" => window.get_by_label("Close").click(),
            _ => {
                let at = pos2(3.0, 300.0);
                window.event(Event::PointerMoved(at));
                for pressed in [true, false] {
                    window.event(Event::PointerButton {
                        pos: at,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    });
                }
            }
        }
        window.run();
        assert!(window.query_by_label("Close").is_none(), "{way}");
    }
}

#[test]
fn the_preview_is_opened_and_closed_with_the_keyboard() {
    let (mut window, _) = with_photo("cat.png");
    window.get_by_label("Photo: cat.png").focus();
    window.run();
    window.key_press(Key::Enter);
    window.run();
    assert!(window.get_by_label("Close").is_focused());
    window.key_press(Key::Enter);
    window.run();
    assert!(window.query_by_label("Close").is_none());
}

#[test]
fn an_image_that_cannot_be_loaded_says_so_and_keeps_its_bubble() {
    let (mut window, backend) = with_photo("cat.png");
    click(&mut window, "Photo: cat.png");
    backend.emit(
        &mut window,
        DomainEvent::MediaFailed {
            attachment: AttachmentId::new("mxc://photo"),
            error: BackendError::Unavailable("offline".into()),
        },
    );
    window.get_by_label("This image could not be loaded.");
    click(&mut window, "Close");
    window.get_by_label("Photo: cat.png");
}

#[test]
fn an_original_past_the_limits_is_not_shown_but_can_be_downloaded() {
    let (mut window, backend) = with_photo("cat.png");
    click(&mut window, "Photo: cat.png");
    let large: Arc<[u8]> = vec![0; 20 * 1024 * 1024 + 1].into();
    media(&mut window, &backend, "mxc://photo", large);
    wait_for(&mut window, "This image cannot be shown.");
    assert!(!disabled(&window, "Download"));
    click(&mut window, "Close");
    window.get_by_label("Photo: cat.png");
}

#[test]
fn downloading_saves_the_original_bytes_under_a_safe_name() {
    let directory = scratch("download");
    std::fs::create_dir_all(&directory).unwrap();
    let target = directory.join("saved.png");
    let (mut window, backend) = with_photo("../../.evil.png");
    let suggested = saving_to(&mut window, Some(target.clone()));
    click(&mut window, "Photo: ../../.evil.png");
    let original = png_bytes(900, 900);
    media(&mut window, &backend, "mxc://photo", original.clone());
    launch(&mut window, "Download");
    let started = std::time::Instant::now();
    while std::fs::read(&target).ok().as_deref() != Some(&original[..]) {
        assert!(started.elapsed().as_secs() < 20);
        window.step();
    }
    assert_eq!(*suggested.lock().unwrap(), ["evil.png"]);
}

#[test]
fn cancelling_the_save_dialog_does_nothing_and_a_failed_save_says_so() {
    let (mut window, backend) = with_photo("cat.png");
    let suggested = saving_to(&mut window, None);
    click(&mut window, "Photo: cat.png");
    media(&mut window, &backend, "mxc://photo", png_bytes(40, 30));
    launch(&mut window, "Download");
    let started = std::time::Instant::now();
    while suggested.lock().unwrap().is_empty() || disabled(&window, "Download") {
        assert!(started.elapsed().as_secs() < 20);
        window.step();
    }
    assert!(window.query_by_label("Could not save the file.").is_none());
    saving_to(&mut window, Some("/nonexistent/cat.png".into()));
    launch(&mut window, "Download");
    wait_for(&mut window, "Could not save the file.");
}

#[test]
fn the_preview_closes_when_its_message_is_deleted() {
    let (mut window, backend) = with_photo("cat.png");
    click(&mut window, "Photo: cat.png");
    backend.emit(
        &mut window,
        DomainEvent::MessageChanged {
            conversation_id: ConversationId::new("1"),
            change: Change {
                id: MessageId::new("removal"),
                target: MessageId::new("1-2"),
                sender: ContactId::new("sender"),
                sent_at: Timestamp::from_millis(0),
                kind: ChangeKind::Removal,
            },
        },
    );
    assert!(window.query_by_label("Close").is_none());
}

#[test]
fn clicking_download_before_the_original_arrives_keeps_the_preview() {
    let (mut window, _) = with_photo("cat.png");
    click(&mut window, "Photo: cat.png");
    let at = window.get_by_label("Download").rect().center();
    window.event(Event::PointerMoved(at));
    for pressed in [true, false] {
        window.event(Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    }
    window.run();
    window.get_by_label("Loading original…");
}

#[test]
fn escape_closes_the_preview_and_keeps_the_pending_reply() {
    let (mut window, _) = with_photo("cat.png");
    let at = window.get_by_label("Photo: cat.png").rect().center();
    window.event(Event::PointerMoved(at));
    for pressed in [true, false] {
        window.event(Event::PointerButton {
            pos: at,
            button: PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    }
    window.run();
    click(&mut window, "Reply");
    click(&mut window, "Photo: cat.png");
    window.key_press(Key::Escape);
    window.run();
    assert!(window.query_by_label("Close").is_none());
    window.get_by_label("Cancel reply");
}

/// María's conversation with the field focused and `copied` as the files of the
/// clipboard.
fn about_to_paste(copied: Vec<std::path::PathBuf>) -> (Window, Scripted) {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    window.state_mut().composer.files.clipboard = Arc::new(move || copied.clone());
    window.get_by_label("Message").focus();
    window.run();
    (window, backend)
}

fn screenshot() -> Event {
    let pixels = [20, 40, 60, 255].repeat(6);
    let image = eframe::egui::ColorImage::from_rgba_unmultiplied([3, 2], &pixels);
    Event::PasteImage(Arc::new(image))
}

fn release_v() -> Event {
    Event::Key {
        key: Key::V,
        physical_key: None,
        pressed: false,
        repeat: false,
        modifiers: Modifiers::COMMAND,
    }
}

fn step_until(window: &mut Window, label: &str) {
    let started = std::time::Instant::now();
    while window.query_by_label(label).is_none() {
        assert!(started.elapsed().as_secs() < 20, "no {label}");
        window.step();
    }
}

/// The file of the last upload asked for.
fn uploaded(backend: &Scripted) -> std::path::PathBuf {
    let asked = backend.requests();
    let last = asked.last().unwrap();
    let rest = last.split_once(": file ").unwrap().1;
    rest.rsplit_once(" captioned ").unwrap().0.into()
}

fn chosen_labels(window: &Window) -> usize {
    window.query_all_by_label_contains("To send: ").count()
}

#[test]
fn a_pasted_screenshot_is_previewed_sent_as_png_and_leaves_no_file() {
    use std::os::unix::fs::PermissionsExt;

    let (mut window, backend) = about_to_paste(Vec::new());
    window.event(screenshot());
    window.run();
    assert_eq!(chosen_labels(&window), 1);
    let started = std::time::Instant::now();
    while window.query_all_by_label_contains("Preview of ").count() == 0 {
        assert!(started.elapsed().as_secs() < 20);
        window.step();
    }
    assert!(backend.requests().iter().all(|r| !r.contains(": file ")));

    window.get_by_label("Send").click();
    window.run();
    let path = uploaded(&backend);
    let name = path.file_name().unwrap().to_str().unwrap();
    assert!(name.starts_with("Pasted image ") && name.ends_with(".png"));
    let picture = image::open(&path).unwrap().into_rgba8();
    assert_eq!(picture.dimensions(), (3, 2));
    assert_eq!(picture.get_pixel(0, 0).0, [20, 40, 60, 255]);
    let mode = |path: &std::path::Path| path.metadata().unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&path), 0o600);
    assert_eq!(mode(path.parent().unwrap()), 0o700);

    let upload = Upload {
        path: path.clone(),
        caption: String::new(),
        mentions: Vec::new(),
        reply_to: None,
    };
    let failed = DomainEvent::FileFailed {
        conversation_id: ConversationId::new("1"),
        upload: upload.clone(),
        error: BackendError::Rejected("refused".into()),
    };
    backend.emit(&mut window, failed);
    assert!(path.exists(), "kept to try again");
    window.get_by_label("Try again").click();
    window.run();
    assert!(path.exists());
    let sent = DomainEvent::FileSent {
        conversation_id: ConversationId::new("1"),
        upload,
    };
    backend.emit(&mut window, sent);
    assert!(!path.parent().unwrap().exists());
}

#[test]
fn a_pasted_image_stays_in_its_conversation_and_removing_it_deletes_it() {
    let (mut window, backend) = about_to_paste(Vec::new());
    window.event(screenshot());
    window.run();
    let id = ConversationId::new("1");
    let path = window.state_mut().composer.files.take(&id).remove(0);
    window.state_mut().composer.files.add(&id, path.clone());
    open(&mut window, RUST);
    assert_eq!(chosen_labels(&window), 0);
    open(&mut window, MARIA);
    window.get_by_label("Remove").click();
    window.run();
    assert_eq!(chosen_labels(&window), 0);
    assert!(!path.parent().unwrap().exists());
    assert!(backend.requests().iter().all(|r| !r.contains(": file ")));
}

#[test]
fn copied_image_files_are_attached_with_their_own_names() {
    let directory = scratch("copied");
    let images = [directory.join("cat.png"), directory.join("dog.JPG")];
    for path in &images {
        std::fs::write(path, "x").unwrap();
    }
    // What the file manager offers as text, or nothing at all.
    for event in [Some(Event::Paste("file:///cat.png".into())), None] {
        let (mut window, _) = about_to_paste(images.to_vec());
        if let Some(event) = event {
            window.event(event);
        }
        window.event(release_v());
        window.run();
        window.get_by_label("To send: cat.png");
        window.get_by_label("To send: dog.JPG");
        assert_eq!(chosen_labels(&window), 2);
        assert_eq!(written(&window), "");
    }
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn pasting_text_and_other_files_is_as_before() {
    let directory = scratch("copied-other");
    let notes = directory.join("notes.txt");
    let picture = directory.join("cat.png");
    std::fs::write(&notes, "x").unwrap();
    std::fs::write(&picture, "x").unwrap();
    for copied in [Vec::new(), vec![notes, picture]] {
        let (mut window, _) = about_to_paste(copied);
        window.event(Event::Paste("some words".into()));
        window.event(release_v());
        window.run();
        assert_eq!(written(&window), "some words");
        assert_eq!(chosen_labels(&window), 0);
    }
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn a_paste_outside_the_field_attaches_nothing() {
    let (mut window, _) = scripted();
    open(&mut window, MARIA);
    window.event(screenshot());
    window.run();
    assert_eq!(chosen_labels(&window), 0);
}

#[test]
fn a_copied_image_over_the_limit_is_refused_and_says_so() {
    let directory = scratch("copied-large");
    let large = directory.join("huge.png");
    let file = std::fs::File::create(&large).unwrap();
    file.set_len(unichat_core::UPLOAD_LIMIT + 1).unwrap();
    let (mut window, _) = about_to_paste(vec![large]);
    window.event(release_v());
    window.run();
    step_until(&mut window, "Not sent (larger than 100 MB): huge.png");
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn a_refused_send_keeps_every_pasted_image() {
    let (mut window, backend) = about_to_paste(Vec::new());
    window.event(screenshot());
    window.event(screenshot());
    window.run();
    *backend.refuses.lock().unwrap() = true;
    window.get_by_label("Send").click();
    window.run();
    let asked = backend.requests();
    let paths: Vec<_> = asked
        .iter()
        .filter_map(|request| request.split_once(": file ")?.1.rsplit_once(" captioned "))
        .map(|(path, _)| std::path::PathBuf::from(path))
        .collect();
    assert_eq!(paths.len(), 2);
    assert!(paths.iter().all(|path| path.exists()), "{paths:?}");
}

// Mentions

/// A window on María's chat, made a group with these members.
fn mentioning() -> (Window, Scripted) {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    let mut group = both_networks().swap_remove(0);
    group.members = [("@ana", "Ana Example"), ("@bo", "Bo Sample")]
        .into_iter()
        .map(|(id, name)| Member {
            id: ContactId::new(id),
            name: name.into(),
            phone: (id == "@bo").then(|| "34600000002".into()),
        })
        .collect();
    backend.emit(&mut window, DomainEvent::ConversationUpdated(group));
    (window, backend)
}

fn offered(window: &Window) -> Vec<&'static str> {
    ["Ana Example", "Bo Sample"]
        .into_iter()
        .filter(|name| window.query_by_label(&format!("Mention {name}")).is_some())
        .collect()
}

fn press_key(window: &mut Window, key: Key) {
    window.key_press(key);
    window.run();
}

fn requests(backend: &Scripted) -> Vec<String> {
    backend.requests.lock().unwrap().clone()
}

#[test]
fn an_at_lists_the_members_and_enter_names_the_marked_one() {
    let (mut window, backend) = mentioning();
    write(&mut window, "Hi @");
    assert_eq!(offered(&window), ["Ana Example", "Bo Sample"]);
    press_key(&mut window, Key::ArrowDown);
    press_key(&mut window, Key::Enter);
    assert_eq!(written(&window), "Hi @Bo Sample ");
    assert_eq!(offered(&window), [""; 0]);
    // It was not sent by the Enter that chose.
    assert!(backend.sent().is_empty());
    press_key(&mut window, Key::Enter);
    assert_eq!(backend.sent(), [text("1", "Hi @Bo Sample")]);
    assert_eq!(
        requests(&backend),
        [r#"1: "Hi @Bo Sample" names @Bo Sample @bo"#]
    );
}

#[test]
fn members_are_filtered_and_chosen_with_tab_or_the_mouse() {
    let (mut window, _) = mentioning();
    write(&mut window, "@600");
    assert_eq!(offered(&window), ["Bo Sample"]);
    press_key(&mut window, Key::Tab);
    assert_eq!(written(&window), "@Bo Sample ");
    window.get_by_label("Message").type_text("@an");
    window.run();
    window.get_by_label("Mention Ana Example").click();
    window.run();
    assert_eq!(written(&window), "@Bo Sample @Ana Example ");
    // The field goes on being written in.
    window.get_by_label("Message").type_text("!");
    window.run();
    assert_eq!(written(&window), "@Bo Sample @Ana Example !");
}

#[test]
fn escape_closes_the_list_and_the_at_stays_text() {
    let (mut window, backend) = mentioning();
    write(&mut window, "@an");
    press_key(&mut window, Key::Escape);
    assert_eq!(offered(&window), [""; 0]);
    press_key(&mut window, Key::Enter);
    assert_eq!(backend.sent(), [text("1", "@an")]);
    assert!(requests(&backend).is_empty());
}

#[test]
fn an_email_address_names_nobody() {
    let (mut window, backend) = mentioning();
    write(&mut window, "me@ana");
    assert_eq!(offered(&window), [""; 0]);
    press_key(&mut window, Key::Enter);
    assert_eq!(backend.sent(), [text("1", "me@ana")]);
    assert!(requests(&backend).is_empty());
}

#[test]
fn a_mention_whose_text_is_edited_is_not_sent() {
    let (mut window, backend) = mentioning();
    write(&mut window, "@an");
    press_key(&mut window, Key::Enter);
    press_key(&mut window, Key::Backspace);
    press_key(&mut window, Key::Backspace);
    press_key(&mut window, Key::Escape);
    press_key(&mut window, Key::Enter);
    assert_eq!(backend.sent(), [text("1", "@Ana Exampl")]);
    assert!(requests(&backend).is_empty());
}

#[test]
fn a_refused_text_is_sent_again_with_its_mentions() {
    let (mut window, backend) = mentioning();
    *backend.refuses.lock().unwrap() = true;
    write(&mut window, "@an");
    press_key(&mut window, Key::Enter);
    press_key(&mut window, Key::Enter);
    *backend.refuses.lock().unwrap() = false;
    press(&mut window, "Send again");
    let named = r#"1: "@Ana Example" names @Ana Example @ana"#;
    assert_eq!(requests(&backend), [named, named]);
}

// Downloading attachments

const EVERY_KIND: [(&str, AttachmentKind, &str); 7] = [
    ("image", AttachmentKind::Image, "cat.png"),
    ("sticker", AttachmentKind::Sticker, "wave.webp"),
    ("video", AttachmentKind::Video, "a.mp4"),
    ("audio", AttachmentKind::Audio, "song.mp3"),
    ("voice", AttachmentKind::Voice(3), "voice.ogg"),
    ("document", AttachmentKind::File, "notes.pdf"),
    ("program", AttachmentKind::File, "setup.exe"),
];

/// A conversation with one attachment in each message.
fn with_every_kind() -> (Window, Scripted) {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    let mut history = messages("1", 1..8);
    for (message, (id, kind, name)) in history.iter_mut().zip(EVERY_KIND) {
        let still = (kind == AttachmentKind::Video).then_some("still");
        message.attachments = vec![file(id, kind, name, still)];
    }
    window.set_size(eframe::egui::vec2(900.0, 2000.0));
    window.run();
    backend.answer(&mut window, "1", None, history, None);
    (window, backend)
}

#[test]
fn every_attachment_offers_download() {
    let (window, _) = with_every_kind();
    for (_, _, name) in EVERY_KIND {
        window.get_by_label(&format!("Download {name}"));
    }
}

/// Makes the save dialog answer `chosen`, and records what it was asked.
fn choosing(window: &mut Window, chosen: Option<std::path::PathBuf>) -> Dialogs {
    let dialogs = Dialogs::default();
    let seen = dialogs.clone();
    window.state_mut().saves.saver = Arc::new(move |name, folder| {
        let asked = (name.to_owned(), folder.map(std::path::Path::to_owned));
        seen.lock().unwrap().push(asked);
        chosen.clone()
    });
    dialogs
}

type Dialogs = Arc<Mutex<Vec<(String, Option<std::path::PathBuf>)>>>;

fn until(window: &mut Window, what: &str, done: impl Fn(&Window) -> bool) {
    let started = std::time::Instant::now();
    while !done(window) {
        assert!(started.elapsed().as_secs() < 20, "never {what}");
        window.step();
    }
}

fn asked_for(backend: &Scripted, id: &str) -> usize {
    let request = format!("media {id}");
    backend.requests().iter().filter(|r| **r == request).count()
}

fn empty_scratch(name: &str) -> std::path::PathBuf {
    let directory = scratch(name);
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

fn files_in(directory: &std::path::Path) -> Vec<String> {
    let entries = std::fs::read_dir(directory).unwrap();
    let mut names: Vec<String> = entries
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn a_file_that_is_not_opened_is_saved_as_it_is_and_never_executable() {
    use std::os::unix::fs::PermissionsExt;
    let directory = empty_scratch("save-program");
    let target = directory.join("setup.exe");
    // Chosen over a program, once the dialog confirmed it.
    std::fs::write(&target, b"old").unwrap();
    std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755)).unwrap();
    let (mut window, backend) = with_every_kind();
    let opened = Opened::default();
    window.state_mut().files.opener = Arc::new(opened.clone());
    let dialogs = choosing(&mut window, Some(target.clone()));
    launch(&mut window, "Download setup.exe");
    until(&mut window, "asked", |_| {
        asked_for(&backend, "program") == 1
    });
    window.run();
    window.get_by_label_contains("Open setup.exe, File · 2 KB, downloading");
    assert_eq!(std::fs::read(&target).unwrap(), b"old");

    media(&mut window, &backend, "program", (*b"new bytes").into());
    until(&mut window, "saved", |_| {
        std::fs::read(&target).unwrap() == b"new bytes"
    });
    let mode = std::fs::metadata(&target).unwrap().permissions().mode();
    assert_eq!(mode & 0o111, 0);
    assert_eq!(files_in(&directory), ["setup.exe"]);
    assert_eq!(dialogs.lock().unwrap()[0].0, "setup.exe");
    assert!(opened.0.lock().unwrap().is_empty());
}

#[test]
fn cancelling_downloads_nothing() {
    let (mut window, backend) = with_every_kind();
    let dialogs = choosing(&mut window, None);
    launch(&mut window, "Download notes.pdf");
    until(&mut window, "asked", |_| dialogs.lock().unwrap().len() == 1);
    // The next click is only taken once the answer is in.
    until(&mut window, "settled", |window| {
        !window.state().saves.busy(&AttachmentId::new("document"))
    });
    assert_eq!(asked_for(&backend, "document"), 0);
}

#[test]
fn a_download_that_fails_says_so_and_leaves_no_partial_file() {
    let directory = empty_scratch("save-failure");
    // A folder in the way: the bytes are written and cannot take the name.
    let target = directory.join("song.mp3");
    std::fs::create_dir(&target).unwrap();
    let (mut window, backend) = with_every_kind();
    choosing(&mut window, Some(target));
    let failed = |window: &Window| {
        let label = "Play audio song.mp3, Audio · 2 KB, download failed";
        window.query_by_label(label).is_some()
    };
    launch(&mut window, "Download song.mp3");
    until(&mut window, "asked", |_| asked_for(&backend, "audio") == 1);
    media(&mut window, &backend, "audio", (*b"song").into());
    until(&mut window, "failed", failed);
    assert_eq!(files_in(&directory), ["song.mp3"]);

    // Asked again, the backend cannot bring it.
    launch(&mut window, "Download song.mp3");
    until(&mut window, "asked again", |_| {
        asked_for(&backend, "audio") == 2
    });
    backend.emit(
        &mut window,
        DomainEvent::MediaFailed {
            attachment: AttachmentId::new("audio"),
            error: BackendError::Unavailable("offline".into()),
        },
    );
    until(&mut window, "failed again", failed);
}

#[test]
fn the_dialog_starts_in_the_last_folder_used_even_after_a_restart() {
    let directory = empty_scratch("save-folder");
    let kept = directory.join("config").join("save-folder");
    let (mut window, backend) = with_every_kind();
    window.state_mut().saves = crate::save::Saves::load(Some(kept.clone()));
    let dialogs = choosing(&mut window, Some(directory.join("notes.pdf")));
    launch(&mut window, "Download notes.pdf");
    until(&mut window, "asked", |_| {
        asked_for(&backend, "document") == 1
    });
    assert_eq!(dialogs.lock().unwrap()[0].1, None);

    window.state_mut().saves = crate::save::Saves::load(Some(kept));
    let dialogs = choosing(&mut window, None);
    launch(&mut window, "Download cat.png");
    until(&mut window, "asked", |_| dialogs.lock().unwrap().len() == 1);
    assert_eq!(dialogs.lock().unwrap()[0].1, Some(directory));
}

#[test]
fn a_download_does_not_replace_another_still_on_its_way() {
    let directory = empty_scratch("save-collision");
    let target = directory.join("same.bin");
    let (mut window, backend) = with_every_kind();
    let dialogs = choosing(&mut window, Some(target.clone()));
    let first = AttachmentId::new("document");
    let second = AttachmentId::new("program");
    launch(&mut window, "Download notes.pdf");
    until(&mut window, "asked", |_| {
        asked_for(&backend, "document") == 1
    });
    launch(&mut window, "Download setup.exe");
    until(&mut window, "refused", |window| {
        window.state().saves.status(&second) == Some(crate::save::Status::Failed)
    });
    assert_eq!(dialogs.lock().unwrap().len(), 2);
    assert_eq!(asked_for(&backend, "program"), 0);
    media(&mut window, &backend, "document", (*b"first").into());
    until(&mut window, "saved", |window| {
        !window.state().saves.busy(&first)
    });
    assert_eq!(std::fs::read(&target).unwrap(), b"first");
    assert_eq!(files_in(&directory), ["same.bin"]);
}

#[test]
fn replacing_a_private_file_keeps_it_private() {
    use std::os::unix::fs::PermissionsExt;
    let directory = empty_scratch("save-private");
    let target = directory.join("notes.pdf");
    std::fs::write(&target, b"old").unwrap();
    std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o700)).unwrap();
    let (mut window, backend) = with_every_kind();
    choosing(&mut window, Some(target.clone()));
    launch(&mut window, "Download notes.pdf");
    until(&mut window, "asked", |_| {
        asked_for(&backend, "document") == 1
    });
    media(&mut window, &backend, "document", (*b"new").into());
    until(&mut window, "saved", |_| {
        std::fs::read(&target).unwrap() == b"new"
    });
    let mode = std::fs::metadata(&target).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}

// The list, the search and the header of the sidebar

/// The font and colour `text` was painted with in the last frame.
fn painted(window: &Window, text: &str) -> Option<TextFormat> {
    fn find(shape: &Shape, text: &str) -> Option<TextFormat> {
        match shape {
            Shape::Vec(shapes) => shapes.iter().find_map(|shape| find(shape, text)),
            Shape::Text(shape) if shape.galley.job.text == text => {
                let section = shape.galley.job.sections.first();
                section.map(|section| section.format.clone())
            }
            _ => None,
        }
    }
    let mut shapes = window.output().shapes.iter();
    shapes.find_map(|clipped| find(&clipped.shape, text))
}

/// Whether the name, time and preview of the only row stand out.
fn stands_out(conversation: Conversation) -> [bool; 3] {
    let name = conversation.name.clone();
    let sent_at = conversation.last_message.as_ref().unwrap().sent_at;
    let (window, _) = window(vec![conversation]);
    let format = |text: &str| painted(&window, text).unwrap();
    let time = format(&time::short(sent_at, &jiff::Zoned::now()));
    [
        format(&name).font_id == theme::bold(14.5),
        time.color == theme::DARK.accent && time.font_id == theme::bold(12.0),
        format("Synthetic message").color == theme::DARK.text,
    ]
}

#[test]
fn unread_chats_stand_out_unless_muted() {
    let chat = |unread| conversation(1, Network::WhatsApp, "Ada", unread);
    assert_eq!(stands_out(chat(0)), [false; 3]);
    assert_eq!(stands_out(chat(2)), [true; 3]);
    let marked = Conversation {
        marked_unread: true,
        ..chat(0)
    };
    assert_eq!(stands_out(marked), [true; 3]);
    let muted = Conversation {
        muted: true,
        ..chat(2)
    };
    assert_eq!(stands_out(muted), [false; 3]);
}

#[test]
fn a_muted_and_pinned_row_says_both() {
    let muted = Conversation {
        muted: true,
        ..conversation(1, Network::WhatsApp, "Ada", 2)
    };
    let (mut window, _) = window(vec![muted]);
    row_menu(&mut window, "Ada", "Pin");
    assert_eq!(rows(&window), ["Ada, WhatsApp, 2 unread, muted, pinned"]);
}

#[test]
fn the_connection_is_mentioned_only_when_something_is_wrong() {
    let (mut window, backend) = scripted();
    let banners = [
        (ConnectionState::Connecting, "Connecting…"),
        (
            ConnectionState::Disconnected,
            "Can't reach the backend. Retrying…",
        ),
        (ConnectionState::SignedOut, "Signed out"),
    ];
    let quiet = |window: &Window| {
        let mut texts = banners.iter().map(|(_, text)| *text).chain(["Connected"]);
        texts.all(|text| window.query_by_label(text).is_none())
    };
    assert!(quiet(&window));
    for (state, text) in banners {
        backend.emit(&mut window, DomainEvent::ConnectionChanged(state));
        window.get_by_label(text);
    }
    let connected = DomainEvent::ConnectionChanged(ConnectionState::Connected);
    backend.emit(&mut window, connected);
    assert!(quiet(&window));
}

const CONTROL: Modifiers = Modifiers {
    ctrl: true,
    command: true,
    ..Modifiers::NONE
};

fn search_is_focused(window: &Window) -> bool {
    let search = window.get_by_label("Search by name");
    search.accesskit_node().is_focused()
}

#[test]
fn control_k_reaches_the_search_from_the_message_field_without_deleting() {
    let (mut window, _) = scripted();
    open(&mut window, MARIA);
    write(&mut window, "hello world");
    // At the start, where Ctrl+K in a text field deletes the line.
    window.key_press(Key::Home);
    window.run();
    window.key_press_modifiers(CONTROL, Key::K);
    window.run();
    assert_eq!(written(&window), "hello world");
    assert!(search_is_focused(&window));
    window.event(Event::Text("rust".into()));
    window.run();
    assert_eq!(window.state().query, "rust");
}

#[test]
fn control_k_does_not_leave_a_dialog() {
    let (mut window, _) = scripted();
    press(&mut window, "New profile");
    write_into(&mut window, "Profile name", "Work");
    window.key_press_modifiers(CONTROL, Key::K);
    window.run();
    assert!(!search_is_focused(&window));
}

#[test]
fn escape_in_the_search_clears_it_and_does_nothing_else() {
    let (mut window, _) = talking();
    on_message(&mut window, "Message 1.", "Reply");
    write_into(&mut window, "Search by name", "maria");
    window.key_press(Key::Escape);
    window.run();
    assert_eq!(window.state().query, "");
    assert!(!search_is_focused(&window));
    window.get_by_label("Replying to Sam: Message 1.");
}

#[test]
fn the_search_shows_its_shortcut_while_empty_and_a_clear_button_otherwise() {
    let (mut window, _) = window(both_networks());
    assert!(painted(&window, "Search").is_some());
    window.get_by_label("Ctrl K");
    assert!(window.query_by_label("Clear search").is_none());

    write_into(&mut window, "Search by name", "maria");
    assert!(window.query_by_label("Ctrl K").is_none());
    press(&mut window, "Clear search");
    assert_eq!(window.state().query, "");
    assert_eq!(rows(&window).len(), both_networks().len());
    assert!(search_is_focused(&window));
    window.get_by_label("Ctrl K");
}

#[test]
fn profiles_are_edited_and_added_from_settings_too() {
    let directory = scratch("settings-profiles");
    let mut window = kept_in(&directory);
    window.set_size(vec2(900.0, 720.0));
    new_profile(&mut window, "Work", &["Telegram"]);
    press(&mut window, "Settings");
    window.get_by_label("Profiles");
    press(&mut window, "Edit Work");
    window.get_by_label("Edit profile");
    write_into(&mut window, "Profile name", " time");
    press(&mut window, "Save");
    window.get_by_label("Edit Work time");

    // The other one of that name is beside the chips.
    window
        .query_all_by_label("New profile")
        .find(|button| button.rect().left() > 360.0)
        .unwrap()
        .click();
    window.run();
    write_into(&mut window, "Profile name", "Home");
    press(&mut window, "Save");
    window.get_by_label("Edit Home");
    window.get_by_label_contains("Profile Home");
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn synthetic_groups_say_they_are_groups() {
    let (mut window, _) = window(SyntheticBackend::sample_conversations());
    open(&mut window, "Rust Study Group");
    window.get_by_label("Telegram · Group");
}

// Settings page

fn escape(window: &mut Window) {
    window.key_press(Key::Escape);
    window.run();
}

fn settings_are_open(window: &Window) -> bool {
    window.query_by_label("Privacy").is_some()
}

#[test]
fn settings_close_with_their_button_or_escape() {
    let (mut window, _) = talking();
    on_message(&mut window, "Message 1.", "Reply");
    press(&mut window, "Settings");
    press(&mut window, "Close settings");
    assert!(!settings_are_open(&window));

    press(&mut window, "Settings");
    escape(&mut window);
    assert!(!settings_are_open(&window));
    // That Esc did nothing else.
    window.get_by_label("Replying to Sam: Message 1.");
}

#[test]
fn escape_closes_what_is_open_over_the_settings_first() {
    let mut window = signed_in();
    press(&mut window, "Settings");
    window
        .get_by_role_and_label(Role::ComboBox, "Message sound")
        .click();
    window.run();
    window.get_by_label("System default");
    escape(&mut window);
    assert!(window.query_by_label("System default").is_none());
    assert!(settings_are_open(&window));

    ask_to_log_out(&mut window);
    window.get_by_label("Log out");
    escape(&mut window);
    assert!(window.query_by_label("Log out").is_none());
    assert!(settings_are_open(&window));

    // The one in Settings; the other is beside the chips.
    window
        .query_all_by_label("New profile")
        .find(|button| button.rect().left() > 360.0)
        .unwrap()
        .click();
    window.run();
    window.get_by_label("Profile name");
    escape(&mut window);
    assert!(window.query_by_label("Profile name").is_none());
    assert!(settings_are_open(&window));

    write_into(&mut window, "Search by name", "maria");
    escape(&mut window);
    assert_eq!(window.state().query, "");
    assert!(settings_are_open(&window));

    escape(&mut window);
    assert!(!settings_are_open(&window));
}

#[test]
fn settings_are_switches_in_a_centred_column() {
    let (mut window, _) = scripted();
    window.set_size(vec2(1600.0, 800.0));
    press(&mut window, "Settings");
    for label in [
        "Send read receipts",
        "Show when you are typing",
        "Desktop notifications",
        "Show message text",
        "Play sounds for group messages",
    ] {
        let row = window.get_by_role_and_label(Role::CheckBox, label).rect();
        assert!(row.width() <= 600.0, "{label}: {row:?}");
        // The middle of what is right of the sidebar.
        let middle = (340.0 + 1600.0) / 2.0;
        assert!((row.center().x - middle).abs() < 2.0, "{label}: {row:?}");
    }
    for name in ["Play message sound", "Play mention sound"] {
        window.get_by_role_and_label(Role::Button, name);
    }
    press(&mut window, "Desktop notifications");
    assert!(disabled(&window, "Show message text"));
}

// Profile editor

#[test]
fn searching_the_chats_of_a_profile_keeps_the_hidden_choices() {
    let directory = scratch("search-chats");
    let mut window = kept_in(&directory);
    press(&mut window, "New profile");
    write_into(&mut window, "Profile name", "Work");
    window.get_by_label("And these chats · 0 chosen");
    let check = |window: &mut Window, name: &str| {
        window.get_by_role_and_label(Role::CheckBox, name).click();
        window.run();
    };
    check(&mut window, "María Sample");
    write_into(&mut window, "Search chats", "rust");
    assert!(
        window
            .query_by_role_and_label(Role::CheckBox, "María Sample")
            .is_none()
    );
    check(&mut window, "Rust Study Group");
    window.get_by_label("And these chats · 2 chosen");

    // Esc in the search clears it and keeps the dialog.
    window.get_by_label("Search chats").focus();
    window.run();
    escape(&mut window);
    window.get_by_role_and_label(Role::CheckBox, "María Sample");
    window.get_by_label("And these chats · 2 chosen");

    press(&mut window, "Save");
    let mut names = listed(&window);
    names.sort();
    assert_eq!(names, ["María Sample", "Rust Study Group"]);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn the_profile_editor_fits_the_smallest_window() {
    let (mut window, _) = scripted();
    window.set_size(vec2(480.0, 320.0));
    window.run();
    press(&mut window, "New profile");
    for name in ["Cancel", "Save"] {
        let button = window.get_by_label(name).rect();
        assert!(button.bottom() <= 320.0, "{name}: {button:?}");
    }
}

// Empty and error states

const START: &str = "systemctl --user start unichat-backend";

#[test]
fn an_unreachable_backend_says_how_to_start_it() {
    let (mut window, _) = window(Vec::new());
    assert!(window.query_by_label(START).is_none());
    window.state_mut().own_backend = true;
    window.state_mut().connection = ConnectionState::Disconnected;
    window.run();
    window.get_by_label("Can't reach the backend. Retrying…");
    window.get_by_label("The backend is not running");
    window.get_by_label("UniChat reconnects by itself as soon as it answers. To start it:");
    window.get_by_label(START);
    assert!(window.query_by_label_contains("`").is_none());

    window.get_by_label("Copy command").click();
    window.step();
    let commands = &window.output().platform_output.commands;
    let copied = OutputCommand::CopyText(START.into());
    assert!(commands.contains(&copied), "{commands:?}");
}

#[test]
fn what_is_loaded_stays_while_the_backend_is_unreachable() {
    let (mut window, _) = talking();
    window.state_mut().connection = ConnectionState::Disconnected;
    window.run();
    window.get_by_label("Can't reach the backend. Retrying…");
    window.get_by_label_contains("Message 1.");
    assert!(
        window
            .query_by_label("The backend is not running")
            .is_none()
    );
}

#[test]
fn empty_and_failed_states_have_a_title_and_a_hint() {
    let (mut window, backend) = scripted();
    window.get_by_label("Select a conversation");
    window.get_by_label("Choose one from the list to read and answer it.");

    open(&mut window, MARIA);
    backend.answer(&mut window, "1", None, Vec::new(), None);
    window.get_by_label("No messages");
    window.get_by_label("Write the first one below.");

    open(&mut window, RUST);
    backend.emit(
        &mut window,
        DomainEvent::HistoryFailed {
            conversation_id: ConversationId::new("2"),
            before: None,
            error: BackendError::Unavailable("synthetic failure".into()),
        },
    );
    window.get_by_label("Could not load messages");
    window.get_by_label_contains("synthetic failure");
    window.get_by_label("Try again");

    write_into(&mut window, "Search by name", "nobody");
    window.get_by_label("No conversations match");
    window.get_by_label("Try another name.");
}

// Narrow windows

fn narrow_window() -> Window {
    let (mut window, _) = scripted();
    window.set_size(vec2(480.0, 600.0));
    window.run();
    window
}

fn shown(window: &Window, label: &str) -> bool {
    window.query_by_label(label).is_some()
}

#[test]
fn a_narrow_window_shows_one_pane_at_a_time() {
    let mut window = narrow_window();
    assert!(shown(&window, "Search by name"));
    assert!(!shown(&window, "Select a conversation"));
    assert!(!shown(&window, "Back to conversations"));
    let row = window.get_by_label(MARIA).rect();
    assert!(row.width() > 440.0, "{row:?}");

    open(&mut window, MARIA);
    assert!(!shown(&window, "Search by name"));
    write(&mut window, "half a draft");
    press(&mut window, "Back to conversations");
    assert!(!shown(&window, "Message"));
    assert_eq!(window.state().selected, None);
    open(&mut window, "María Sample");
    assert_eq!(written(&window), "half a draft");

    window.set_size(vec2(900.0, 600.0));
    window.run();
    assert!(shown(&window, "Search by name") && shown(&window, "Message"));
    assert!(!shown(&window, "Back to conversations"));
}

#[test]
fn a_narrow_window_goes_back_from_settings() {
    let mut window = narrow_window();
    press(&mut window, "Settings");
    assert!(settings_are_open(&window));
    assert!(!shown(&window, "Search by name"));
    press(&mut window, "Back to conversations");
    assert!(!settings_are_open(&window));
    assert!(shown(&window, "Search by name"));
}

#[test]
fn control_k_in_a_narrow_window_returns_to_the_search() {
    let mut window = narrow_window();
    open(&mut window, MARIA);
    write(&mut window, "hello");
    window.key_press(Key::Home);
    window.run();
    window.key_press_modifiers(CONTROL, Key::K);
    window.run();
    assert!(search_is_focused(&window));
    open(&mut window, "María Sample");
    assert_eq!(written(&window), "hello");
}

// Editing

/// The group's conversation, on Telegram, with two messages of others and one
/// of the owner.
fn editable() -> (Window, Scripted) {
    let (mut window, backend) = scripted();
    open(&mut window, RUST);
    backend.answer(&mut window, "2", None, messages("2", 1..4), None);
    (window, backend)
}

fn edit_own(window: &mut Window) {
    on_message(window, "Message 3.", "Edit");
}

fn press_escape(window: &mut Window) {
    window.key_press(Key::Escape);
    window.run();
}

fn enter(window: &mut Window) {
    window.key_press(Key::Enter);
    window.run();
}

fn type_more(window: &mut Window, text: &str) {
    window.get_by_label("Message").type_text(text);
    window.run();
}

fn is_editing(window: &Window) -> bool {
    window.query_by_label_contains("Editing:").is_some()
}

#[test]
fn only_ones_own_messages_offer_an_edit() {
    let (mut window, _) = editable();
    window.get_by_label_contains("Message 1.").click_secondary();
    window.run();
    window.get_by_label("Reply");
    assert!(window.query_by_label("Edit").is_none());
    press_escape(&mut window);

    window.get_by_label_contains("Message 1.").hover();
    window.run();
    assert!(window.query_by_label("Edit this message").is_none());
    window.get_by_label_contains("Message 3.").hover();
    window.run();
    press(&mut window, "Edit this message");
    window.get_by_label("Editing: Message 3.");
}

#[test]
fn whatsapp_offers_no_edit_of_an_old_message() {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    let mut recent = message("1", 6);
    recent.sent_at = Timestamp::from_millis(jiff::Timestamp::now().as_millisecond());
    let history = vec![message("1", 3), recent];
    backend.answer(&mut window, "1", None, history, None);
    window.get_by_label_contains("Message 3.").click_secondary();
    window.run();
    window.get_by_label("Reply");
    assert!(window.query_by_label("Edit").is_none());
    press_escape(&mut window);
    on_message(&mut window, "Message 6.", "Edit");
    window.get_by_label("Editing: Message 6.");
}

#[test]
fn an_edit_is_sent_with_enter_and_the_draft_comes_back() {
    let (mut window, backend) = editable();
    write(&mut window, "Half written");
    edit_own(&mut window);
    assert_eq!(written(&window), "Message 3.");
    window.get_by_label("Editing: Message 3.");
    // The writing goes on at the end of the text.
    type_more(&mut window, " Fixed");
    enter(&mut window);
    assert_eq!(backend.requests(), [r#"2: edit 2-3 to "Message 3. Fixed""#]);
    assert!(backend.sent().is_empty());
    assert!(!is_editing(&window));
    assert_eq!(written(&window), "Half written");
}

#[test]
fn escape_and_the_button_cancel_an_edit_and_restore_the_draft() {
    let (mut window, backend) = editable();
    write(&mut window, "Half written");
    edit_own(&mut window);
    type_more(&mut window, " Changed");
    press_escape(&mut window);
    assert!(!is_editing(&window));
    assert_eq!(written(&window), "Half written");
    // The field has the focus back.
    type_more(&mut window, " on");
    assert_eq!(written(&window), "Half written on");

    edit_own(&mut window);
    press(&mut window, "Cancel edit");
    assert!(!is_editing(&window));
    assert_eq!(written(&window), "Half written on");
    assert!(backend.requests().is_empty());
}

#[test]
fn an_edit_without_changes_or_emptied_sends_nothing() {
    let (mut window, backend) = editable();
    edit_own(&mut window);
    type_more(&mut window, "  ");
    enter(&mut window);
    assert!(!is_editing(&window));
    assert_eq!(written(&window), "");

    edit_own(&mut window);
    window.key_press_modifiers(Modifiers::COMMAND, Key::A);
    window.run();
    window.key_press(Key::Backspace);
    window.run();
    assert_eq!(written(&window), "");
    enter(&mut window);
    press(&mut window, "Send");
    assert!(is_editing(&window), "an emptied text is not an edit");
    assert!(backend.requests().is_empty() && backend.sent().is_empty());
}

#[test]
fn up_in_an_empty_field_edits_the_last_own_message() {
    let (mut window, backend) = scripted();
    open(&mut window, RUST);
    backend.answer(&mut window, "2", None, messages("2", 1..8), None);
    write(&mut window, "Something");
    window.key_press(Key::ArrowUp);
    window.run();
    assert!(!is_editing(&window));
    window.key_press_modifiers(Modifiers::COMMAND, Key::A);
    window.run();
    window.key_press(Key::Backspace);
    window.run();
    window.key_press(Key::ArrowUp);
    window.run();
    window.get_by_label("Editing: Message 6.");
    assert_eq!(written(&window), "Message 6.");
}

#[test]
fn a_failed_edit_keeps_the_text_to_send_again() {
    let (mut window, backend) = editable();
    *backend.refuses.lock().unwrap() = true;
    edit_own(&mut window);
    type_more(&mut window, " Fixed");
    enter(&mut window);
    window.get_by_label_contains("Edit not sent");
    window.get_by_label_contains("Message 3. Fixed");
    *backend.refuses.lock().unwrap() = false;
    press(&mut window, "Send again");
    let edit = r#"2: edit 2-3 to "Message 3. Fixed""#;
    assert_eq!(backend.requests(), [edit, edit]);
    assert!(window.query_by_label_contains("Edit not sent").is_none());
}

#[test]
fn an_edit_refused_later_is_reported_and_the_original_stays() {
    let (mut window, backend) = editable();
    backend.emit(
        &mut window,
        DomainEvent::EditFailed {
            conversation_id: ConversationId::new("2"),
            message: MessageId::new("2-3"),
            body: "Too late".into(),
            mentions: Vec::new(),
            error: BackendError::Rejected("the message is too old to be edited".into()),
        },
    );
    window.get_by_label_contains("too old to be edited): Too late");
    window.get_by_label_contains("You: Message 3.");
    press(&mut window, "Discard");
    assert!(window.query_by_label_contains("Too late").is_none());
    assert!(backend.requests().is_empty());
}

#[test]
fn an_edit_keeps_the_people_the_message_names() {
    let (mut window, backend) = scripted();
    open(&mut window, RUST);
    let mut named = message("2", 3);
    named.body = "Hi @Ana".into();
    named.spans = vec![
        Span {
            text: "Hi ".into(),
            ..Span::default()
        },
        Span {
            text: "Ana".into(),
            link: Some("https://matrix.to/#/@ana:synthetic.test".into()),
            ..Span::default()
        },
    ];
    backend.answer(&mut window, "2", None, vec![named], None);
    on_message(&mut window, "Hi", "Edit");
    type_more(&mut window, "!");
    enter(&mut window);
    assert_eq!(
        backend.requests(),
        [r#"2: edit 2-3 to "Hi @Ana!" names @Ana @ana:synthetic.test"#]
    );
}

#[test]
fn a_reply_waits_out_an_edit_and_a_new_one_ends_it() {
    let (mut window, backend) = editable();
    on_message(&mut window, "Message 1.", "Reply");
    write(&mut window, "Sure");
    edit_own(&mut window);
    assert!(window.query_by_label_contains("Replying to").is_none());
    press_escape(&mut window);
    window.get_by_label("Replying to Sam: Message 1.");

    edit_own(&mut window);
    on_message(&mut window, "Message 2.", "Reply");
    assert!(!is_editing(&window));
    assert_eq!(written(&window), "Sure");
    enter(&mut window);
    assert_eq!(backend.requests(), ["2: Sure answering 2-2"]);
}

#[test]
fn deleting_the_message_being_edited_ends_the_edit() {
    let (mut window, backend) = editable();
    write(&mut window, "Half written");
    edit_own(&mut window);
    let removal = Change {
        id: MessageId::new("r"),
        target: MessageId::new("2-3"),
        sender: ContactId::new("sam"),
        sent_at: Timestamp::from_millis(0),
        kind: ChangeKind::Removal,
    };
    backend.emit(
        &mut window,
        DomainEvent::MessageChanged {
            conversation_id: ConversationId::new("2"),
            change: removal,
        },
    );
    assert!(!is_editing(&window));
    assert_eq!(written(&window), "Half written");
}

#[test]
fn the_synthetic_window_edits_a_message_in_place() {
    let (mut window, calls) = window(SyntheticBackend::sample_conversations());
    open(&mut window, "Rust Study Group, Telegram");
    write(&mut window, "Helo");
    enter(&mut window);
    window.key_press(Key::ArrowUp);
    window.run();
    window.get_by_label("Editing: Helo");
    type_more(&mut window, " there");
    enter(&mut window);
    window.get_by_label_contains("You: Helo there, edited");
    assert!(window.query_by_label_contains("You: Helo,").is_none());
    assert!(calls.lock().unwrap().contains(&"edit_text"));
}

#[test]
fn a_deletion_elsewhere_ends_that_edit_without_taking_the_focus() {
    let (mut window, backend) = editable();
    write(&mut window, "Half written");
    edit_own(&mut window);
    open(&mut window, MARIA);
    window.get_by_role(Role::TextInput).focus();
    window.run();
    let removal = Change {
        id: MessageId::new("r"),
        target: MessageId::new("2-3"),
        sender: ContactId::new("sam"),
        sent_at: Timestamp::from_millis(0),
        kind: ChangeKind::Removal,
    };
    backend.emit(
        &mut window,
        DomainEvent::MessageChanged {
            conversation_id: ConversationId::new("2"),
            change: removal,
        },
    );
    assert!(window.get_by_role(Role::TextInput).is_focused());
    open(&mut window, RUST);
    assert!(!is_editing(&window));
    assert_eq!(written(&window), "Half written");
}

#[test]
fn enter_on_an_unchanged_edit_ending_in_a_typed_name_closes_it() {
    let (mut window, backend) = scripted();
    let mut group = both_networks().swap_remove(1);
    group.is_group = true;
    group.members = vec![Member {
        id: ContactId::new("@ana"),
        name: "Ana Example".into(),
        phone: None,
    }]
    .into();
    backend.emit(&mut window, DomainEvent::ConversationUpdated(group));
    open(&mut window, RUST);
    let mut last = message("2", 3);
    last.body = "ask @Ana".into();
    backend.answer(&mut window, "2", None, vec![last], None);
    on_message(&mut window, "ask @Ana", "Edit");
    enter(&mut window);
    assert!(!is_editing(&window));
    assert!(backend.requests().is_empty());

    // Once the text changes, the list offers the members again.
    on_message(&mut window, "ask @Ana", "Edit");
    type_more(&mut window, " E");
    window.get_by_label("Mention Ana Example");
}

#[test]
fn a_failure_elsewhere_keeps_the_quote_being_answered() {
    let (mut window, backend) = talking();
    on_message(&mut window, "Message 1.", "Reply");
    open(&mut window, RUST);
    let refusal = Change {
        id: MessageId::new("status"),
        target: MessageId::new("a-reaction"),
        sender: ContactId::new("bot"),
        sent_at: Timestamp::from_millis(0),
        kind: ChangeKind::Refusal,
    };
    backend.emit(
        &mut window,
        DomainEvent::MessageChanged {
            conversation_id: ConversationId::new("1"),
            change: refusal,
        },
    );
    backend.emit(
        &mut window,
        DomainEvent::MessagesMissed(ConversationId::new("3")),
    );
    open(&mut window, MARIA);
    // The newest page may not hold the original any more.
    backend.answer(&mut window, "1", None, messages("1", 5..6), None);
    window.get_by_label("Replying to Sam: Message 1.");
}

/// Message 1 of a conversation, sharing a place.
fn shared(location: Location) -> Message {
    let mut message = message("1", 1);
    message.body = String::new();
    message.is_text = false;
    message.location = Some(location);
    message
}

fn cafe() -> Location {
    Location {
        position: Position::new(40.4168, -3.7038),
        name: "Synthetic Café".into(),
        address: "1 Example Street".into(),
        ..Location::default()
    }
}

fn showing(message: Message) -> (Window, Scripted) {
    let (mut window, backend) = scripted();
    open(&mut window, MARIA);
    backend.answer(&mut window, "1", None, vec![message], None);
    (window, backend)
}

#[test]
fn a_location_is_a_card_that_opens_the_map() {
    let (mut window, _) = showing(shared(cafe()));
    window.get_by_label_contains("Sam: Location: Synthetic Café");
    assert!(window.query_by_label_contains("40.41").is_none());
    let urls = opened_urls(
        &mut window,
        "Open location in map: Synthetic Café, 1 Example Street",
    );
    assert_eq!(
        urls,
        ["https://www.openstreetmap.org/?mlat=40.416800&mlon=-3.703800#map=16/40.416800/-3.703800"]
    );
}

#[test]
fn a_location_without_a_name_or_a_position_is_still_readable() {
    let bare = Location {
        position: Position::new(40.4168, -3.7038),
        ..Location::default()
    };
    let (window, _) = showing(shared(bare));
    window.get_by_label("Open location in map: Location");

    let (window, _) = showing(shared(Location::default()));
    window.get_by_label("Location, position not available");
    assert!(window.query_by_label_contains("Open location").is_none());

    let live = Location {
        live: true,
        position: Position::new(40.4168, -3.7038),
        ..Location::default()
    };
    let mut message = shared(live);
    message.body = "On my way".into();
    let (window, _) = showing(message);
    window.get_by_label("Open location in map: Live location, last position received");
    window.get_by_label_contains("Sam: On my way");
}

#[test]
fn a_locations_map_picture_comes_from_the_backend() {
    let mut location = cafe();
    location.preview = Some(AttachmentId::new("mxc://synthetic.test/map"));
    let (mut window, backend) = showing(shared(location));
    window.run();
    let asked = backend.requests.lock().unwrap().clone();
    assert_eq!(asked, ["media mxc://synthetic.test/map"]);
}

#[test]
fn answering_a_location_says_that_it_is_one() {
    let (mut window, _) = showing(shared(cafe()));
    on_message(&mut window, "Location: Synthetic Café", "Reply");
    window.get_by_label("Replying to Sam: Location: Synthetic Café");
}

fn previewed(body: &str, address: &str) -> Message {
    let mut message = message("1", 1);
    message.body = body.into();
    message.link_preview = Some(LinkPreview {
        address: address.into(),
        title: "Synthetic notes".into(),
        description: "What was said on the day".into(),
        image: Some(AttachmentId::new("mxc://preview")),
    });
    message
}

#[test]
fn a_link_with_preview_data_shows_a_card_that_opens_it() {
    let link = "https://example.test/notes";
    let (mut window, backend) = showing(previewed(&format!("See {link}"), link));
    let card = "Link preview: Synthetic notes, What was said on the day, example.test";
    assert_eq!(backend.requests(), ["media mxc://preview"]);
    let text = window.get_by_label_contains("Sam: See").rect();
    assert!(window.get_by_label(card).rect().top() >= text.bottom());

    media(&mut window, &backend, "mxc://preview", png_bytes(40, 30));
    assert_eq!(opened_urls(&mut window, card), [link]);
}

#[test]
fn a_message_without_preview_data_has_no_card() {
    let mut plain = previewed(
        "See https://example.test/notes",
        "https://example.test/notes",
    );
    plain.link_preview = None;
    let (window, backend) = showing(plain);
    assert!(window.query_by_label_contains("Link preview").is_none());
    assert!(backend.requests().is_empty());
}

#[test]
fn the_card_opens_the_link_of_the_text_however_the_network_read_it() {
    for (body, read, opened) in [
        // Rewritten by the network, as Telegram does.
        (
            "https://short.example.test/x",
            "https://example.test/watch",
            "https://short.example.test/x",
        ),
        // Several links: the one the preview is of.
        (
            "https://a.example.test and https://www.b.example.test/",
            "https://b.example.test",
            "https://www.b.example.test/",
        ),
        // No link in the text at all, as WhatsApp reads a bare domain.
        (
            "Look at example.test",
            "example.test",
            "https://example.test",
        ),
    ] {
        let (mut window, _) = showing(previewed(body, read));
        let card = window
            .get_by_label_contains("Link preview")
            .accesskit_node()
            .label()
            .unwrap();
        assert_eq!(opened_urls(&mut window, &card), [opened], "{body}");
    }
}

#[test]
fn no_card_leads_anywhere_but_to_the_web() {
    for read in [
        "javascript:alert(1)",
        "file:///etc/passwd",
        "not-in-the-text.example",
    ] {
        let (window, _) = showing(previewed("No link here", read));
        assert!(
            window.query_by_label_contains("Link preview").is_none(),
            "{read}"
        );
    }
}

#[test]
fn the_card_names_the_host_it_really_leads_to() {
    let link = "https://www.bank.example@evil.example.test/login";
    let (window, _) = showing(previewed(link, link));
    let card = window
        .get_by_label_contains("Link preview")
        .accesskit_node()
        .label()
        .unwrap();
    assert!(card.ends_with(", evil.example.test"), "{card}");
}

/// Every text painted in the last frame, and whether it was cut short.
fn painted_texts(window: &Window) -> Vec<(String, bool)> {
    use eframe::egui::epaint::Shape;
    fn walk(shape: &Shape, into: &mut Vec<(String, bool)>) {
        match shape {
            Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, into)),
            Shape::Text(text) => {
                let drawn = text.galley.rows.iter().map(|row| row.text()).collect();
                into.push((drawn, text.galley.elided));
            }
            _ => {}
        }
    }
    let mut found = Vec::new();
    for clipped in &window.output().shapes {
        walk(&clipped.shape, &mut found);
    }
    found
}

#[test]
fn a_long_host_keeps_its_end_on_the_card() {
    let padding = ["a".repeat(40), "a".repeat(40)].join(".");
    let link = format!("https://www.bank.example.com.{padding}.evil.test/login");
    let (window, _) = showing(previewed(&link, &link));
    let texts = painted_texts(&window);
    assert!(
        texts.iter().any(|(text, elided)| !elided
            && text.starts_with("www.bank")
            && text.ends_with(".evil.test")),
        "{texts:?}"
    );
}

#[test]
fn a_card_always_names_the_host() {
    for (body, read) in [
        ("See https:///evil.test/login", "https:///evil.test/login"),
        (r"See https://\evil.test/login", r"https://\evil.test/login"),
        ("See //evil.test/login", "//evil.test/login"),
        ("No link here", "https:////evil.test/login"),
        ("See /etc/passwd", "/etc/passwd"),
        ("Write to mailto:a@evil.test", "mailto:a@evil.test"),
    ] {
        let (window, _) = showing(previewed(body, read));
        if let Some(card) = window.query_by_label_contains("Link preview") {
            let label = card.accesskit_node().label().unwrap();
            assert!(label.ends_with(", evil.test"), "{read}: {label}");
        }
    }
}

#[test]
fn a_bare_domain_preview_opens_that_domain_beside_another_link() {
    let body = "Look at example.test, sources at https://other.example.test/x";
    let (mut window, _) = showing(previewed(body, "example.test"));
    assert_eq!(
        opened_urls(&mut window, "Link preview"),
        ["https://example.test"]
    );
}

#[test]
fn a_bare_domain_may_name_a_port() {
    let (mut window, _) = showing(previewed("At example.test:8080/x", "example.test:8080/x"));
    assert_eq!(
        opened_urls(&mut window, "Link preview"),
        ["https://example.test:8080/x"]
    );
}

#[test]
fn a_lookalike_host_is_spelt_out_on_the_card() {
    let link = "https://b\u{430}nk.example/";
    let (window, _) = showing(previewed(link, link));
    let card = window.get_by_label_contains("Link preview");
    let label = card.accesskit_node().label().unwrap();
    assert!(label.ends_with(", xn--bnk-6cd.example"), "{label}");
}

#[test]
fn an_impossibly_long_host_gets_no_card() {
    let link = format!("https://{}evil.test/x", "a.".repeat(130));
    let (window, _) = showing(previewed(&link, &link));
    assert!(window.query_by_label_contains("Link preview").is_none());
}
