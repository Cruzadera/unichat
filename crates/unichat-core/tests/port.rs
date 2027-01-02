//! Drives the port with a fake backend: no network, no storage.

use std::sync::{Arc, Mutex};

use unichat_core::{
    AttachmentId, BackendError, ContactId, Conversation, ConversationId, ConversationList,
    DomainEvent, EventSink, Mention, Message, MessageId, MessagingBackend, Network, Notification,
    PageToken, Timestamp, Upload,
};

#[derive(Default)]
struct FakeBackend {
    sink: Mutex<Option<Arc<dyn EventSink>>>,
}

fn conversation() -> Conversation {
    Conversation {
        id: ConversationId::new("t1"),
        network: Network::Telegram,
        name: "Synthetic Chat".into(),
        last_message: None,
        unread_count: 0,
        muted: false,
        is_group: false,
        marked_unread: false,
        avatar: None,
        pinned: Vec::new(),
        members: Default::default(),
    }
}

fn message(body: &str, outgoing: bool) -> Message {
    Message {
        id: MessageId::new("m1"),
        conversation_id: ConversationId::new("t1"),
        sender: ContactId::new("c1"),
        sender_name: "Sam".into(),
        outgoing,
        for_owner: false,
        sent_at: Timestamp::from_millis(1),
        body: body.into(),
        spans: vec![],
        attachments: vec![],
        reactions: vec![],
        reply: None,
        is_text: true,
        edited: false,
        link_preview: None,
        location: None,
        deleted: false,
    }
}

impl MessagingBackend for FakeBackend {
    fn start(&self, events: Arc<dyn EventSink>) -> Result<(), BackendError> {
        events.emit(DomainEvent::ConversationsReplaced(vec![conversation()]));
        *self.sink.lock().unwrap() = Some(events);
        Ok(())
    }

    fn send_file(&self, _: &ConversationId, _: &Upload) -> Result<(), BackendError> {
        Ok(())
    }

    fn forward(&self, _: &Message, _: &ConversationId) -> Result<(), BackendError> {
        Ok(())
    }

    fn edit_text(
        &self,
        _: &ConversationId,
        _: &MessageId,
        _: &str,
        _: &[Mention],
    ) -> Result<(), BackendError> {
        Ok(())
    }

    fn send_text(
        &self,
        id: &ConversationId,
        body: &str,
        _: &[Mention],
        _: Option<&MessageId>,
    ) -> Result<(), BackendError> {
        let sink = self.sink.lock().unwrap();
        let sink = sink
            .as_ref()
            .ok_or_else(|| BackendError::Unavailable("not started".into()))?;
        if *id != conversation().id {
            return Err(BackendError::UnknownConversation(id.clone()));
        }
        sink.emit(DomainEvent::MessageReceived(message(body, true)));
        Ok(())
    }

    fn mark_read(&self, _: &ConversationId, _: bool) -> Result<(), BackendError> {
        Ok(())
    }

    fn mark_unread(&self, _: &ConversationId) -> Result<(), BackendError> {
        Ok(())
    }

    fn set_typing(&self, _: &ConversationId, _: bool) -> Result<(), BackendError> {
        Ok(())
    }

    fn react(&self, _: &ConversationId, _: &MessageId, _: &str) -> Result<(), BackendError> {
        Ok(())
    }

    fn unreact(&self, _: &ConversationId, _: &MessageId) -> Result<(), BackendError> {
        Ok(())
    }

    fn load_media(&self, _: &AttachmentId) -> Result<(), BackendError> {
        Ok(())
    }

    fn load_messages(
        &self,
        id: &ConversationId,
        before: Option<&PageToken>,
    ) -> Result<(), BackendError> {
        let sink = self.sink.lock().unwrap();
        let sink = sink
            .as_ref()
            .ok_or_else(|| BackendError::Unavailable("not started".into()))?;
        sink.emit(DomainEvent::HistoryLoaded {
            conversation_id: id.clone(),
            before: before.cloned(),
            messages: vec![message("Earlier", false)],
            older: None,
        });
        Ok(())
    }

    fn stop(&self) {
        self.sink.lock().unwrap().take();
    }
}

#[test]
fn a_sent_message_comes_back_as_an_event() {
    let backend: Box<dyn MessagingBackend> = Box::new(FakeBackend::default());
    let list = Arc::new(Mutex::new(ConversationList::default()));
    let target = list.clone();
    backend
        .start(Arc::new(move |event: DomainEvent| {
            target.lock().unwrap().apply(&event)
        }))
        .unwrap();

    let id = ConversationId::new("t1");
    backend.send_text(&id, "Hello", &[], None).unwrap();

    let list = list.lock().unwrap();
    let preview = list.conversations()[0].last_message.as_ref().unwrap();
    assert_eq!(preview.text, "Hello");
}

#[test]
fn sending_reports_unknown_conversations_and_stopped_backends() {
    let backend = FakeBackend::default();
    backend.start(Arc::new(|_: DomainEvent| {})).unwrap();
    let unknown = ConversationId::new("nope");
    assert_eq!(
        backend.send_text(&unknown, "Hi", &[], None),
        Err(BackendError::UnknownConversation(unknown.clone()))
    );
    backend.stop();
    assert!(matches!(
        backend.send_text(&unknown, "Hi", &[], None),
        Err(BackendError::Unavailable(_))
    ));
}

#[test]
fn only_incoming_messages_in_unmuted_conversations_notify() {
    let mut chat = conversation();
    let notification = Notification::for_message(&chat, &message("Hi", false)).unwrap();
    assert_eq!(notification.title, "Synthetic Chat");
    assert_eq!(notification.body, "Hi");
    assert_eq!(Notification::for_message(&chat, &message("Hi", true)), None);
    chat.muted = true;
    assert_eq!(
        Notification::for_message(&chat, &message("Hi", false)),
        None
    );
}
