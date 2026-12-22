use std::fmt;

macro_rules! string_id {
    ($($(#[$doc:meta])* $name:ident),+ $(,)?) => {$(
        $(#[$doc])*
        #[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(String);

        impl $name {
            pub fn new(value: impl Into<String>) -> Self {
                Self(value.into())
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }
    )+};
}

string_id! {
    /// Opaque conversation identifier, assigned by the backend.
    ConversationId,
    /// Opaque message identifier, assigned by the backend.
    MessageId,
    /// Opaque contact identifier, assigned by the backend.
    ContactId,
    /// Opaque attachment identifier, assigned by the backend.
    AttachmentId,
}

/// The messaging network a conversation comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Network {
    WhatsApp,
    Telegram,
    /// The backend could not tell. Shown without a network badge, never guessed.
    Unknown,
}

/// Milliseconds since the Unix epoch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Timestamp(i64);

impl Timestamp {
    pub const fn from_millis(millis: i64) -> Self {
        Self(millis)
    }

    pub const fn as_millis(self) -> i64 {
        self.0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Contact {
    pub id: ContactId,
    pub network: Network,
    pub display_name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conversation {
    pub id: ConversationId,
    pub network: Network,
    pub name: String,
    pub last_message: Option<MessagePreview>,
    pub unread_count: u32,
    pub muted: bool,
}

/// The latest message as the conversation list shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessagePreview {
    pub text: String,
    pub sent_at: Timestamp,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub id: MessageId,
    pub conversation_id: ConversationId,
    pub sender: ContactId,
    /// Whether the account owner sent it, from any device.
    pub outgoing: bool,
    pub sent_at: Timestamp,
    pub body: String,
    pub attachments: Vec<Attachment>,
    pub reactions: Vec<Reaction>,
}

impl Message {
    /// The body or, when it is blank, the first attachment's file name.
    pub fn preview(&self) -> MessagePreview {
        let text = if self.body.trim().is_empty() {
            self.attachments
                .first()
                .map(|attachment| attachment.file_name.clone())
                .unwrap_or_default()
        } else {
            self.body.clone()
        };
        MessagePreview {
            text,
            sent_at: self.sent_at,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AttachmentKind {
    Image,
    Video,
    Audio,
    File,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attachment {
    pub id: AttachmentId,
    pub kind: AttachmentKind,
    pub file_name: String,
    pub size_bytes: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reaction {
    pub sender: ContactId,
    pub emoji: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notification {
    pub conversation_id: ConversationId,
    pub network: Network,
    pub title: String,
    pub body: String,
}

impl Notification {
    /// The notification a new message deserves, or `None` for the owner's own
    /// messages and muted conversations.
    pub fn for_message(conversation: &Conversation, message: &Message) -> Option<Self> {
        (!message.outgoing && !conversation.muted).then(|| Self {
            conversation_id: conversation.id.clone(),
            network: conversation.network,
            title: conversation.name.clone(),
            body: message.preview().text,
        })
    }
}
