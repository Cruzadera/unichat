//! The chat networks a backend bridges, and connecting accounts to them.

use crate::Secret;

/// A chat network the backend can bridge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatNetwork {
    /// The backend's name for it, such as `telegram`.
    pub id: String,
    pub setup: NetworkSetup,
    /// The accounts connected to it. A network has at most one.
    pub accounts: Vec<NetworkAccount>,
    /// The ways to connect an account. Empty until it runs.
    pub flows: Vec<LoginFlow>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetworkSetup {
    Running,
    /// It has to be turned on first.
    Off,
    /// It needs the owner's Telegram app keys first.
    NeedsTelegramKeys,
    /// It does not run, for a reason this version does not know.
    Unavailable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetworkAccount {
    pub id: String,
    /// Such as the phone number or the user name.
    pub name: String,
    /// The connection state as the backend says it, such as `CONNECTED` or
    /// `BAD_CREDENTIALS`.
    pub state: String,
    /// The network's explanation of a bad state; empty otherwise.
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoginFlow {
    pub id: String,
    pub name: String,
    pub description: String,
}

/// One try at connecting an account. Every event of it carries this, so that
/// a late one of an earlier try is told apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LoginAttempt(pub u64);

/// What a login needs next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoginStep {
    /// Show this. The next step comes by itself.
    Show {
        instructions: String,
        display: LoginDisplay,
    },
    /// Answer with
    /// [`MessagingBackend::submit_login`](crate::MessagingBackend::submit_login).
    Ask {
        instructions: String,
        fields: Vec<LoginField>,
    },
    /// The account is connected and the login is over.
    Connected,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoginDisplay {
    /// To be drawn as a QR code.
    Qr(Secret),
    /// To be typed on the phone.
    Code(Secret),
    /// Only the instructions.
    Nothing,
}

/// A value a login asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoginField {
    pub id: String,
    pub kind: LoginFieldKind,
    pub name: String,
    /// Empty when there is none.
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoginFieldKind {
    Text,
    /// Not to be shown while typed.
    Password,
    PhoneNumber,
    /// A one-time code.
    Code,
    /// One of these values.
    Choice(Vec<String>),
}
