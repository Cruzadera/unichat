//! The few client API calls the adapter needs.

use std::{collections::BTreeMap, fmt, time::Duration};

use reqwest::{RequestBuilder, redirect};
use serde::{Deserialize, Deserializer, de::DeserializeOwned};
use serde_json::{Value, json};
use unichat_core::{BackendError, Secret};

use crate::session::{Homeserver, Session};

/// How long the server may hold a sync open when nothing happens.
const POLL: Duration = Duration::from_secs(30);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const VERSIONS_TIMEOUT: Duration = Duration::from_secs(5);
/// Longer, because the backend may fetch history from its network first.
const HISTORY_TIMEOUT: Duration = Duration::from_secs(60);
/// Longer, because the backend starts a network, or logs out on it, before it
/// answers.
const NETWORK_TIMEOUT: Duration = Duration::from_secs(5 * 60);
/// Longer than the 30 minutes the backend gives a whole login. A step is
/// answered when the network moves on, and an answer nobody waits for is lost.
const LOGIN_TIMEOUT: Duration = Duration::from_secs(31 * 60);
const PAGE_SIZE: &str = "50";
/// Only the members who sent something in the page.
const PAGE_FILTER: &str = r#"{"lazy_load_members":true}"#;
/// Recent messages per room: enough to find the latest one for the list.
/// How long the others are shown that the owner writes, unless told again.
const TYPING_TIMEOUT: Duration = Duration::from_secs(30);
const SYNC_FILTER: &str = r#"{"room":{"timeline":{"limit":20}}}"#;

#[derive(Debug)]
pub(crate) enum ApiError {
    Unreachable(String),
    /// The access token is no longer valid.
    SignedOut,
    Refused {
        code: String,
        message: String,
    },
    BadResponse(String),
    /// Refused here, before anything was sent.
    Unsendable(&'static str),
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreachable(reason) => write!(f, "no answer: {reason}"),
            Self::SignedOut => f.write_str("the session is no longer valid"),
            Self::Refused { code, message } => write!(f, "{message} ({code})"),
            Self::BadResponse(reason) => write!(f, "unexpected answer: {reason}"),
            Self::Unsendable(reason) => f.write_str(reason),
        }
    }
}

impl From<reqwest::Error> for ApiError {
    fn from(error: reqwest::Error) -> Self {
        let error = error.without_url();
        if error.is_decode() {
            Self::BadResponse(error.to_string())
        } else {
            Self::Unreachable(error.to_string())
        }
    }
}

