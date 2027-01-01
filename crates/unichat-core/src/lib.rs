//! UniChat's domain model and the port that messaging backends implement.
//!
//! This crate performs no I/O and knows nothing about Matrix or the interface.

mod alerts;
mod conversation_list;
mod mention;
mod model;
mod port;
mod profile;
mod provisioning;
mod secret;
mod timeline;

pub use alerts::{Cue, RepeatLimit, Throttle, cue};
pub use conversation_list::ConversationList;
pub use mention::{Member, Mention, matching, mention_query, mentions_in, rebase_mentions};
pub use model::{
    Attachment, AttachmentId, AttachmentKind, Change, ChangeKind, Contact, ContactId, Conversation,
    ConversationId, DELETED_TEXT, LinkPreview, Location, Message, MessageId, MessagePreview,
    Network, Notification, PageToken, Pinned, Position, Quote, Reaction, Reply, Span, SpanStyle,
    Timestamp,
};
pub use port::{
    BackendError, ConnectionState, DomainEvent, EventSink, MessagingBackend, UPLOAD_LIMIT, Upload,
};
pub use profile::{Profile, Profiles};
pub use provisioning::{
    ChatNetwork, LoginAttempt, LoginDisplay, LoginField, LoginFieldKind, LoginFlow, LoginStep,
    NetworkAccount, NetworkSetup,
};
pub use secret::{Secret, SecretStore, SecretStoreError};
pub use timeline::{Load, MAX_MESSAGES, Timeline};
