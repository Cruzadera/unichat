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

pub(crate) const USER: &str = "@owner:synthetic.test";
pub(crate) const PASSWORD: &str = "synthetic-password";
pub(crate) const TOKEN: &str = "synthetic-token";

#[derive(Default)]
struct Shared {
    syncs: Mutex<VecDeque<(u16, Value)>>,
    sync_queued: Notify,
    sync_queries: Mutex<Vec<HashMap<String, String>>>,
    logins: Mutex<Vec<Value>>,
    logouts: Mutex<u32>,
    sent: Mutex<Vec<(String, String, Value)>>,
    refuse_sends: Mutex<bool>,
    hold_sends: Mutex<bool>,
    abandoned_polls: Mutex<Option<mpsc::Sender<()>>>,
}

pub(crate) struct Homeserver {
    shared: Arc<Shared>,
    pub(crate) url: String,
    _runtime: tokio::runtime::Runtime,
}

impl Homeserver {
    pub(crate) fn start() -> Self {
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
        let listener = runtime
            .block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
            .unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        runtime.spawn(async move { axum::serve(listener, routes).await });
        Self {
            shared,
            url,
            _runtime: runtime,
        }
    }

    /// Answers the next sync. Without a queued answer a sync stays open, as a
    /// long poll with nothing to report does.
    pub(crate) fn queue_sync(&self, response: Value) {
        self.queue_sync_status(200, response);
    }

    pub(crate) fn queue_sync_status(&self, status: u16, response: Value) {
        self.shared
            .syncs
            .lock()
            .unwrap()
            .push_back((status, response));
        self.shared.sync_queued.notify_one();
    }

    pub(crate) fn sync_queries(&self) -> Vec<HashMap<String, String>> {
        self.shared.sync_queries.lock().unwrap().clone()
    }

    pub(crate) fn logins(&self) -> Vec<Value> {
        self.shared.logins.lock().unwrap().clone()
    }

    pub(crate) fn logouts(&self) -> u32 {
        *self.shared.logouts.lock().unwrap()
    }

    /// Room, transaction, and content of every accepted or refused send.
    pub(crate) fn sent(&self) -> Vec<(String, String, Value)> {
        self.shared.sent.lock().unwrap().clone()
    }

    pub(crate) fn refuse_sends(&self) {
        *self.shared.refuse_sends.lock().unwrap() = true;
    }

    /// Leaves every send without an answer.
    pub(crate) fn hold_sends(&self) {
        *self.shared.hold_sends.lock().unwrap() = true;
    }

    /// Signals when a client gives up on an open long poll.
    pub(crate) fn abandoned_polls(&self) -> mpsc::Receiver<()> {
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
        && request["identifier"] == json!({"type": "m.id.user", "user": "owner"})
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
    shared.sync_queries.lock().unwrap().push(query);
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
