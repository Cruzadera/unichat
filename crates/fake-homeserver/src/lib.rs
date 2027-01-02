//! A fake Matrix homeserver on a loopback port. It speaks the part of the
//! client API that the adapter uses, with invented credentials and events.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{Arc, Mutex, mpsc},
};

mod provisioning;

pub use provisioning::{PAIRING_CODE, PHONE_CODE, TWO_STEP_PASSWORD};

use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use serde_json::{Value, json};
use tokio::sync::Notify;

pub const USER_NAME: &str = "owner";
pub const USER: &str = "@owner:synthetic.test";
pub const PASSWORD: &str = "synthetic-password";
pub const TOKEN: &str = "synthetic-token";

/// The member events and the message events of a room, oldest first.
type History = (Vec<Value>, Vec<Value>);

#[derive(Default)]
struct Shared {
    /// What `/versions` answers instead of the default; `Some(None)` is a
    /// backend that is not running.
    versions: Mutex<Option<Option<Value>>>,
    /// Accepted instead of [`PASSWORD`].
    password: Mutex<Option<String>>,
    media: Mutex<HashMap<String, Vec<u8>>>,
    upload_limit: Mutex<Option<u64>>,
    uploads: Mutex<Vec<(String, String, usize)>>,
    first_sync: Mutex<Option<Value>>,
    syncs: Mutex<VecDeque<(u16, Value)>>,
    sync_queued: Notify,
    sync_queries: Mutex<Vec<HashMap<String, String>>>,
    logins: Mutex<Vec<Value>>,
    logouts: Mutex<u32>,
    sent: Mutex<Vec<(String, String, Value)>>,
    /// The events that can be asked for one by one, by room and id.
    events: Mutex<HashMap<(String, String), Value>>,
    refuse_sends: Mutex<bool>,
    hold_sends: Mutex<bool>,
    hold_logouts: Mutex<bool>,
    marks: Mutex<Vec<(String, String, Value)>>,
    abandoned_polls: Mutex<Option<mpsc::Sender<()>>>,
    histories: Mutex<HashMap<String, History>>,
    message_answers: Mutex<HashMap<String, VecDeque<(u16, Value)>>>,
    message_queries: Mutex<Vec<(String, HashMap<String, String>)>>,
    held_messages: Mutex<HashSet<String>>,
    messages_released: Notify,
    abandoned_messages: Mutex<Option<mpsc::Sender<()>>>,
    provisioning: provisioning::State,
}

pub struct Homeserver {
    shared: Arc<Shared>,
    pub url: String,
    _runtime: tokio::runtime::Runtime,
}

impl Homeserver {
    /// Listens on any free loopback port.
    pub fn start() -> Self {
        Self::start_on(0).expect("a free loopback port")
    }

    pub fn start_on(port: u16) -> std::io::Result<Self> {
        let shared = Arc::new(Shared::default());
        let routes = Router::new()
            .route("/_matrix/client/versions", get(versions))
            .route("/_matrix/client/v3/login", post(login))
            .route("/_matrix/client/v3/logout", post(logout))
            .route("/_matrix/client/v3/sync", get(sync))
            .route("/_matrix/client/v3/rooms/{room}/messages", get(messages))
            .route("/_matrix/client/v3/rooms/{room}/event/{event}", get(event))
            .route(
                "/_matrix/client/v3/rooms/{room}/send/{kind}/{txn}",
                put(send),
            )
            .route(
                "/_matrix/client/v3/rooms/{room}/read_markers",
                post(read_markers),
            )
            .route(
                "/_matrix/client/v3/user/{user}/rooms/{room}/account_data/{kind}",
                put(account_data),
            )
            .route("/_matrix/client/v3/rooms/{room}/typing/{user}", put(typing))
            .route(
                "/_matrix/client/v3/rooms/{room}/redact/{event}/{txn}",
                put(redact),
            )
            .route(
                "/_matrix/client/v1/media/download/{server}/{media}",
                get(media),
            )
            .route("/_matrix/client/v1/media/config", get(media_config))
            .route(
                "/_matrix/media/v3/upload",
                post(upload).layer(DefaultBodyLimit::disable()),
            )
            .merge(provisioning::routes())
            .with_state(shared.clone());
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let listener = runtime.block_on(tokio::net::TcpListener::bind(("127.0.0.1", port)))?;
        let url = format!("http://{}", listener.local_addr().unwrap());
        runtime.spawn(async move { axum::serve(listener, routes).await });
        Ok(Self {
            shared,
            url,
            _runtime: runtime,
        })
    }

