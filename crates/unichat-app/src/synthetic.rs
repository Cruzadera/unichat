//! An in-memory backend with invented conversations.

use std::sync::{
    Arc, Mutex, PoisonError,
    atomic::{AtomicU64, Ordering},
};

use unichat_core::{
    BackendError, ConnectionState, ContactId, Conversation, ConversationId, DomainEvent, EventSink,
    Message, MessageId, MessagePreview, MessagingBackend, Network, Timestamp,
};

pub(crate) struct SyntheticBackend {
    conversations: Vec<Conversation>,
    sink: Mutex<Option<Arc<dyn EventSink>>>,
    sent: AtomicU64,
}

impl SyntheticBackend {
    pub(crate) fn new(conversations: Vec<Conversation>) -> Self {
        Self {
            conversations,
            sink: Mutex::default(),
            sent: AtomicU64::new(0),
        }
    }

    pub(crate) fn sample() -> Self {
        use Network::{Telegram, Unknown, WhatsApp};
        // Name, network, latest message, minutes ago, unread count, muted.
        const SAMPLE: &[(&str, Network, &str, i64, u32, bool)] = &[
            (
                "Rust Study Group",
                Telegram,
                "The borrow checker chapter is next",
                2,
                3,
                false,
            ),
            (
                "María Sample",
                WhatsApp,
                "See you at the station!",
                9,
                1,
                false,
            ),
            (
                "Example Family",
                WhatsApp,
                "Who brings dessert on Sunday?",
                31,
                12,
                true,
            ),
            (
                "Alex Placeholder",
                Telegram,
                "I sent you the draft",
                64,
                0,
                false,
            ),
            (
                "Weekend Hikers",
                WhatsApp,
                "The north trail is open again",
                180,
                0,
                false,
            ),
            (
                "Fedora Fans",
                Telegram,
                "Plasma update landed in testing",
                420,
                48,
                true,
            ),
            (
                "Book Club",
                WhatsApp,
                "Chapter 7 by Thursday, please",
                1_500,
                0,
                false,
            ),
            (
                "Noor Example",
                Telegram,
                "Thanks, that fixed it",
                1_700,
                0,
                false,
            ),
            (
                "Unlabelled Room",
                Unknown,
                "A conversation from an unidentified network",
                2_900,
                0,
                false,
            ),
            (
                "Dentist (fictional)",
                WhatsApp,
                "Your appointment is confirmed",
                4_400,
                0,
                false,
            ),
            (
                "Synth Makers",
                Telegram,
                "New patch in the shared folder",
                7_300,
                5,
                false,
            ),
            (
                "Sam Specimen",
                WhatsApp,
                "Happy birthday!",
                21_000,
                0,
                false,
            ),
            (
                "Old Flatmates",
                WhatsApp,
                "Someone still has my kettle",
                60_000,
                0,
                false,
            ),
        ];
        let now = now();
        let conversations = SAMPLE
            .iter()
            .enumerate()
            .map(
                |(index, &(name, network, text, minutes_ago, unread_count, muted))| Conversation {
                    id: ConversationId::new(format!("synthetic-{index}")),
                    network,
                    name: name.into(),
                    last_message: Some(MessagePreview {
                        text: text.into(),
                        sent_at: Timestamp::from_millis(now.as_millis() - minutes_ago * 60_000),
                    }),
                    unread_count,
                    muted,
                },
            )
            .collect();
        Self::new(conversations)
    }
}

fn now() -> Timestamp {
    Timestamp::from_millis(jiff::Timestamp::now().as_millisecond())
}

impl MessagingBackend for SyntheticBackend {
    fn start(&self, events: Arc<dyn EventSink>) -> Result<(), BackendError> {
        events.emit(DomainEvent::ConnectionChanged(ConnectionState::Connected));
        events.emit(DomainEvent::ConversationsReplaced(
            self.conversations.clone(),
        ));
        *self.sink.lock().unwrap_or_else(PoisonError::into_inner) = Some(events);
        Ok(())
    }

    fn send_text(&self, conversation: &ConversationId, body: &str) -> Result<(), BackendError> {
        let sink = self.sink.lock().unwrap_or_else(PoisonError::into_inner);
        let sink = sink
            .as_ref()
            .ok_or_else(|| BackendError::Unavailable("not started".into()))?;
        if !self.conversations.iter().any(|c| c.id == *conversation) {
            return Err(BackendError::UnknownConversation(conversation.clone()));
        }
        let number = self.sent.fetch_add(1, Ordering::Relaxed);
        sink.emit(DomainEvent::MessageReceived(Message {
            id: MessageId::new(format!("synthetic-sent-{number}")),
            conversation_id: conversation.clone(),
            sender: ContactId::new("synthetic-owner"),
            outgoing: true,
            sent_at: now(),
            body: body.into(),
            attachments: Vec::new(),
            reactions: Vec::new(),
        }));
        Ok(())
    }

    fn stop(&self) {
        self.sink
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
    }
}
