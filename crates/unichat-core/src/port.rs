use std::path::PathBuf;
use std::{fmt, sync::Arc};

use crate::{
    AttachmentId, Change, ChatNetwork, Conversation, ConversationId, LoginAttempt, LoginStep,
    Mention, Message, MessageId, PageToken, Secret,
};

/// The largest file that is sent, in bytes.
pub const UPLOAD_LIMIT: u64 = 100 * 1024 * 1024;

/// A file of this computer to send.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Upload {
    pub path: PathBuf,
    /// Empty when there is none.
    pub caption: String,
    /// The people the caption names.
    pub mentions: Vec<Mention>,
    /// The message it answers.
    pub reply_to: Option<MessageId>,
}

/// What the application needs from a messaging backend.
///
/// Implementations must not block the caller: slow work runs elsewhere and its
/// outcome arrives through the [`EventSink`].
pub trait MessagingBackend: Send + Sync {
    /// Starts delivering events. A backend emits
    /// [`DomainEvent::ConversationsReplaced`] before any incremental event.
    fn start(&self, events: Arc<dyn EventSink>) -> Result<(), BackendError>;

    /// Queues a text message. The sent message comes back as
    /// [`DomainEvent::MessageReceived`]; one that could not be sent, as
    /// [`DomainEvent::SendFailed`].
    fn send_text(
        &self,
        conversation: &ConversationId,
        body: &str,
        mentions: &[Mention],
        reply_to: Option<&MessageId>,
    ) -> Result<(), BackendError>;

    /// Queues a file to upload and send. Once the server has it,
    /// [`DomainEvent::FileSent`] says so and the sent message comes back as
    /// [`DomainEvent::MessageReceived`], in either order. One that could not be
    /// sent comes back as [`DomainEvent::FileFailed`].
    fn send_file(&self, conversation: &ConversationId, upload: &Upload)
    -> Result<(), BackendError>;

    /// Queues a copy of `message` for the conversation `to`, said to be
    /// forwarded where the network can. Its attachments are not uploaded again.
    /// The copy comes back as [`DomainEvent::MessageReceived`]; one that does
    /// not arrive, as [`DomainEvent::ForwardFailed`].
    fn forward(&self, message: &Message, to: &ConversationId) -> Result<(), BackendError>;

    /// Queues the text that replaces the one of a message of the owner. It
    /// comes back as a change to it; one that could not be made, as
    /// [`DomainEvent::EditFailed`]. A network may refuse it after the change
    /// arrived: a [`ChangeKind::Refusal`](crate::ChangeKind::Refusal) then
    /// takes it back too.
    fn edit_text(
        &self,
        conversation: &ConversationId,
        message: &MessageId,
        body: &str,
        mentions: &[Mention],
    ) -> Result<(), BackendError>;

    /// Reacts to a message. It comes back as a change to it; a failure as
    /// [`DomainEvent::ReactionFailed`].
    fn react(
        &self,
        conversation: &ConversationId,
        message: &MessageId,
        emoji: &str,
    ) -> Result<(), BackendError>;

    /// Takes back a reaction of the owner, by its own id.
    fn unreact(
        &self,
        conversation: &ConversationId,
        reaction: &MessageId,
    ) -> Result<(), BackendError>;

    /// Asks for the bytes of an attachment. They come back as
    /// [`DomainEvent::MediaLoaded`] or [`DomainEvent::MediaFailed`].
    fn load_media(&self, attachment: &AttachmentId) -> Result<(), BackendError>;

    /// Asks for the page of messages before `before`, or for the newest page.
    /// It comes back as [`DomainEvent::HistoryLoaded`] or
    /// [`DomainEvent::HistoryFailed`]. A session that ends may leave it
    /// without an answer.
    fn load_messages(
        &self,
        conversation: &ConversationId,
        before: Option<&PageToken>,
    ) -> Result<(), BackendError>;