    /// What the server says of itself, or `None` to answer neither that nor
    /// syncs, as a backend that is not running.
    pub fn set_versions(&self, response: Option<Value>) {
        *self.shared.versions.lock().unwrap() = Some(response);
    }

    /// The password that logs in from now on.
    pub fn set_password(&self, password: &str) {
        *self.shared.password.lock().unwrap() = Some(password.into());
    }

    /// Answers every sync that starts from the beginning.
    pub fn set_first_sync(&self, response: Value) {
        *self.shared.first_sync.lock().unwrap() = Some(response);
    }

    /// Answers the next sync. Without a queued answer a sync stays open, as a
    /// long poll with nothing to report does.
    pub fn queue_sync(&self, response: Value) {
        self.queue_sync_status(200, response);
    }

    pub fn queue_sync_status(&self, status: u16, response: Value) {
        self.shared
            .syncs
            .lock()
            .unwrap()
            .push_back((status, response));
        self.shared.sync_queued.notify_one();
    }

    /// What `/messages` of `room` pages through: `events` oldest first, with
    /// `members` as the state of every answer.
    pub fn set_history(&self, room: &str, members: Vec<Value>, events: Vec<Value>) {
        self.shared
            .histories
            .lock()
            .unwrap()
            .insert(room.into(), (members, events));
    }

    /// Answers the next `/messages` of `room` with exactly this.
    pub fn queue_messages(&self, room: &str, status: u16, response: Value) {
        self.shared
            .message_answers
            .lock()
            .unwrap()
            .entry(room.into())
            .or_default()
            .push_back((status, response));
    }

    /// Leaves every `/messages` of `room` open until released.
    pub fn hold_messages(&self, room: &str) {
        self.shared
            .held_messages
            .lock()
            .unwrap()
            .insert(room.into());
    }

    pub fn release_messages(&self, room: &str) {
        self.shared.held_messages.lock().unwrap().remove(room);
        self.shared.messages_released.notify_waiters();
    }

    /// The room and query of every `/messages` request.
    pub fn message_queries(&self) -> Vec<(String, HashMap<String, String>)> {
        self.shared.message_queries.lock().unwrap().clone()
    }

    /// Signals when a client gives up on a held `/messages`.
    pub fn abandoned_messages(&self) -> mpsc::Receiver<()> {
        let (sender, receiver) = mpsc::channel();
        *self.shared.abandoned_messages.lock().unwrap() = Some(sender);
        receiver
    }

    /// Serves [`sample_sync`] and a history for each of its rooms.
    pub fn load_sample(&self, now: i64) {
        self.set_first_sync(sample_sync(now));
        for (room, members, events) in sample_history(now) {
            self.set_history(&room, members, events);
        }
    }

    pub fn sync_queries(&self) -> Vec<HashMap<String, String>> {
        self.shared.sync_queries.lock().unwrap().clone()
    }

    pub fn logins(&self) -> Vec<Value> {
        self.shared.logins.lock().unwrap().clone()
    }

    pub fn logouts(&self) -> u32 {
        *self.shared.logouts.lock().unwrap()
    }

    /// Room, transaction, and content of every accepted or refused send.
    /// The largest upload the server says it takes.
    pub fn set_upload_limit(&self, bytes: u64) {
        *self.shared.upload_limit.lock().unwrap() = Some(bytes);
    }

    /// The name, content type and size of everything uploaded.
    pub fn uploads(&self) -> Vec<(String, String, usize)> {
        self.shared.uploads.lock().unwrap().clone()
    }

