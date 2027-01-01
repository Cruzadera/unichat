use std::{fmt, sync::Arc};

use crate::Member;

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
    /// Where an older page of a conversation's history starts, assigned by the
    /// backend.
    PageToken,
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
    /// More people than the owner and one other are in it.
    pub is_group: bool,
    /// `unread_count` is only the owner's mark: nothing new is waiting.
    pub marked_unread: bool,
    /// Its picture, fetched like any other media.
    pub avatar: Option<AttachmentId>,
    /// Its pinned messages, the latest pin last.
    pub pinned: Vec<Pinned>,
    /// Who can be mentioned in it. Empty outside groups.
    pub members: Arc<[Member]>,
}

/// A pinned message, as much as is shown without loading it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pinned {
    pub id: MessageId,
    /// Empty when the backend does not say.
    pub sender_name: String,
    pub text: String,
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
    /// The sender's name, as the backend knows it.
    pub sender_name: String,
    /// Whether the account owner sent it, from any device.
    pub outgoing: bool,
    /// It mentions the owner or answers one of their messages.
    pub for_owner: bool,
    pub sent_at: Timestamp,
    /// The text as readable plain text.
    pub body: String,
    /// The text with its formatting. Empty for unformatted messages.
    pub spans: Vec<Span>,
    pub attachments: Vec<Attachment>,
    /// The place the message shares.
    pub location: Option<Location>,
    pub reactions: Vec<Reaction>,
    /// The message this one answers.
    pub reply: Option<Reply>,
    /// A plain text, the only kind whose text can be replaced.
    pub is_text: bool,
    /// The text is not the one first sent.
    pub edited: bool,
    /// What the network says about the page behind a link of the text.
    pub link_preview: Option<LinkPreview>,
    /// It was deleted: nothing of its content is kept.
    pub deleted: bool,
}

/// What the network attached to a message about a page its text links to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkPreview {
    /// The address the network read, which may be written otherwise in the
    /// text.
    pub address: String,
    pub title: String,
    pub description: String,
    /// A picture of the page, fetched like any other media.
    pub image: Option<AttachmentId>,
}

/// How long WhatsApp lets a sent message be edited.
const WHATSAPP_EDIT_MILLIS: i64 = 15 * 60 * 1000;

/// The text that stands for a deleted message.
pub const DELETED_TEXT: &str = "This message was deleted";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reply {
    pub to: MessageId,
    /// Absent while the answered message is not known.
    pub quote: Option<Quote>,
}

/// What a reply shows of the message it answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Quote {
    pub sender_name: String,
    pub outgoing: bool,
    pub text: String,
}

/// Something done to a message after it was sent. It may be known before the
/// message itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    /// Its own id, by which it can be taken back.
    pub id: MessageId,
    pub target: MessageId,
    pub sender: ContactId,
    pub sent_at: Timestamp,
    pub kind: ChangeKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChangeKind {
    /// Only its sender can replace a message's text.
    Edit {
        body: String,
        spans: Vec<Span>,
        preview: Option<LinkPreview>,
        /// Nothing anyone wrote changed, as when a preview arrives late.
        hidden: bool,
        /// The new place, when a shared location is what was edited.
        location: Option<Location>,
    },
    Reaction {
        emoji: String,
        sender_name: String,
        outgoing: bool,
    },
    /// Takes back a message, a reaction or an edit.
    Removal,
    /// The network did not take the edit `target`, so it does not count. It
    /// takes back nothing else.
    Refusal,
}

impl Message {
    /// Whether the owner can still edit this message of a conversation of
    /// `network`.
    pub fn can_edit(&self, network: Network, now: Timestamp) -> bool {
        // The other networks' limits depend on the chat: they say so themselves.
        let in_time = network != Network::WhatsApp
            || now.as_millis().saturating_sub(self.sent_at.as_millis()) < WHATSAPP_EDIT_MILLIS;
        self.outgoing
            && self.is_text
            && !self.deleted
            && self.attachments.is_empty()
            && !self.body.trim().is_empty()
            && in_time
    }

