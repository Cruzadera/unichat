//! The provisioning API of `unichat-backend`: its chat networks, their
//! accounts, and logging in to them by QR code. Telegram runs and WhatsApp is
//! off, both without an account.
//!
//! The `qr` flow shows a QR code and waits for the phone, which the test
//! plays: it can let the code change, scan it, or let it expire. The `phone`
//! flow asks for the number; then Telegram asks for the code it sent, and
//! WhatsApp shows one to type on the phone, which the test confirms as a scan.
//! The `browser` flow, which is not listed, asks for cookies.

use std::{
    collections::{BTreeMap, VecDeque},
    sync::{Arc, Mutex},
};

use axum::{
    Json, Router,
    extract::{Path, State as Shared},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use serde_json::{Value, json};
use tokio::sync::Notify;

use crate::{Homeserver, authorized, error};

const BASE: &str = "/_matrix/client/unstable/com.tuimessenger";

/// The password of an account with two-step verification.
pub const TWO_STEP_PASSWORD: &str = "synthetic-two-step";

/// The code Telegram sends to log in by phone number.
pub const PHONE_CODE: &str = "24680";

/// The code WhatsApp shows to be typed on the phone.
pub const PAIRING_CODE: &str = "SYNT-C0DE";

/// What the account that a login connects is called.
const SCANNED: (&str, &str) = ("2000", "+1 555 0200");

/// What happens on the phone that looks at the QR code.
enum Phone {
    /// Nothing; the code changes.
    Refresh,
    Scan {
        two_step: bool,
    },
    /// Nothing, until the backend gives up.
    Expire,
}

struct Login {
    network: String,
    /// The step the login is at, as the answer says it.
    step: Value,
    codes: u32,
}

#[derive(Default)]
struct Logins {
    open: BTreeMap<String, Login>,
    started: u32,
    cancelled: Vec<String>,
}

struct Network {
    /// Why it does not run; `None` when it does.
    setup: Option<String>,
    /// Account id and name.
    account: Option<(String, String)>,
    /// The account's state and message, when it is not just connected.
    trouble: Option<(String, String)>,
}

pub(crate) struct State {
    networks: Mutex<BTreeMap<String, Network>>,
    logins: Mutex<Logins>,
    phone: Mutex<VecDeque<Phone>>,
    held_starts: Mutex<bool>,
    networks_fail: Mutex<bool>,
    telegram_keys: Mutex<Option<(u32, String)>>,
    changed: Notify,
}

impl Default for State {
    fn default() -> Self {
        let network = |setup: Option<&str>| Network {
            setup: setup.map(str::to_owned),
            account: None,
            trouble: None,
        };
        Self {
            networks: Mutex::new(BTreeMap::from([
                ("telegram".into(), network(None)),
                ("whatsapp".into(), network(Some("turn_on"))),
            ])),
            logins: Mutex::default(),
            phone: Mutex::default(),
            held_starts: Mutex::default(),
            networks_fail: Mutex::default(),
            telegram_keys: Mutex::default(),
            changed: Notify::new(),
        }
    }
}

impl Homeserver {
    /// Makes `network` one that does not run, for the reason `setup`.
    pub fn set_network_setup(&self, network: &str, setup: &str) {
        let mut networks = self.shared.provisioning.networks.lock().unwrap();
        networks.get_mut(network).expect("a known network").setup = Some(setup.into());
    }

    /// Connects `network` to an account, as an earlier login would have.
    pub fn add_account(&self, network: &str, id: &str, name: &str) {
        let mut networks = self.shared.provisioning.networks.lock().unwrap();
        let found = networks.get_mut(network).expect("a known network");
        found.account = Some((id.into(), name.into()));
        found.trouble = None;
    }

    /// Puts the account of `network` in `state`, which `message` explains.
    pub fn set_account_state(&self, network: &str, state: &str, message: &str) {
        let mut networks = self.shared.provisioning.networks.lock().unwrap();
        let found = networks.get_mut(network).expect("a known network");
        found.trouble = Some((state.into(), message.into()));
    }

    /// The QR code being waited on, or the next one, changes.
    pub fn refresh_qr(&self) {
        self.phone(Phone::Refresh);
    }

    /// The phone scans the code and the account is connected.
    pub fn scan_qr(&self) {
        self.phone(Phone::Scan { two_step: false });
    }

    /// The phone scans the code of an account that also asks for
    /// [`TWO_STEP_PASSWORD`].
    pub fn scan_qr_with_two_step(&self) {
        self.phone(Phone::Scan { two_step: true });
    }

    /// Nobody scans the code in time.
    pub fn expire_qr(&self) {
        self.phone(Phone::Expire);
    }

    /// The Telegram app keys that were saved, if any.
    pub fn telegram_keys(&self) -> Option<(u32, String)> {
        self.shared
            .provisioning
            .telegram_keys
            .lock()
            .unwrap()
            .clone()
    }

    /// Does what a restart of the backend does to its networks: saved
    /// Telegram keys are read.
    pub fn restart_networks(&self) {
        if self.telegram_keys().is_none() {
            return;
        }
        let mut networks = self.shared.provisioning.networks.lock().unwrap();
        let telegram = networks.get_mut("telegram").expect("a known network");
        if telegram.setup.as_deref() == Some("telegram_api_keys") {
            telegram.setup = None;
        }
    }

    /// Whether asking for the networks, or saving keys, fails.
    pub fn fail_networks(&self, fail: bool) {
        *self.shared.provisioning.networks_fail.lock().unwrap() = fail;
    }

    /// Leaves every start of a login without an answer until released.
    pub fn hold_login_starts(&self) {
        *self.shared.provisioning.held_starts.lock().unwrap() = true;
    }

    pub fn release_login_starts(&self) {
        *self.shared.provisioning.held_starts.lock().unwrap() = false;
        self.shared.provisioning.changed.notify_waiters();
    }

    /// The logins the client cancelled.
    pub fn cancelled_logins(&self) -> Vec<String> {
        let logins = self.shared.provisioning.logins.lock().unwrap();
        logins.cancelled.clone()
    }

    fn phone(&self, event: Phone) {
        self.shared
            .provisioning
            .phone
            .lock()
            .unwrap()
            .push_back(event);
        self.shared.provisioning.changed.notify_waiters();
    }
}

pub(crate) fn routes() -> Router<Arc<crate::Shared>> {
    Router::new()
        .route(&format!("{BASE}/networks"), get(networks))
        .route(&format!("{BASE}/networks/telegram/keys"), put(save_keys))
        .route(&format!("{BASE}/networks/{{network}}/enable"), post(enable))
        .route(
            &format!("{BASE}/networks/{{network}}/logout/{{account}}"),
            post(logout),
        )
        .route(
            &format!("{BASE}/networks/{{network}}/login/{{flow}}"),
            post(start_login),
        )
        .route(
            &format!("{BASE}/login/{{login}}/step/{{step}}/{{kind}}"),
            post(submit),
        )
        .route(&format!("{BASE}/login/{{login}}/cancel"), post(cancel))
}

fn qr_step(code: u32) -> Value {
    json!({"type": "display_and_wait", "step_id": "qr", "instructions": "Scan the code",
           "display_and_wait": {"type": "qr", "data": format!("synthetic-qr-{code}")}})
}

fn password_step(id: &str, instructions: &str) -> Value {
    json!({"type": "user_input", "step_id": id, "instructions": instructions,
           "user_input": {"fields": [
               {"type": "password", "id": "password", "name": "Password", "description": ""}]}})
}

fn input_step(id: &str, instructions: &str, kind: &str, field: &str, name: &str) -> Value {
    json!({"type": "user_input", "step_id": id, "instructions": instructions,
           "user_input": {"fields": [
               {"type": kind, "id": field, "name": name, "description": ""}]}})
}

fn code_step(id: &str, instructions: &str) -> Value {
    input_step(id, instructions, "2fa_code", "code", "Code")
}

fn gone() -> Response {
    let message = "This login has ended; start it again";
    refused(StatusCode::NOT_FOUND, "M_NOT_FOUND", message)
}

/// Returns once `ready` does, which is looked at again after every change.
async fn when<T>(state: &State, mut ready: impl FnMut() -> Option<T>) -> T {
    loop {
        let changed = state.changed.notified();
        tokio::pin!(changed);
        // Registered before looking, so that no change is missed.
        changed.as_mut().enable();
        if let Some(found) = ready() {
            return found;
        }
        changed.await;
    }
}

async fn start_login(
    Shared(shared): Shared<Arc<crate::Shared>>,
    Path((network, flow)): Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    if let Some(answer) = unserved(&shared, &headers) {
        return answer;
    }
    let state = &shared.provisioning;
    when(state, || {
        (!*state.held_starts.lock().unwrap()).then_some(())
    })
    .await;
    let running = state
        .networks
        .lock()
        .unwrap()
        .get(&network)
        .is_some_and(|found| found.setup.is_none());
    if !running {
        let message = "No such network is running";
        return refused(StatusCode::NOT_FOUND, "M_NOT_FOUND", message);
    }
    let step = match flow.as_str() {
        "qr" => qr_step(1),
        "phone" => input_step("phone", "", "phone_number", "phone_number", "Phone number"),
        "browser" => json!({"type": "cookies", "step_id": "cookies", "instructions": "Log in",
                            "cookies": {"url": "https://example.test", "fields": []}}),
        _ => return refused(StatusCode::BAD_REQUEST, "M_UNKNOWN", "unknown login flow"),
    };
    let mut logins = state.logins.lock().unwrap();
    logins.started += 1;
    let id = format!("login-{}", logins.started);
    let login = Login {
        network,
        step: step.clone(),
        codes: 1,
    };
    logins.open.insert(id.clone(), login);
    Json(json!({"login_id": id, "step": step})).into_response()
}

async fn submit(
    Shared(shared): Shared<Arc<crate::Shared>>,
    Path((id, step, kind)): Path<(String, String, String)>,
    headers: HeaderMap,
    Json(values): Json<BTreeMap<String, String>>,
) -> Response {
    if let Some(answer) = unserved(&shared, &headers) {
        return answer;
    }
    match shared.provisioning.logins.lock().unwrap().open.get(&id) {
        None => return gone(),
        Some(login) if login.step["step_id"] != *step || login.step["type"] != *kind => {
            let message = "This login step isn't current anymore; start the login again";
            return refused(StatusCode::CONFLICT, "M_BAD_STATE", message);
        }
        Some(_) => {}
    }
    match kind.as_str() {
        // Like the backend, the wait goes on even if the client stops waiting
        // for its answer, which then is lost.
        "display_and_wait" => tokio::spawn(wait(shared, id))
            .await
            .expect("waiting does not panic"),
        _ if step == "phone" => phone_number(&shared, &id, &values),
        _ if step.starts_with("code") => sent_code(&shared, &id, &values),
        _ => password(&shared, &id, &values),
    }
}

async fn wait(shared: Arc<crate::Shared>, id: String) -> Response {
    let state = &shared.provisioning;
    let event = when(state, || {
        if !state.logins.lock().unwrap().open.contains_key(&id) {
            return Some(None);
        }
        state.phone.lock().unwrap().pop_front().map(Some)
    })
    .await;
    match event {
        None => gone(),
        Some(Phone::Refresh) => answer(state, &id, |login| {
            login.codes += 1;
            qr_step(login.codes)
        }),
        Some(Phone::Scan { two_step: false }) => connected(state, &id),
        Some(Phone::Scan { two_step: true }) => answer(state, &id, |_| {
            password_step("password", "Enter your two-step password")
        }),
        Some(Phone::Expire) => {
            state.logins.lock().unwrap().open.remove(&id);
            let message = "Entering code or scanning QR timed out. Please try again.";
            let code = "FI.MAU.BRIDGE.LOGIN_TIMED_OUT";
            refused(StatusCode::GONE, code, message)
        }
    }
}

fn password(shared: &crate::Shared, id: &str, values: &BTreeMap<String, String>) -> Response {
    let state = &shared.provisioning;
    match values.get("password").map(String::as_str) {
        None | Some("") => refused(
            StatusCode::BAD_REQUEST,
            "M_INVALID_PARAM",
            "Password is required",
        ),
        Some(TWO_STEP_PASSWORD) => connected(state, id),
        Some(_) => answer(state, id, |_| {
            password_step("password.incorrect", "Wrong password, try again")
        }),
    }
}

fn phone_number(shared: &crate::Shared, id: &str, values: &BTreeMap<String, String>) -> Response {
    let international = values
        .get("phone_number")
        .is_some_and(|number| number.starts_with('+'));
    if !international {
        return refused(
            StatusCode::BAD_REQUEST,
            "M_INVALID_PARAM",
            "Phone number must be in international format",
        );
    }
    answer(&shared.provisioning, id, |login| {
        if login.network == "whatsapp" {
            json!({"type": "display_and_wait", "step_id": "pairing",
                   "instructions": "Type the code on your phone",
                   "display_and_wait": {"type": "code", "data": PAIRING_CODE}})
        } else {
            code_step("code", "Enter the code sent to your phone")
        }
    })
}

fn sent_code(shared: &crate::Shared, id: &str, values: &BTreeMap<String, String>) -> Response {
    let state = &shared.provisioning;
    if values.get("code").map(String::as_str) == Some(PHONE_CODE) {
        return connected(state, id);
    }
    answer(state, id, |_| {
        code_step("code.incorrect", "Wrong code, try again")
    })
}

/// Moves the login `id` to the step that `next` makes.
fn answer(state: &State, id: &str, next: impl FnOnce(&mut Login) -> Value) -> Response {
    let mut logins = state.logins.lock().unwrap();
    let Some(login) = logins.open.get_mut(id) else {
        return gone();
    };
    login.step = next(login);
    Json(json!({"login_id": id, "step": login.step})).into_response()
}

fn connected(state: &State, id: &str) -> Response {
    let Some(login) = state.logins.lock().unwrap().open.remove(id) else {
        return gone();
    };
    let account = Some((SCANNED.0.into(), SCANNED.1.into()));
    if let Some(network) = state.networks.lock().unwrap().get_mut(&login.network) {
        network.account = account;
        network.trouble = None;
    }
    let step = json!({"type": "complete", "step_id": "complete", "instructions": "Logged in",
                      "complete": {"user_login_id": SCANNED.0}});
    Json(json!({"login_id": id, "step": step})).into_response()
}

async fn cancel(
    Shared(shared): Shared<Arc<crate::Shared>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    if let Some(answer) = unserved(&shared, &headers) {
        return answer;
    }
    let mut logins = shared.provisioning.logins.lock().unwrap();
    if logins.open.remove(&id).is_none() {
        return gone();
    }
    logins.cancelled.push(id);
    drop(logins);
    shared.provisioning.changed.notify_waiters();
    Json(json!({})).into_response()
}

fn refused(status: StatusCode, code: &str, message: &str) -> Response {
    let body = json!({"errcode": code, "error": message});
    (status, Json(body)).into_response()
}

/// The answer to a request that cannot be served at all.
fn unserved(shared: &crate::Shared, headers: &HeaderMap) -> Option<Response> {
    if !authorized(headers) {
        return Some(error(StatusCode::UNAUTHORIZED, "M_UNKNOWN_TOKEN"));
    }
    // A backend that is not running serves none of this either.
    matches!(*shared.versions.lock().unwrap(), Some(None))
        .then(|| error(StatusCode::SERVICE_UNAVAILABLE, "M_UNKNOWN"))
}

fn view(name: &str, network: &Network) -> Value {
    let mut view = json!({"name": name, "state": "", "settings": {}, "running": false});
    if let Some(setup) = &network.setup {
        view["setup"] = json!(setup);
        return view;
    }
    view["running"] = json!(true);
    view["flows"] = json!([
        {"id": "qr", "name": "QR code", "description": "Scan a QR code"},
        {"id": "phone", "name": "Phone number", "description": "Log in with your phone number"},
    ]);
    if let Some((id, name)) = &network.account {
        let (state, message) = match &network.trouble {
            Some((state, message)) => (state.as_str(), message.as_str()),
            None => ("CONNECTED", ""),
        };
        view["state"] = json!(state);
        view["logins"] = json!([{"id": id, "name": name, "state": state, "message": message}]);
    }
    view
}

async fn networks(Shared(shared): Shared<Arc<crate::Shared>>, headers: HeaderMap) -> Response {
    if let Some(answer) = unserved(&shared, &headers) {
        return answer;
    }
    if *shared.provisioning.networks_fail.lock().unwrap() {
        return refused(
            StatusCode::INTERNAL_SERVER_ERROR,
            "M_UNKNOWN",
            "Internal error",
        );
    }
    let networks = shared.provisioning.networks.lock().unwrap();
    let networks: Vec<_> = networks.iter().map(|(name, it)| view(name, it)).collect();
    Json(json!({"networks": networks})).into_response()
}

async fn save_keys(
    Shared(shared): Shared<Arc<crate::Shared>>,
    headers: HeaderMap,
    Json(keys): Json<Value>,
) -> Response {
    if let Some(answer) = unserved(&shared, &headers) {
        return answer;
    }
    if *shared.provisioning.networks_fail.lock().unwrap() {
        return refused(
            StatusCode::INTERNAL_SERVER_ERROR,
            "M_UNKNOWN",
            "Internal error",
        );
    }
    let id = keys["api_id"]
        .as_u64()
        .and_then(|id| u32::try_from(id).ok());
    let hash = keys["api_hash"].as_str().filter(|hash| hash.len() == 32);
    let (Some(id @ 1..), Some(hash)) = (id, hash) else {
        let message = "api_id is a number and api_hash is 32 characters, both from my.telegram.org";
        return refused(StatusCode::BAD_REQUEST, "M_INVALID_PARAM", message);
    };
    *shared.provisioning.telegram_keys.lock().unwrap() = Some((id, hash.into()));
    Json(json!({})).into_response()
}

async fn enable(
    Shared(shared): Shared<Arc<crate::Shared>>,
    Path(network): Path<String>,
    headers: HeaderMap,
) -> Response {
    if let Some(answer) = unserved(&shared, &headers) {
        return answer;
    }
    let mut networks = shared.provisioning.networks.lock().unwrap();
    let Some(found) = networks.get_mut(&network) else {
        let message = format!("unknown network: {network}");
        return refused(StatusCode::NOT_FOUND, "M_NOT_FOUND", &message);
    };
    // The backend does not say why it could not start one.
    if found.setup.as_deref() == Some("telegram_api_keys") {
        return refused(StatusCode::BAD_REQUEST, "M_UNKNOWN", "Internal error");
    }
    found.setup = None;
    Json(json!({})).into_response()
}

async fn logout(
    Shared(shared): Shared<Arc<crate::Shared>>,
    Path((network, account)): Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    if let Some(answer) = unserved(&shared, &headers) {
        return answer;
    }
    let mut networks = shared.provisioning.networks.lock().unwrap();
    match networks.get_mut(&network) {
        Some(found) if found.account.as_ref().is_some_and(|(id, _)| *id == account) => {
            found.account = None;
            Json(json!({})).into_response()
        }
        _ => refused(
            StatusCode::NOT_FOUND,
            "M_NOT_FOUND",
            "Not logged in with that account",
        ),
    }
}