    /// Marks the conversation as read up to its latest event. With `receipt`,
    /// the others are told too. A request the server refuses is not reported:
    /// the conversation shows as unread again with its next change.
    fn mark_read(&self, conversation: &ConversationId, receipt: bool) -> Result<(), BackendError>;

    /// Marks the conversation as unread, as a reminder.
    fn mark_unread(&self, conversation: &ConversationId) -> Result<(), BackendError>;

    /// Tells the others that the owner is writing, or stopped. The notice
    /// lasts about half a minute unless it is repeated. It fails silently.
    fn set_typing(&self, conversation: &ConversationId, typing: bool) -> Result<(), BackendError>;

    /// Asks for the chat networks and their accounts. They come back as
    /// [`DomainEvent::NetworksLoaded`] or [`DomainEvent::NetworksFailed`].
    ///
    /// A backend that does not manage networks refuses this and the calls
    /// below.
    fn load_networks(&self) -> Result<(), BackendError> {
        Err(unmanaged())
    }

    /// Turns a network on. [`DomainEvent::NetworkEnabled`] says it runs, and
    /// [`DomainEvent::NetworkFailed`] that it could not.
    fn enable_network(&self, _network: &str) -> Result<(), BackendError> {
        Err(unmanaged())
    }

    /// Logs an account out, on its network too. It comes back as
    /// [`DomainEvent::AccountDisconnected`] or [`DomainEvent::NetworkFailed`].
    fn disconnect_account(&self, _network: &str, _account: &str) -> Result<(), BackendError> {
        Err(unmanaged())
    }

    /// Saves the owner's own Telegram app keys, which win over the backend's.
    /// It reads them only when it starts, so they are used after a restart.
    /// It comes back as [`DomainEvent::TelegramKeysSaved`] or
    /// [`DomainEvent::TelegramKeysFailed`].
    fn set_telegram_keys(&self, _api_id: u32, _api_hash: &Secret) -> Result<(), BackendError> {
        Err(unmanaged())
    }

    /// Starts connecting an account by one of the network's flows. Its steps
    /// come as [`DomainEvent::LoginStepped`] until [`LoginStep::Connected`],
    /// [`DomainEvent::LoginExpired`] or [`DomainEvent::LoginFailed`], which may
    /// take many minutes.
    fn connect(&self, _network: &str, _flow: &str) -> Result<LoginAttempt, BackendError> {
        Err(unmanaged())
    }

    /// Answers a [`LoginStep::Ask`] with a value for each field id. Values
    /// that are not accepted come back as [`DomainEvent::LoginInputRefused`],
    /// and the step can be answered again. A network that ended the login on
    /// refusing them answers the next try with
    /// [`DomainEvent::LoginFailed`].
    fn submit_login(
        &self,
        _attempt: LoginAttempt,
        _values: &[(String, Secret)],
    ) -> Result<(), BackendError> {
        Err(unmanaged())
    }

    /// Gives a login up. Nothing more of it follows, except an event already
    /// on its way. Cancelling a login that is over does nothing.
    fn cancel_login(&self, _attempt: LoginAttempt) -> Result<(), BackendError> {
        Err(unmanaged())
    }

    /// Stops delivering events and drops texts that were not sent yet.
    /// Stopping a stopped backend does nothing.
    ///
    /// No new event is delivered once this returns. The exception is a call
    /// made while another thread is already stopping the backend, or from the
    /// sink itself: it does not wait for the event being delivered.
    fn stop(&self);
}

fn unmanaged() -> BackendError {
    BackendError::Rejected("this backend does not manage networks".into())
}

/// Receives backend events, possibly on a backend thread.
pub trait EventSink: Send + Sync {
    fn emit(&self, event: DomainEvent);
}