    /// Serves `bytes` as `mxc://{server}/{media}`.
    pub fn set_media(&self, media: &str, bytes: Vec<u8>) {
        self.shared
            .media
            .lock()
            .unwrap()
            .insert(media.into(), bytes);
    }

    /// What the room answers when asked for the event by its id.
    pub fn set_event(&self, room: &str, event: Value) {
        let id = event["event_id"].as_str().unwrap_or_default().to_owned();
        let mut events = self.shared.events.lock().unwrap();
        events.insert((room.into(), id), event);
    }

    pub fn sent(&self) -> Vec<(String, String, Value)> {
        self.shared.sent.lock().unwrap().clone()
    }

    /// Room, `read_markers`, `typing` or the account data type, and content of
    /// every mark and typing notice the client made.
    pub fn marks(&self) -> Vec<(String, String, Value)> {
        self.shared.marks.lock().unwrap().clone()
    }

    pub fn refuse_sends(&self) {
        *self.shared.refuse_sends.lock().unwrap() = true;
    }

    /// Leaves every send without an answer.
    pub fn hold_sends(&self) {
        *self.shared.hold_sends.lock().unwrap() = true;
    }

    /// Leaves every logout without an answer.
    pub fn hold_logouts(&self) {
        *self.shared.hold_logouts.lock().unwrap() = true;
    }

    /// Signals when a client gives up on an open long poll.
    pub fn abandoned_polls(&self) -> mpsc::Receiver<()> {
        let (sender, receiver) = mpsc::channel();
        *self.shared.abandoned_polls.lock().unwrap() = Some(sender);
        receiver
    }
}

fn error(status: StatusCode, code: &str) -> Response {
    let body = json!({"errcode": code, "error": "Synthetic error"});
    (status, Json(body)).into_response()
}

fn authorized(headers: &HeaderMap) -> bool {
    headers
        .get("authorization")
        .is_some_and(|value| value.as_bytes() == format!("Bearer {TOKEN}").as_bytes())
}

/// The `/versions` of a `unichat-backend` of `version`.
pub fn backend_versions(version: &str) -> Value {
    json!({
        "versions": ["v1.11"],
        "unstable_features": {"com.tuimessenger.pinned": true},
        "com.tuimessenger.server": {"name": "unichat-backend", "version": version},
    })
}

async fn versions(State(shared): State<Arc<Shared>>) -> Response {
    let set = shared.versions.lock().unwrap().clone();
    match set.unwrap_or_else(|| Some(backend_versions("synthetic"))) {
        Some(response) => Json(response).into_response(),
        None => error(StatusCode::SERVICE_UNAVAILABLE, "M_UNKNOWN"),
    }
}

async fn login(State(shared): State<Arc<Shared>>, Json(request): Json<Value>) -> Response {
    let password = shared.password.lock().unwrap().clone();
    // `me` is the one user of `unichat-backend`.
    let accepted = request["type"] == "m.login.password"
        && [USER_NAME, "me"]
            .iter()
            .any(|user| request["identifier"] == json!({"type": "m.id.user", "user": user}))
        && request["password"] == password.as_deref().unwrap_or(PASSWORD);
    shared.logins.lock().unwrap().push(request);
    if !accepted {
        return error(StatusCode::FORBIDDEN, "M_FORBIDDEN");
    }
    Json(json!({"access_token": TOKEN, "device_id": "SYNTHDEVICE", "user_id": USER}))
        .into_response()
}

async fn logout(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Response {
    if !authorized(&headers) {
        return error(StatusCode::UNAUTHORIZED, "M_UNKNOWN_TOKEN");
    }
    if *shared.hold_logouts.lock().unwrap() {
        std::future::pending::<()>().await;
    }
    *shared.logouts.lock().unwrap() += 1;
    Json(json!({})).into_response()
}

/// Dropped with the request, so it fires when the client disconnects before
/// the answer.
struct Unanswered<'a>(Option<&'a Mutex<Option<mpsc::Sender<()>>>>);

