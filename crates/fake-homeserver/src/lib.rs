//! A fake Matrix homeserver on a loopback port. It speaks the part of the
//! client API that the adapter uses, with invented credentials and events.

use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, Mutex, mpsc},
};

use axum::{
    Json, Router,
    extract::{Path, Query, State},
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

#[derive(Default)]
struct Shared {
    first_sync: Mutex<Option<Value>>,
    syncs: Mutex<VecDeque<(u16, Value)>>,
    sync_queued: Notify,
    sync_queries: Mutex<Vec<HashMap<String, String>>>,
    logins: Mutex<Vec<Value>>,
    logouts: Mutex<u32>,
    sent: Mutex<Vec<(String, String, Value)>>,
    refuse_sends: Mutex<bool>,
    hold_sends: Mutex<bool>,
    hold_logouts: Mutex<bool>,
    abandoned_polls: Mutex<Option<mpsc::Sender<()>>>,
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
            .route("/_matrix/client/v3/login", post(login))
            .route("/_matrix/client/v3/logout", post(logout))
            .route("/_matrix/client/v3/sync", get(sync))
            .route(
                "/_matrix/client/v3/rooms/{room}/send/{kind}/{txn}",
                put(send),
            )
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
    pub fn sent(&self) -> Vec<(String, String, Value)> {
        self.shared.sent.lock().unwrap().clone()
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

async fn login(State(shared): State<Arc<Shared>>, Json(request): Json<Value>) -> Response {
    let accepted = request["type"] == "m.login.password"
        && request["identifier"] == json!({"type": "m.id.user", "user": USER_NAME})
        && request["password"] == PASSWORD;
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

/// Dropped with the request, so it fires when the client disconnects.
struct OpenPoll(Arc<Shared>, bool);

impl Drop for OpenPoll {
    fn drop(&mut self) {
        if !self.1
            && let Some(sender) = &*self.0.abandoned_polls.lock().unwrap()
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
    let first = match query.get("since") {
        None => shared.first_sync.lock().unwrap().clone(),
        Some(_) => None,
    };
    shared.sync_queries.lock().unwrap().push(query);
    if let Some(first) = first {
        return Json(first).into_response();
    }
    let mut poll = OpenPoll(shared.clone(), false);
    loop {
        let queued = shared.syncs.lock().unwrap().pop_front();
        if let Some((status, body)) = queued {
            poll.1 = true;
            return (StatusCode::from_u16(status).unwrap(), Json(body)).into_response();
        }
        shared.sync_queued.notified().await;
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
    assert_eq!(kind, "m.room.message");
    shared.sent.lock().unwrap().push((room, txn, content));
    if *shared.hold_sends.lock().unwrap() {
        std::future::pending::<()>().await;
    }
    if *shared.refuse_sends.lock().unwrap() {
        return error(StatusCode::FORBIDDEN, "M_FORBIDDEN");
    }
    Json(json!({"event_id": "$sent"})).into_response()
}

/// A first sync with invented conversations on both networks. `now` is in
/// milliseconds since the Unix epoch.
pub fn sample_sync(now: i64) -> Value {
    let rooms = [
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
    let joined: serde_json::Map<String, Value> = rooms
        .into_iter()
        .map(|(id, name, protocol, body, minutes_ago)| {
            let state = |kind: &str, content: Value| json!({"type": kind, "state_key": "", "content": content});
            let room = json!({
                "state": {"events": [
                    state("m.room.create", json!({})),
                    state("m.room.name", json!({"name": name})),
                    state("m.bridge", json!({"protocol": {"id": protocol}})),
                ]},
                "timeline": {"events": [{
                    "type": "m.room.message", "event_id": format!("${id}"),
                    "sender": format!("@{id}:synthetic.test"),
                    "origin_server_ts": now - minutes_ago * 60_000,
                    "content": {"msgtype": "m.text", "body": body},
                }]},
            });
            (format!("!{id}:synthetic.test"), room)
        })
        .collect();
    json!({"next_batch": "sample", "rooms": {"join": joined}})
}