    /// The body or, when it is blank, the first attachment's file name.
    pub fn preview(&self) -> MessagePreview {
        let text = if let Some(location) = &self.location {
            location.label()
        } else if self.body.trim().is_empty() {
            self.attachments
                .first()
                .map(|attachment| match attachment.kind {
                    AttachmentKind::Sticker => "Sticker".into(),
                    AttachmentKind::Voice(_) => "Voice message".into(),
                    _ => attachment.file_name.clone(),
                })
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

/// A place shared in a conversation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Location {
    /// Absent when what was sent cannot be read.
    pub position: Option<Position>,
    /// Empty when the message does not say.
    pub name: String,
    /// Empty when the message does not say.
    pub address: String,
    /// Shared while the sender moves.
    pub live: bool,
    /// The picture of the map the sender's app sent with it. Maps are never
    /// fetched from elsewhere: that would tell their provider the place.
    pub preview: Option<AttachmentId>,
}

impl Location {
    /// What the conversation list, notifications and quotes say of it.
    pub fn label(&self) -> String {
        match (self.live, self.name.as_str()) {
            (true, _) => "Live location".into(),
            (false, "") => "Location".into(),
            (false, name) => format!("Location: {name}"),
        }
    }
}

/// A point on Earth.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Position {
    /// In millionths of a degree.
    latitude: i32,
    longitude: i32,
}

impl Position {
    /// `None` for what is not a point on Earth.
    pub fn new(latitude: f64, longitude: f64) -> Option<Self> {
        let millionths = |degrees: f64, most: f64| {
            // Neither infinities nor NaN are within any limit.
            (degrees.abs() <= most).then(|| (degrees * 1e6).round() as i32)
        };
        Some(Self {
            latitude: millionths(latitude, 90.0)?,
            longitude: millionths(longitude, 180.0)?,
        })
    }

    pub fn latitude(self) -> f64 {
        f64::from(self.latitude) / 1e6
    }

    pub fn longitude(self) -> f64 {
        f64::from(self.longitude) / 1e6
    }
}

/// A run of text with one style.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    pub style: SpanStyle,
    /// The address the text leads to.
    pub link: Option<Arc<str>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SpanStyle {
    pub bold: bool,
    pub italic: bool,
    pub strikethrough: bool,
    pub code: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AttachmentKind {
    Image,
    Video,
    Audio,
    File,
    /// A picture sent on its own, without a bubble.
    Sticker,
    /// A recording made to be listened to, with its length in seconds.
    Voice(u32),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attachment {
    pub id: AttachmentId,
    pub kind: AttachmentKind,
    pub file_name: String,
    pub size_bytes: Option<u64>,
    /// A still picture of it, loaded like any other.
    pub preview: Option<AttachmentId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reaction {
    /// The events that made it, to take it back. The same emoji sent twice
    /// shows once.
    pub ids: Vec<MessageId>,
    pub sender: ContactId,
    pub sender_name: String,
    /// Whether the account owner reacted.
    pub outgoing: bool,
    pub emoji: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notification {
    pub conversation_id: ConversationId,
    pub network: Network,
    /// The message announced.
    pub message_id: MessageId,
    pub title: String,
    pub body: String,
}

impl Notification {
    /// The notification a new message deserves, or `None` for the owner's own
    /// messages and muted conversations.
    pub fn for_message(conversation: &Conversation, message: &Message) -> Option<Self> {
        (!message.outgoing && !conversation.muted).then(|| {
            let text = message.preview().text;
            Self {
                conversation_id: conversation.id.clone(),
                network: conversation.network,
                message_id: message.id.clone(),
                title: conversation.name.clone(),
                // In a group the title does not say who wrote.
                body: if conversation.is_group {
                    format!("{}: {text}", message.sender_name)
                } else {
                    text
                },
            }
        })
    }
}