impl Drop for Unanswered<'_> {
    fn drop(&mut self) {
        if let Some(signal) = self.0
            && let Some(sender) = &*signal.lock().unwrap()
        {
            let _ = sender.send(());
        }
    }
}

async fn sync(
    State(shared): State<Arc<Shared>>,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    if !authorized(&headers) {
        return error(StatusCode::UNAUTHORIZED, "M_UNKNOWN_TOKEN");
    }
    // A backend that is not running does not sync either.
    if matches!(*shared.versions.lock().unwrap(), Some(None)) {
        return error(StatusCode::SERVICE_UNAVAILABLE, "M_UNKNOWN");
    }
    let first = match query.get("since") {
        None => shared.first_sync.lock().unwrap().clone(),
        Some(_) => None,
    };
    shared.sync_queries.lock().unwrap().push(query);
    if let Some(first) = first {
        return Json(first).into_response();
    }
    let mut poll = Unanswered(Some(&shared.abandoned_polls));
    loop {
        let queued = shared.syncs.lock().unwrap().pop_front();
        if let Some((status, body)) = queued {
            poll.0 = None;
            return (StatusCode::from_u16(status).unwrap(), Json(body)).into_response();
        }
        shared.sync_queued.notified().await;
    }
}

async fn messages(
    State(shared): State<Arc<Shared>>,
    Path(room): Path<String>,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    if !authorized(&headers) {
        return error(StatusCode::UNAUTHORIZED, "M_UNKNOWN_TOKEN");
    }
    shared
        .message_queries
        .lock()
        .unwrap()
        .push((room.clone(), query.clone()));
    let mut held = Unanswered(Some(&shared.abandoned_messages));
    loop {
        let released = shared.messages_released.notified();
        tokio::pin!(released);
        // Registered before looking, so that no release is missed.
        released.as_mut().enable();
        if !shared.held_messages.lock().unwrap().contains(&room) {
            break;
        }
        released.await;
    }
    held.0 = None;
    let queued = shared
        .message_answers
        .lock()
        .unwrap()
        .get_mut(&room)
        .and_then(VecDeque::pop_front);
    if let Some((status, body)) = queued {
        return (StatusCode::from_u16(status).unwrap(), Json(body)).into_response();
    }
    Json(page(&shared, &room, &query)).into_response()
}

/// The `limit` events before the `from` token, newest first. A token is the
/// number of events before the page it asks for.
fn page(shared: &Shared, room: &str, query: &HashMap<String, String>) -> Value {
    let histories = shared.histories.lock().unwrap();
    let (members, events) = histories.get(room).cloned().unwrap_or_default();
    let number = |name: &str| query.get(name).and_then(|value| value.parse().ok());
    let end = number("from").unwrap_or(events.len()).min(events.len());
    let start = end.saturating_sub(number("limit").unwrap_or(10));
    let chunk: Vec<_> = events[start..end].iter().rev().collect();
    let mut answer = json!({"chunk": chunk, "state": members, "start": end.to_string()});
    if start > 0 {
        answer["end"] = json!(start.to_string());
    }
    answer
}

