use std::fmt;

use reqwest::Url;
use serde::{Deserialize, Serialize};
use unichat_core::{BackendError, Secret};

use crate::api::{self, ApiError, Client};

/// A logged-in device. Its token is only ever exposed to the homeserver and,
/// through [`Session::to_secret`], to the secret store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    pub(crate) homeserver: Homeserver,
    pub(crate) user_id: String,
    pub(crate) device_id: String,
    pub(crate) access_token: Secret,
}

/// How a session is written inside the secret store.
#[derive(Serialize, Deserialize)]
struct StoredSession {
    homeserver: String,
    user_id: String,
    device_id: String,
    access_token: String,
}

impl Session {
    pub fn user_id(&self) -> &str {
        &self.user_id
    }

    /// Whether this session is of the backend at `address`. Both are on this
    /// computer, so the port is what tells them apart.
    pub fn is_at(&self, address: &str) -> bool {
        let port = self.homeserver.0.port_or_known_default();
        Homeserver::parse(address).is_some_and(|other| other.0.port_or_known_default() == port)
    }

    pub fn to_secret(&self) -> Secret {
        let stored = StoredSession {
            homeserver: self.homeserver.0.to_string(),
            user_id: self.user_id.clone(),
            device_id: self.device_id.clone(),
            access_token: self.access_token.expose().into(),
        };
        Secret::new(serde_json::to_string(&stored).expect("strings always serialize"))
    }

    /// `None` when the secret is not a session this version can use; the
    /// owner then has to log in again.
    pub fn from_secret(secret: &Secret) -> Option<Self> {
        let stored: StoredSession = serde_json::from_str(secret.expose()).ok()?;
        Some(Self {
            homeserver: Homeserver::parse(&stored.homeserver)?,
            user_id: stored.user_id,
            device_id: stored.device_id,
            access_token: Secret::new(stored.access_token),
        })
    }
}

/// The address of a homeserver on this computer. The backend has no TLS, so
/// any other address would send the password and messages in the clear.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Homeserver(Url);

impl Homeserver {
    fn parse(address: &str) -> Option<Self> {
        let url = Url::parse(address).ok()?;
        let host = url.host_str()?;
        // IPv6 hosts come in brackets.
        let ip = host.trim_matches(['[', ']']).parse::<std::net::IpAddr>();
        let is_loopback = host == "localhost" || ip.is_ok_and(|ip| ip.is_loopback());
        let is_plain = url.scheme() == "http"
            && url.path() == "/"
            && url.query().is_none()
            && url.username().is_empty()
            && url.password().is_none();
        (is_loopback && is_plain).then_some(Self(url))
    }

    /// Where the server says what it supports.
    pub(crate) fn versions(&self) -> Url {
        let mut url = self.0.clone();
        url.path_segments_mut()
            .expect("http addresses have a path")
            .extend(["_matrix", "client", "versions"]);
        url
    }

    /// The address of an endpoint of the newer `v1` client API.
    pub(crate) fn client_v1(&self, segments: &[&str]) -> Url {
        let mut url = self.0.clone();
        url.path_segments_mut()
            .expect("http addresses have a path")
            .extend(["_matrix", "client", "v1"])
            .extend(segments);
        url
    }

    /// The address of an endpoint of the media repository.
    pub(crate) fn media_v3(&self, segments: &[&str]) -> Url {
        let mut url = self.0.clone();
        url.path_segments_mut()
            .expect("http addresses have a path")
            .extend(["_matrix", "media", "v3"])
            .extend(segments);
        url
    }

    /// The address of an endpoint of the backend's own API, such as the one
    /// that manages its networks.
    pub(crate) fn extension(&self, segments: &[&str]) -> Url {
        let mut url = self.0.clone();
        url.path_segments_mut()
            .expect("http addresses have a path")
            .extend(["_matrix", "client", "unstable", "com.tuimessenger"])
            .extend(segments);
        url
    }

    /// The address of a client API endpoint; every segment is escaped.
    pub(crate) fn endpoint(&self, segments: &[&str]) -> Url {
        let mut url = self.0.clone();
        url.path_segments_mut()
            .expect("http addresses have a path")
            .extend(["_matrix", "client", "v3"])
            .extend(segments);
        url
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoginError {
    WrongCredentials,
    /// Only `http` addresses of this computer are supported. The address is
    /// left out, as it may hold a password.
    UnsupportedAddress,
    Unavailable(String),
}

impl fmt::Display for LoginError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WrongCredentials => f.write_str("wrong username or password"),
            Self::UnsupportedAddress => {
                f.write_str("the address is not a plain http address of this computer")
            }
            Self::Unavailable(reason) => write!(f, "could not log in: {reason}"),
        }
    }
}

impl std::error::Error for LoginError {}

/// Logs in as a new device of UniChat's own. Blocks until the server answers,
/// so call it away from the interface thread, and outside any Tokio runtime.
pub fn login(address: &str, user: &str, password: &Secret) -> Result<Session, LoginError> {
    let homeserver = Homeserver::parse(address).ok_or(LoginError::UnsupportedAddress)?;
    let response = api::block_on(Client::login(&homeserver, user, password));
    match response {
        Ok(response) => Ok(Session {
            homeserver,
            user_id: response.user_id,
            device_id: response.device_id,
            access_token: Secret::new(response.access_token),
        }),
        Err(ApiError::Refused { code, .. }) if code == "M_FORBIDDEN" => {
            Err(LoginError::WrongCredentials)
        }
        Err(error) => Err(LoginError::Unavailable(error.to_string())),
    }
}

/// What a server says of itself to anyone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerInfo {
    /// `None` for one that does not say, such as TuiMessenger.
    pub name: Option<String>,
    pub version: Option<String>,
    /// It lists the pinned messages of a conversation.
    pub pinned_messages: bool,
}

/// Asks the server at `address` about itself. Blocks like [`login`].
pub fn server_info(address: &str) -> Result<ServerInfo, LoginError> {
    let homeserver = Homeserver::parse(address).ok_or(LoginError::UnsupportedAddress)?;
    let response = api::block_on(Client::versions(&homeserver))
        .map_err(|error| LoginError::Unavailable(error.to_string()))?;
    let server = &response["com.tuimessenger.server"];
    let text = |field: &str| server[field].as_str().map(str::to_owned);
    Ok(ServerInfo {
        name: text("name"),
        version: text("version"),
        pinned_messages: response["unstable_features"]["com.tuimessenger.pinned"] == true,
    })
}

/// Ends the session on the server. Blocks like [`login`].
pub fn logout(session: &Session) -> Result<(), BackendError> {
    api::block_on(async { Client::new(session)?.logout().await }).map_err(BackendError::from)
}
