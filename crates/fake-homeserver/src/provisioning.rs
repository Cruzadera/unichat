//! The provisioning API of `unichat-backend`: its chat networks and their
//! accounts. Telegram runs and WhatsApp is off, both without an account.

use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

use axum::{
    Json, Router,
    extract::{Path, State as Shared},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde_json::{Value, json};

use crate::{Homeserver, authorized, error};

const BASE: &str = "/_matrix/client/unstable/com.tuimessenger";

struct Network {
    /// Why it does not run; `None` when it does.
    setup: Option<String>,
    /// Account id and name.
    account: Option<(String, String)>,
}

pub(crate) struct State {
    networks: Mutex<BTreeMap<String, Network>>,
}

impl Default for State {
    fn default() -> Self {
        let network = |setup: Option<&str>| Network {
            setup: setup.map(str::to_owned),
            account: None,
        };
        Self {
            networks: Mutex::new(BTreeMap::from([
                ("telegram".into(), network(None)),
                ("whatsapp".into(), network(Some("turn_on"))),
            ])),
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
        let account = Some((id.into(), name.into()));
        networks.get_mut(network).expect("a known network").account = account;
    }
}

pub(crate) fn routes() -> Router<Arc<crate::Shared>> {
    Router::new()
        .route(&format!("{BASE}/networks"), get(networks))
        .route(&format!("{BASE}/networks/{{network}}/enable"), post(enable))
        .route(
            &format!("{BASE}/networks/{{network}}/logout/{{account}}"),
            post(logout),
        )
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
    view["flows"] = json!([{"id": "qr", "name": "QR code", "description": "Scan a QR code"}]);
    if let Some((id, name)) = &network.account {
        view["state"] = json!("CONNECTED");
        view["logins"] = json!([{"id": id, "name": name, "state": "CONNECTED", "message": ""}]);
    }
    view
}

async fn networks(Shared(shared): Shared<Arc<crate::Shared>>, headers: HeaderMap) -> Response {
    if let Some(answer) = unserved(&shared, &headers) {
        return answer;
    }
    let networks = shared.provisioning.networks.lock().unwrap();
    let networks: Vec<_> = networks.iter().map(|(name, it)| view(name, it)).collect();
    Json(json!({"networks": networks})).into_response()
}

async fn enable(
    Shared(shared): Shared<Arc<crate::Shared>>,
    Path(network): Path<String>,
    headers: HeaderMap,
) -> Response {
    if let Some(answer) = unserved(&shared, &headers) {
        return answer;
    }
    match shared
        .provisioning
        .networks
        .lock()
        .unwrap()
        .get_mut(&network)
    {
        Some(found) => {
            found.setup = None;
            Json(json!({})).into_response()
        }
        None => refused(StatusCode::NOT_FOUND, "M_NOT_FOUND", "unknown network"),
    }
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
