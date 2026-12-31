//! The chat networks a backend bridges, and connecting accounts to them.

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