async fn event(
    State(shared): State<Arc<Shared>>,
    Path((room, id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    if !authorized(&headers) {
        return error(StatusCode::UNAUTHORIZED, "M_UNKNOWN_TOKEN");
    }
    match shared.events.lock().unwrap().get(&(room, id)) {
        Some(event) => Json(event.clone()).into_response(),
        None => error(StatusCode::NOT_FOUND, "M_NOT_FOUND"),
    }
}

async fn send(
    State(shared): State<Arc<Shared>>,
    Path((room, kind, txn)): Path<(String, String, String)>,
    headers: HeaderMap,
    Json(content): Json<Value>,
) -> Response {
    if !authorized(&headers) {
        return error(StatusCode::UNAUTHORIZED, "M_UNKNOWN_TOKEN");
    }
    // A reaction keeps its type beside its content, to be told apart.
    let content = match kind.as_str() {
        "m.room.message" => content,
        _ => json!({"type": kind, "content": content}),
    };
    shared.sent.lock().unwrap().push((room, txn, content));
    if *shared.hold_sends.lock().unwrap() {
        std::future::pending::<()>().await;
    }
    if *shared.refuse_sends.lock().unwrap() {
        return error(StatusCode::FORBIDDEN, "M_FORBIDDEN");
    }
    Json(json!({"event_id": "$sent"})).into_response()
}

async fn read_markers(
    State(shared): State<Arc<Shared>>,
    Path(room): Path<String>,
    headers: HeaderMap,
    Json(content): Json<Value>,
) -> Response {
    if !authorized(&headers) {
        return error(StatusCode::UNAUTHORIZED, "M_UNKNOWN_TOKEN");
    }
    let mark = (room, "read_markers".to_owned(), content);
    shared.marks.lock().unwrap().push(mark);
    Json(json!({})).into_response()
}

async fn account_data(
    State(shared): State<Arc<Shared>>,
    Path((_, room, kind)): Path<(String, String, String)>,
    headers: HeaderMap,
    Json(content): Json<Value>,
) -> Response {
    if !authorized(&headers) {
        return error(StatusCode::UNAUTHORIZED, "M_UNKNOWN_TOKEN");
    }
    shared.marks.lock().unwrap().push((room, kind, content));
    Json(json!({})).into_response()
}

async fn typing(
    State(shared): State<Arc<Shared>>,
    Path((room, _)): Path<(String, String)>,
    headers: HeaderMap,
    Json(content): Json<Value>,
) -> Response {
    if !authorized(&headers) {
        return error(StatusCode::UNAUTHORIZED, "M_UNKNOWN_TOKEN");
    }
    let notice = (room, "typing".to_owned(), content);
    shared.marks.lock().unwrap().push(notice);
    Json(json!({})).into_response()
}

async fn redact(
    State(shared): State<Arc<Shared>>,
    Path((room, event, txn)): Path<(String, String, String)>,
    headers: HeaderMap,
) -> Response {
    if !authorized(&headers) {
        return error(StatusCode::UNAUTHORIZED, "M_UNKNOWN_TOKEN");
    }
    let removal = json!({"redacts": event});
    shared.sent.lock().unwrap().push((room, txn, removal));
    if *shared.refuse_sends.lock().unwrap() {
        return error(StatusCode::FORBIDDEN, "M_FORBIDDEN");
    }
    Json(json!({"event_id": "$removed"})).into_response()
}

async fn media(
    State(shared): State<Arc<Shared>>,
    Path((server, media)): Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    if !authorized(&headers) {
        return error(StatusCode::UNAUTHORIZED, "M_UNKNOWN_TOKEN");
    }
    let found = shared
        .media
        .lock()
        .unwrap()
        .get(&format!("{server}/{media}"))
        .cloned();
    match found {
        Some(bytes) => bytes.into_response(),
        None => error(StatusCode::NOT_FOUND, "M_NOT_FOUND"),
    }
}

async fn media_config(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Response {
    if !authorized(&headers) {
        return error(StatusCode::UNAUTHORIZED, "M_UNKNOWN_TOKEN");
    }
    let limit = *shared.upload_limit.lock().unwrap();
    Json(limit.map_or_else(|| json!({}), |limit| json!({"m.upload.size": limit}))).into_response()
}

async fn upload(
    State(shared): State<Arc<Shared>>,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !authorized(&headers) {
        return error(StatusCode::UNAUTHORIZED, "M_UNKNOWN_TOKEN");
    }
    let name = query.get("filename").cloned().unwrap_or_default();
    let mime = headers
        .get("content-type")
        .and_then(|value| value.to_str().ok());
    let mut uploads = shared.uploads.lock().unwrap();
    uploads.push((name, mime.unwrap_or_default().into(), body.len()));
    let uri = format!("mxc://synthetic.test/upload{}", uploads.len());
    Json(json!({"content_uri": uri})).into_response()
}

/// Room, name, network, latest message, and how many minutes ago it came.
const SAMPLE: [(&str, &str, &str, &str, i64); 5] = [
    (
        "rust",
        "Rust Study Group",
        "telegram",
        "The borrow checker chapter is next",
        2,
    ),
    (
        "maria",
        "María Sample",
        "whatsapp",
        "See you at the station!",
        9,
    ),
    (
        "family",
        "Example Family",
        "whatsapp",
        "Who brings dessert on Sunday?",
        31,
    ),
    (
        "alex",
        "Alex Placeholder",
        "telegram",
        "I sent you the draft",
        64,
    ),
    (
        "other",
        "Unlabelled Room",
        "synthetic",
        "From an unidentified network",
        1_500,
    ),
];

fn sample_message(id: &str, sender: &str, at: i64, content: Value) -> Value {
    json!({"type": "m.room.message", "event_id": id, "sender": sender,
           "origin_server_ts": at, "content": content})
}

/// A first sync with invented conversations on both networks. `now` is in
/// milliseconds since the Unix epoch.
pub fn sample_sync(now: i64) -> Value {
    let joined: serde_json::Map<String, Value> = SAMPLE
        .into_iter()
        .map(|(id, name, protocol, body, minutes_ago)| {
            let state = |kind: &str, content: Value| json!({"type": kind, "state_key": "", "content": content});
            let last = sample_message(
                &format!("${id}"),
                &format!("@{id}:synthetic.test"),
                now - minutes_ago * 60_000,
                json!({"msgtype": "m.text", "body": body}),
            );
            let room = json!({
                "state": {"events": [
                    state("m.room.create", json!({})),
                    state("m.room.name", json!({"name": name})),
                    state("m.bridge", json!({"protocol": {"id": protocol}})),
                ]},
                "timeline": {"events": [last]},
            });
            (format!("!{id}:synthetic.test"), room)
        })
        .collect();
    json!({"next_batch": "sample", "rooms": {"join": joined}})
}

/// Each sample room with its members and 120 messages, ending with the one
/// [`sample_sync`] announces.
fn sample_history(now: i64) -> Vec<(String, Vec<Value>, Vec<Value>)> {
    const LINES: [&str; 5] = [
        "Are we still on for tomorrow?",
        "Yes, same place as usual.",
        "I will bring the notes.",
        "The page is at https://example.test/notes",
        "Sounds good.",
    ];
    SAMPLE
        .into_iter()
        .map(|(id, name, _, last, minutes_ago)| {
            let other = format!("@{id}:synthetic.test");
            let member = |user: &str, name: &str| {
                json!({"type": "m.room.member", "state_key": user,
                       "content": {"membership": "join", "displayname": name}})
            };
            let members = vec![member(&other, name), member(USER, "Synthetic owner")];
            let events = (0..120)
                .rev()
                .map(|age| {
                    let at = now - (minutes_ago + age * 47) * 60_000;
                    let sender = if age % 3 == 1 { USER } else { &other };
                    let (event_id, content) = match age {
                        0 => (format!("${id}"), json!({"msgtype": "m.text", "body": last})),
                        4 => (format!("${id}-4"), json!({
                            "msgtype": "m.text", "body": "Do not forget the tickets",
                            "format": "org.matrix.custom.html",
                            "formatted_body": "Do <b>not</b> forget the <a href=\"https://example.test/tickets\">tickets</a>",
                        })),
                        8 => (format!("${id}-8"), json!({
                            "msgtype": "m.image", "body": "photo.jpg",
                            "url": "mxc://synthetic.test/photo", "info": {"size": 2048},
                        })),
                        _ => (
                            format!("${id}-{age}"),
                            json!({"msgtype": "m.text", "body": LINES[age as usize % LINES.len()]}),
                        ),
                    };
                    sample_message(&event_id, sender, at, content)
                })
                .collect();
            (format!("!{id}:synthetic.test"), members, events)
        })
        .collect()
}