impl<F: Fn(DomainEvent) + Send + Sync> EventSink for F {
    fn emit(&self, event: DomainEvent) {
        self(event);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DomainEvent {
    ConnectionChanged(ConnectionState),
    /// A full snapshot; anything known before is stale.
    ConversationsReplaced(Vec<Conversation>),
    /// A new conversation, or the new state of a known one.
    ConversationUpdated(Conversation),
    ConversationRemoved(ConversationId),
    /// A new message. Unread counts arrive in `ConversationUpdated`.
    MessageReceived(Message),
    /// An edit, reaction or removal, live or found in history.
    MessageChanged {
        conversation_id: ConversationId,
        change: Change,
    },
    /// A page of history that was asked for.
    HistoryLoaded {
        conversation_id: ConversationId,
        before: Option<PageToken>,
        /// Oldest first.
        messages: Vec<Message>,
        /// Asks for the page before this one. Absent at the beginning.
        older: Option<PageToken>,
    },
    /// A page of history could not be loaded. It is not retried.
    HistoryFailed {
        conversation_id: ConversationId,
        before: Option<PageToken>,
        error: BackendError,
    },
    /// Messages were skipped, so what was shown of the conversation has a gap.
    MessagesMissed(ConversationId),
    /// Who else is writing in a conversation now; nobody when empty.
    TypingChanged {
        conversation_id: ConversationId,
        names: Vec<String>,
    },
    /// A queued text could not be sent. It is not retried.
    SendFailed {
        conversation_id: ConversationId,
        body: String,
        mentions: Vec<Mention>,
        /// The message it was answering.
        reply_to: Option<MessageId>,
        error: BackendError,
    },
    /// A message could not be edited: it keeps its text. It is not retried.
    EditFailed {
        conversation_id: ConversationId,
        message: MessageId,
        /// The text it was to have.
        body: String,
        mentions: Vec<Mention>,
        error: BackendError,
    },
    /// A forwarded message did not reach `conversation_id`. It is not retried.
    ForwardFailed {
        conversation_id: ConversationId,
        error: BackendError,
    },
    FileSent {
        conversation_id: ConversationId,
        upload: Upload,
    },
    /// A queued file could not be sent. It is not retried.
    FileFailed {
        conversation_id: ConversationId,
        upload: Upload,
        error: BackendError,
    },
    MediaLoaded {
        attachment: AttachmentId,
        bytes: Arc<[u8]>,
    },
    MediaFailed {
        attachment: AttachmentId,
        error: BackendError,
    },
    /// A reaction could not be sent or taken back. It is not retried.
    ReactionFailed {
        conversation_id: ConversationId,
        error: BackendError,
    },
    NetworksLoaded(Vec<ChatNetwork>),
    NetworksFailed(BackendError),
    NetworkEnabled(String),
    AccountDisconnected {
        network: String,
        account: String,
    },
    /// A network could not be turned on, or an account not disconnected.
    NetworkFailed {
        network: String,
        error: BackendError,
    },
    TelegramKeysSaved,
    TelegramKeysFailed(BackendError),
    LoginStepped {
        attempt: LoginAttempt,
        step: LoginStep,
    },
    /// The values of [`LoginStep::Ask`] were not accepted; the login goes on.
    LoginInputRefused {
        attempt: LoginAttempt,
        reason: String,
    },
    /// The login is over without an account because nobody finished it in time,
    /// for instance by not scanning its QR code. A new one can be started.
    LoginExpired {
        attempt: LoginAttempt,
    },
    /// The login is over without an account.
    LoginFailed {
        attempt: LoginAttempt,
        error: BackendError,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectionState {
    Connecting,
    Connected,
    /// The connection was lost; the backend keeps retrying.
    Disconnected,
    /// The session is no longer valid. Only a new login helps.
    SignedOut,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BackendError {
    /// Not started, or not reachable.
    Unavailable(String),
    UnknownConversation(ConversationId),
    /// What was asked cannot be done, as said.
    Rejected(String),
}

impl fmt::Display for BackendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unavailable(reason) => write!(f, "messaging backend unavailable: {reason}"),
            Self::UnknownConversation(id) => write!(f, "unknown conversation: {id}"),
            Self::Rejected(reason) => f.write_str(reason),
        }
    }
}

impl std::error::Error for BackendError {}