impl From<ApiError> for BackendError {
    fn from(error: ApiError) -> Self {
        match error {
            ApiError::Unsendable(reason) => Self::Rejected(reason.into()),
            error => Self::Unavailable(error.to_string()),
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct LoginResponse {
    pub(crate) access_token: String,
    pub(crate) device_id: String,
    pub(crate) user_id: String,
}

#[derive(Deserialize)]
pub(crate) struct SyncResponse {
    pub(crate) next_batch: String,
    #[serde(default, deserialize_with = "or_default")]
    pub(crate) rooms: SyncRooms,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(crate) struct SyncRooms {
    #[serde(deserialize_with = "or_default")]
    pub(crate) join: BTreeMap<String, JoinedRoom>,
    #[serde(deserialize_with = "or_default")]
    pub(crate) leave: BTreeMap<String, Value>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(crate) struct JoinedRoom {
    #[serde(deserialize_with = "or_default")]
    pub(crate) state: Events,
    #[serde(deserialize_with = "or_default")]
    pub(crate) timeline: Events,
    #[serde(deserialize_with = "or_default")]
    pub(crate) summary: Summary,
    /// Read receipts and the like.
    #[serde(deserialize_with = "or_default")]
    pub(crate) ephemeral: Events,
    #[serde(deserialize_with = "or_default")]
    pub(crate) account_data: Events,
}

/// A page of history, newest first.
#[derive(Deserialize)]
pub(crate) struct MessagesResponse {
    #[serde(default, deserialize_with = "or_default")]
    pub(crate) chunk: Vec<Value>,
    #[serde(default, deserialize_with = "or_default")]
    pub(crate) state: Vec<Value>,
    pub(crate) end: Option<String>,
}

#[derive(Deserialize)]
struct NetworksResponse {
    #[serde(default, deserialize_with = "or_default")]
    networks: Vec<WireNetwork>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(crate) struct WireNetwork {
    pub(crate) name: String,
    pub(crate) running: bool,
    #[serde(deserialize_with = "or_default")]
    pub(crate) setup: String,
    #[serde(deserialize_with = "or_default")]
    pub(crate) logins: Vec<WireAccount>,
    #[serde(deserialize_with = "or_default")]
    pub(crate) flows: Vec<WireFlow>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(crate) struct WireAccount {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) state: String,
    pub(crate) message: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(crate) struct WireFlow {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) description: String,
}

/// A login in progress and what it needs next.
#[derive(Deserialize)]
pub(crate) struct LoginReply {
    pub(crate) login_id: String,
    pub(crate) step: WireStep,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(crate) struct WireStep {
    #[serde(rename = "type")]
    pub(crate) kind: String,
    pub(crate) step_id: String,
    #[serde(deserialize_with = "or_default")]
    pub(crate) instructions: String,
    #[serde(deserialize_with = "or_default")]
    pub(crate) display_and_wait: WireDisplay,
    #[serde(deserialize_with = "or_default")]
    pub(crate) user_input: WireInput,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(crate) struct WireDisplay {
    #[serde(rename = "type")]
    pub(crate) kind: String,
    #[serde(deserialize_with = "or_default")]
    pub(crate) data: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(crate) struct WireInput {
    #[serde(deserialize_with = "or_default")]
    pub(crate) fields: Vec<WireField>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(crate) struct WireField {
    #[serde(rename = "type")]
    pub(crate) kind: String,
    pub(crate) id: String,
    pub(crate) name: String,
    #[serde(deserialize_with = "or_default")]
    pub(crate) description: String,
    #[serde(deserialize_with = "or_default")]
    pub(crate) options: Vec<String>,
}

/// Events stay raw here, so that a malformed one can be skipped on its own.
#[derive(Default, Deserialize)]
#[serde(default)]
pub(crate) struct Events {
    #[serde(deserialize_with = "or_default")]
    pub(crate) events: Vec<Value>,
    /// Events before these were left out.
    #[serde(deserialize_with = "or_default")]
    pub(crate) limited: bool,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(crate) struct Summary {
    /// Whom to name the room after. Absent when it did not change.
    #[serde(rename = "m.heroes")]
    pub(crate) heroes: Option<Vec<String>>,
    /// Absent when it did not change.
    #[serde(rename = "m.joined_member_count")]
    pub(crate) joined: Option<u64>,
}

/// Reads `null` like an absent field, so that it cannot fail a whole sync.
fn or_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Option::deserialize(deserializer).map(Option::unwrap_or_default)
}

pub(crate) struct Client {
    http: reqwest::Client,
    homeserver: Homeserver,
    access_token: Secret,
}

impl Client {
    pub(crate) fn new(session: &Session) -> Result<Self, ApiError> {
        Ok(Self {
            http: http_client()?,
            homeserver: session.homeserver.clone(),
            access_token: session.access_token.clone(),
        })
    }

    pub(crate) async fn versions(homeserver: &Homeserver) -> Result<Value, ApiError> {
        // It answers at once, or not at all.
        let request = http_client()?
            .get(homeserver.versions())
            .timeout(VERSIONS_TIMEOUT);
        call(request).await
    }

    pub(crate) async fn login(
        homeserver: &Homeserver,
        user: &str,
        password: &Secret,
    ) -> Result<LoginResponse, ApiError> {
        let request = http_client()?
            .post(homeserver.endpoint(&["login"]))
            // Without a device_id the server creates a new device.
            .json(&json!({
                "type": "m.login.password",
                "identifier": {"type": "m.id.user", "user": user},
                "password": password.expose(),
                "initial_device_display_name": "UniChat",
            }));
        call(request).await
    }

    pub(crate) async fn logout(&self) -> Result<(), ApiError> {
        let url = self.homeserver.endpoint(&["logout"]);
        let request = self.authorized(self.http.post(url)).json(&json!({}));
        call::<Value>(request).await.map(drop)
    }

    pub(crate) async fn sync(&self, since: Option<&str>) -> Result<SyncResponse, ApiError> {
        let timeout = POLL.as_millis().to_string();
        let mut query = vec![("timeout", timeout.as_str()), ("filter", SYNC_FILTER)];
        query.extend(since.map(|since| ("since", since)));
        let request = self
            .http
            .get(self.homeserver.endpoint(&["sync"]))
            .query(&query)
            .timeout(POLL + REQUEST_TIMEOUT);
        call(self.authorized(request)).await
    }

    pub(crate) async fn messages(
        &self,
        room: &str,
        from: Option<&str>,
    ) -> Result<MessagesResponse, ApiError> {
        let mut query = vec![("dir", "b"), ("limit", PAGE_SIZE), ("filter", PAGE_FILTER)];
        query.extend(from.map(|from| ("from", from)));
        let url = self.homeserver.endpoint(&["rooms", room, "messages"]);
        let request = self.http.get(url).query(&query).timeout(HISTORY_TIMEOUT);
        call(self.authorized(request)).await
    }

    /// One event of the room, as it was first sent.
    pub(crate) async fn event(&self, room: &str, id: &str) -> Result<Value, ApiError> {
        let url = self.homeserver.endpoint(&["rooms", room, "event", id]);
        call(self.authorized(self.http.get(url))).await
    }

    /// Sends an event of type `kind`.
    pub(crate) async fn send_event(
        &self,
        room: &str,
        kind: &str,
        transaction: &str,
        content: &Value,
    ) -> Result<(), ApiError> {
        let url = self
            .homeserver
            .endpoint(&["rooms", room, "send", kind, transaction]);
        let request = self.authorized(self.http.put(url)).json(content);
        call::<Value>(request).await.map(drop)
    }

    pub(crate) async fn redact(
        &self,
        room: &str,
        event: &str,
        transaction: &str,
    ) -> Result<(), ApiError> {
        let url = self
            .homeserver
            .endpoint(&["rooms", room, "redact", event, transaction]);
        let request = self.authorized(self.http.put(url)).json(&json!({}));
        call::<Value>(request).await.map(drop)
    }

    /// Moves the fully-read marker and the read receipt to `event`. Only a
    /// public receipt reaches the others.
    pub(crate) async fn read_markers(
        &self,
        room: &str,
        event: &str,
        public: bool,
    ) -> Result<(), ApiError> {
        let receipt = if public { "m.read" } else { "m.read.private" };
        let url = self.homeserver.endpoint(&["rooms", room, "read_markers"]);
        let request = self
            .authorized(self.http.post(url))
            .json(&json!({"m.fully_read": event, receipt: event}));
        call::<Value>(request).await.map(drop)
    }

    pub(crate) async fn set_marked_unread(
        &self,
        owner: &str,
        room: &str,
        unread: bool,
    ) -> Result<(), ApiError> {
        let path = [
            "user",
            owner,
            "rooms",
            room,
            "account_data",
            "m.marked_unread",
        ];
        let url = self.homeserver.endpoint(&path);
        let request = self
            .authorized(self.http.put(url))
            .json(&json!({"unread": unread}));
        call::<Value>(request).await.map(drop)
    }

    pub(crate) async fn set_typing(
        &self,
        owner: &str,
        room: &str,
        typing: bool,
    ) -> Result<(), ApiError> {
        let url = self.homeserver.endpoint(&["rooms", room, "typing", owner]);
        let content = if typing {
            json!({"typing": true, "timeout": TYPING_TIMEOUT.as_millis()})
        } else {
            json!({"typing": false})
        };
        let request = self.authorized(self.http.put(url)).json(&content);
        call::<Value>(request).await.map(drop)
    }

    /// The chat networks, running or not.
    pub(crate) async fn networks(&self) -> Result<Vec<WireNetwork>, ApiError> {
        let url = self.homeserver.extension(&["networks"]);
        let response: NetworksResponse = call(self.authorized(self.http.get(url))).await?;
        Ok(response.networks)
    }

    /// Turns `network` on. It answers once the network runs.
    pub(crate) async fn enable_network(&self, network: &str) -> Result<(), ApiError> {
        let url = self.homeserver.extension(&["networks", network, "enable"]);
        let request = self.authorized(self.http.post(url)).json(&json!({}));
        call::<Value>(request.timeout(NETWORK_TIMEOUT))
            .await
            .map(drop)
    }

    /// Logs `account` out of `network`, on the network too.
    pub(crate) async fn logout_network(
        &self,
        network: &str,
        account: &str,
    ) -> Result<(), ApiError> {
        let path = ["networks", network, "logout", account];
        let url = self.homeserver.extension(&path);
        let request = self.authorized(self.http.post(url)).json(&json!({}));
        call::<Value>(request.timeout(NETWORK_TIMEOUT))
            .await
            .map(drop)
    }

    /// Saves the owner's Telegram app keys, read when the backend starts.
    pub(crate) async fn set_telegram_keys(
        &self,
        api_id: u32,
        api_hash: &Secret,
    ) -> Result<(), ApiError> {
        let url = self.homeserver.extension(&["networks", "telegram", "keys"]);
        let keys = json!({"api_id": api_id, "api_hash": api_hash.expose()});
        let request = self.authorized(self.http.put(url)).json(&keys);
        call::<Value>(request).await.map(drop)
    }

    /// Starts logging in to `network` by its flow `flow`.
    pub(crate) async fn start_login(
        &self,
        network: &str,
        flow: &str,
    ) -> Result<LoginReply, ApiError> {
        let path = ["networks", network, "login", flow];
        let url = self.homeserver.extension(&path);
        let request = self.authorized(self.http.post(url)).json(&json!({}));
        call(request.timeout(LOGIN_TIMEOUT)).await
    }

    /// Answers a step of a login and returns the next one. Without `values` it
    /// waits until the network moves on.
    pub(crate) async fn login_step(
        &self,
        login: &str,
        step: &str,
        kind: &str,
        values: &[(String, Secret)],
    ) -> Result<LoginReply, ApiError> {
        let url = self
            .homeserver
            .extension(&["login", login, "step", step, kind]);
        let values: BTreeMap<&str, &str> = values
            .iter()
            .map(|(field, value)| (field.as_str(), value.expose()))
            .collect();
        let request = self.authorized(self.http.post(url)).json(&values);
        call(request.timeout(LOGIN_TIMEOUT)).await
    }

    pub(crate) async fn cancel_login(&self, login: &str) -> Result<(), ApiError> {
        let url = self.homeserver.extension(&["login", login, "cancel"]);
        let request = self.authorized(self.http.post(url)).json(&json!({}));
        call::<Value>(request).await.map(drop)
    }

    fn authorized(&self, request: RequestBuilder) -> RequestBuilder {
        request.bearer_auth(self.access_token.expose())
    }
}

fn http_client() -> Result<reqwest::Client, ApiError> {
    // A proxy or a redirect would carry the token off this computer.
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(redirect::Policy::none())
        .timeout(REQUEST_TIMEOUT)
        .build()?;
    Ok(client)
}

/// The largest attachment downloaded to be shown.
const MEDIA_LIMIT: usize = 100 * 1024 * 1024;
const MEDIA_TIMEOUT: Duration = Duration::from_secs(10 * 60);

impl Client {
    /// The largest file the server takes, when it says.
    pub(crate) async fn upload_limit(&self) -> Result<Option<u64>, ApiError> {
        let url = self.homeserver.client_v1(&["media", "config"]);
        let config: Value = call(self.authorized(self.http.get(url))).await?;
        Ok(config["m.upload.size"].as_u64())
    }

    /// Uploads `bytes` and returns their `mxc://` address.
    pub(crate) async fn upload(
        &self,
        name: &str,
        mime: &str,
        bytes: Vec<u8>,
    ) -> Result<String, ApiError> {
        let url = self.homeserver.media_v3(&["upload"]);
        let request = self.http.post(url).query(&[("filename", name)]);
        let request = request
            .header("content-type", mime)
            .body(bytes)
            .timeout(MEDIA_TIMEOUT);
        let uploaded: Value = call(self.authorized(request)).await?;
        let uri = uploaded["content_uri"].as_str();
        uri.map(str::to_owned)
            .ok_or_else(|| ApiError::BadResponse("no address for the upload".into()))
    }

    /// The bytes of the attachment `uri`, an `mxc://` address.
    pub(crate) async fn media(&self, uri: &str) -> Result<Vec<u8>, ApiError> {
        let (server, id) = uri
            .strip_prefix("mxc://")
            .and_then(|rest| rest.split_once('/'))
            .filter(|(server, id)| {
                // Nothing a URL parser would drop or read as a step.
                let plain = |part: &str| {
                    !matches!(part, "" | "." | "..")
                        && part
                            .chars()
                            .all(|c| c.is_ascii_graphic() && !matches!(c, '/' | '\\'))
                };
                plain(server) && plain(id)
            })
            .ok_or_else(|| ApiError::BadResponse("not a media address".into()))?;
        let url = self
            .homeserver
            .client_v1(&["media", "download", server, id]);
        // The limit covers the whole body, which may be large.
        let request = self.http.get(url).timeout(MEDIA_TIMEOUT);
        let mut response = self.authorized(request).send().await?;
        if !response.status().is_success() {
            let status = response.status();
            return Err(ApiError::BadResponse(format!("status {status}")));
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await? {
            if bytes.len() + chunk.len() > MEDIA_LIMIT {
                return Err(ApiError::BadResponse("the file is too large".into()));
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok(bytes)
    }
}

async fn call<T: DeserializeOwned>(request: RequestBuilder) -> Result<T, ApiError> {
    #[derive(Deserialize)]
    struct Refusal {
        errcode: String,
        #[serde(default)]
        error: String,
    }

    let response = request.send().await?;
    let status = response.status();
    if status.is_success() {
        return Ok(response.json().await?);
    }
    match response.json::<Refusal>().await {
        Ok(refusal) if ["M_UNKNOWN_TOKEN", "M_MISSING_TOKEN"].contains(&&*refusal.errcode) => {
            Err(ApiError::SignedOut)
        }
        Ok(refusal) => Err(ApiError::Refused {
            code: refusal.errcode,
            message: refusal.error,
        }),
        Err(_) => Err(ApiError::BadResponse(format!("status {status}"))),
    }
}

/// Runs one call to completion on this thread.
pub(crate) fn block_on<T>(call: impl Future<Output = Result<T, ApiError>>) -> Result<T, ApiError> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| ApiError::Unreachable(error.to_string()))?
        .block_on(call)
}
