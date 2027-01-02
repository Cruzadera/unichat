//! An in-memory backend with invented conversations.

use std::sync::{
    Arc, Mutex, PoisonError,
    atomic::{AtomicU64, Ordering},
};

use unichat_core::{
    Attachment, AttachmentId, AttachmentKind, BackendError, Change, ChangeKind, ConnectionState,
    ContactId, Conversation, ConversationId, DomainEvent, EventSink, LinkPreview, Member, Mention,
    Message, MessageId, MessagePreview, MessagingBackend, Network, PageToken, Pinned, Reaction,
    Reply, Span, SpanStyle, Timestamp, Upload,
};

const OWNER: &str = "synthetic-owner";
const HISTORY_SIZE: usize = 130;
const PAGE_SIZE: usize = 50;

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

    fn conversation(&self, id: &ConversationId) -> Result<&Conversation, BackendError> {
        self.conversations
            .iter()
            .find(|conversation| conversation.id == *id)
            .ok_or_else(|| BackendError::UnknownConversation(id.clone()))
    }

    pub(crate) fn sample() -> Self {
        Self::new(Self::sample_conversations())
    }

    pub(crate) fn sample_conversations() -> Vec<Conversation> {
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
        SAMPLE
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
                    is_group: GROUPS.contains(&name),
                    marked_unread: false,
                    avatar: (index == 1).then(|| AttachmentId::new("mxc://synthetic.test/avatar")),
                    // A direct chat and a group, each with a pin.
                    members: if GROUPS.contains(&name) {
                        members()
                    } else {
                        Default::default()
                    },
                    pinned: match index {
                        1 | 2 => vec![Pinned {
                            id: MessageId::new("synthetic-pin"),
                            sender_name: "María Sample".into(),
                            text: "The address is 1 Example Street, the second door on the left after the bakery".into(),
                        }],
                        _ => Vec::new(),
                    },
                },
            )
            .collect()
    }
}

/// The people of every synthetic group.
fn members() -> Arc<[Member]> {
    [
        (
            "@whatsapp_34600000001:synthetic.test",
            "María Sample",
            Some("34600000001"),
        ),
        (
            "@whatsapp_34600000002:synthetic.test",
            "Sam Specimen",
            Some("34600000002"),
        ),
        ("@telegram_3:synthetic.test", "Ana Example", None),
    ]
    .into_iter()
    .map(|(id, name, phone)| Member {
        id: ContactId::new(id),
        name: name.into(),
        phone: phone.map(Into::into),
    })
    .collect()
}

/// A sent text as the server returns it: the people it names are links.
fn mention_spans(body: &str, mentions: &[Mention]) -> Vec<Span> {
    if mentions.is_empty() {
        return Vec::new();
    }
    let plain = |text: &str| Span {
        text: text.into(),
        ..Span::default()
    };
    let mut spans = Vec::new();
    let mut written = 0;
    for mention in mentions {
        spans.push(plain(&body[written..mention.range.start]));
        spans.push(Span {
            text: body[mention.range.start + 1..mention.range.end].into(),
            link: Some(format!("https://matrix.to/#/{}", mention.user).into()),
            ..Span::default()
        });
        written = mention.range.end;
    }
    spans.push(plain(&body[written..]));
    spans.retain(|span| !span.text.is_empty());
    spans
}

/// The conversations with more than one other person.
const GROUPS: [&str; 7] = [
    "Rust Study Group",
    "Example Family",
    "Weekend Hikers",
    "Fedora Fans",
    "Book Club",
    "Synth Makers",
    "Old Flatmates",
];

/// Invented messages ending with the conversation's latest one.
fn history(conversation: &Conversation) -> Vec<Message> {
    const LINES: [&str; 6] = [
        "Are we still on for tomorrow?",
        "Yes, same place as usual.",
        "I will bring the notes.",
        "The page is at https://example.test/notes",
        "Sounds good.",
        "Running a bit late, start without me.",
    ];
    let Some(last) = &conversation.last_message else {
        return Vec::new();
    };
    (0..HISTORY_SIZE)
        .rev()
        .map(|age| {
            let outgoing = age % 3 == 1;
            let sender = if outgoing {
                OWNER
            } else if GROUPS.contains(&conversation.name.as_str()) {
                ["Noor Example", "Sam Specimen"][age / 7 % 2]
            } else {
                &conversation.name
            };
            let mut message = Message {
                id: MessageId::new(format!("{}-{age}", conversation.id)),
                conversation_id: conversation.id.clone(),
                sender: ContactId::new(sender),
                sender_name: sender.into(),
                outgoing,
                for_owner: false,
                sent_at: Timestamp::from_millis(
                    last.sent_at.as_millis() - age as i64 * 47 * 60_000,
                ),
                body: LINES[age % LINES.len()].into(),
                spans: Vec::new(),
                attachments: Vec::new(),
                reactions: Vec::new(),
                reply: None,
                is_text: true,
                edited: false,
                link_preview: None,
                location: None,
                deleted: false,
            };
            match age {
                0 => message.body.clone_from(&last.text),
                3 => format_text(&mut message),
                5 => attach(
                    &mut message,
                    AttachmentKind::Image,
                    "photo.jpg",
                    "A caption",
                ),
                7 => attach(
                    &mut message,
                    AttachmentKind::Voice(VOICE_SECONDS),
                    VOICE_NOTE,
                    "",
                ),
                8 => message.body = "This invented message goes on. ".repeat(30),
                11 => attach(&mut message, AttachmentKind::File, "notes.pdf", ""),
                1 => message.reply = Some(reply_to(conversation, 2)),
                2 => message.edited = true,
                4 => message.reactions = reactions(&conversation.name),
                9 => message.link_preview = Some(notes_preview()),
                _ => {}
            }
            message
        })
        .collect()
}

fn format_text(message: &mut Message) {
    let bold = SpanStyle {
        bold: true,
        ..SpanStyle::default()
    };
    let italic = SpanStyle {
        italic: true,
        ..SpanStyle::default()
    };
    let code = SpanStyle {
        code: true,
        ..SpanStyle::default()
    };
    let link = Some(Arc::from("https://example.test/tickets"));
    message.spans = [
        ("Do ", SpanStyle::default(), None),
        ("not", bold, None),
        (" forget ", SpanStyle::default(), None),
        ("the", italic, None),
        (" ", SpanStyle::default(), None),
        ("tickets", SpanStyle::default(), link),
        (": run ", SpanStyle::default(), None),
        ("cargo test", code, None),
    ]
    .map(|(text, style, link)| Span {
        text: text.into(),
        style,
        link,
    })
    .into();
    message.body = message
        .spans
        .iter()
        .map(|span| span.text.as_str())
        .collect();
}

fn attach(message: &mut Message, kind: AttachmentKind, file_name: &str, caption: &str) {
    message.body = caption.into();
    message.attachments.push(Attachment {
        id: AttachmentId::new(format!("synthetic-{file_name}")),
        kind,
        file_name: file_name.into(),
        size_bytes: Some(2048),
        preview: None,
    });
}

/// What a network would attach about the invented page.
fn notes_preview() -> LinkPreview {
    LinkPreview {
        address: "https://example.test/notes".into(),
        title: "Notes for tomorrow".into(),
        description: "An invented page, to show the card a link gets.".into(),
        image: Some(AttachmentId::new("synthetic-preview.png")),
    }
}

fn now() -> Timestamp {
    Timestamp::from_millis(jiff::Timestamp::now().as_millisecond())
}

/// An answer to the message `age` places back from the newest.
fn reply_to(conversation: &Conversation, age: usize) -> Reply {
    Reply {
        to: MessageId::new(format!("{}-{age}", conversation.id)),
        quote: None,
    }
}

/// Invented reactions, one of them the owner's.
fn reactions(name: &str) -> Vec<Reaction> {
    [
        (OWNER, "👍", true),
        (name, "👍", false),
        (name, "🎉", false),
    ]
    .map(|(sender, emoji, outgoing)| Reaction {
        ids: vec![MessageId::new(format!("synthetic-{sender}-{emoji}"))],
        sender: ContactId::new(sender),
        sender_name: sender.into(),
        outgoing,
        emoji: emoji.into(),
    })
    .into()
}

impl SyntheticBackend {
    /// Reports a change of the owner as a network would.
    fn change(
        &self,
        conversation: &ConversationId,
        target: &MessageId,
        kind: ChangeKind,
    ) -> Result<(), BackendError> {
        let sink = self.sink.lock().unwrap_or_else(PoisonError::into_inner);
        let sink = sink
            .as_ref()
            .ok_or_else(|| BackendError::Unavailable("not started".into()))?;
        self.conversation(conversation)?;
        let number = self.sent.fetch_add(1, Ordering::Relaxed);
        sink.emit(DomainEvent::MessageChanged {
            conversation_id: conversation.clone(),
            change: Change {
                id: MessageId::new(format!("synthetic-change-{number}")),
                target: target.clone(),
                sender: ContactId::new(OWNER),
                sent_at: now(),
                kind,
            },
        });
        Ok(())
    }
}

const VOICE_NOTE: &str = "voice-note.wav";
const VOICE_SECONDS: u32 = 12;

/// An invented voice note: soft tones that come and go, as a WAV file.
fn voice_note() -> Vec<u8> {
    const RATE: u32 = 16_000;
    let samples = VOICE_SECONDS * RATE;
    let mut bytes = Vec::new();
    bytes.extend(b"RIFF");
    bytes.extend((36 + samples * 2).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16_u32.to_le_bytes());
    // Uncompressed, one channel.
    bytes.extend(1_u16.to_le_bytes());
    bytes.extend(1_u16.to_le_bytes());
    bytes.extend(RATE.to_le_bytes());
    bytes.extend((RATE * 2).to_le_bytes());
    bytes.extend(2_u16.to_le_bytes());
    bytes.extend(16_u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend((samples * 2).to_le_bytes());
    for n in 0..samples {
        // A syllable every third of a second, each at its own pitch.
        let (syllable, into) = (n / (RATE / 3), n % (RATE / 3));
        let pitch = 180.0 + f64::from(syllable * 37 % 120);
        let swell = (f64::from(into) / f64::from(RATE / 3) * std::f64::consts::PI).sin();
        let wave = (f64::from(n) / f64::from(RATE) * pitch * std::f64::consts::TAU).sin();
        bytes.extend(((wave * swell * 5_000.0) as i16).to_le_bytes());
    }
    bytes
}

/// An invented picture: two bands of colour.
fn picture() -> Vec<u8> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    let picture = image::RgbImage::from_fn(320, 200, |_, y| {
        image::Rgb(if y < 120 {
            [70, 110, 160]
        } else {
            [90, 140, 80]
        })
    });
    // Writing to memory cannot fail; an empty picture says so if it did.
    let _ = picture.write_to(&mut bytes, image::ImageFormat::Png);
    bytes.into_inner()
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

    fn send_file(
        &self,
        conversation: &ConversationId,
        upload: &Upload,
    ) -> Result<(), BackendError> {
        self.conversation(conversation)?;
        let sink = self.sink.lock().unwrap_or_else(PoisonError::into_inner);
        let sink = sink
            .as_ref()
            .ok_or_else(|| BackendError::Unavailable("not started".into()))?;
        // Nothing is read or sent: there is nowhere to send it.
        sink.emit(DomainEvent::FileSent {
            conversation_id: conversation.clone(),
            upload: upload.clone(),
        });
        Ok(())
    }

    fn forward(&self, message: &Message, to: &ConversationId) -> Result<(), BackendError> {
        let sink = self.sink.lock().unwrap_or_else(PoisonError::into_inner);
        let sink = sink
            .as_ref()
            .ok_or_else(|| BackendError::Unavailable("not started".into()))?;
        self.conversation(to)?;
        let number = self.sent.fetch_add(1, Ordering::Relaxed);
        sink.emit(DomainEvent::MessageReceived(Message {
            id: MessageId::new(format!("synthetic-sent-{number}")),
            conversation_id: to.clone(),
            sender: ContactId::new(OWNER),
            sender_name: "Synthetic owner".into(),
            outgoing: true,
            for_owner: false,
            sent_at: now(),
            reactions: Vec::new(),
            reply: None,
            edited: false,
            ..message.clone()
        }));
        Ok(())
    }

    fn edit_text(
        &self,
        conversation: &ConversationId,
        message: &MessageId,
        body: &str,
        mentions: &[Mention],
    ) -> Result<(), BackendError> {
        let kind = ChangeKind::Edit {
            body: body.into(),
            spans: mention_spans(body, mentions),
            preview: None,
            hidden: false,
            location: None,
        };
        self.change(conversation, message, kind)
    }

    fn send_text(
        &self,
        conversation: &ConversationId,
        body: &str,
        mentions: &[Mention],
        reply_to: Option<&MessageId>,
    ) -> Result<(), BackendError> {
        let sink = self.sink.lock().unwrap_or_else(PoisonError::into_inner);
        let sink = sink
            .as_ref()
            .ok_or_else(|| BackendError::Unavailable("not started".into()))?;
        self.conversation(conversation)?;
        let number = self.sent.fetch_add(1, Ordering::Relaxed);
        sink.emit(DomainEvent::MessageReceived(Message {
            id: MessageId::new(format!("synthetic-sent-{number}")),
            conversation_id: conversation.clone(),
            sender: ContactId::new(OWNER),
            sender_name: "Synthetic owner".into(),
            outgoing: true,
            for_owner: false,
            sent_at: now(),
            body: body.into(),
            spans: mention_spans(body, mentions),
            attachments: Vec::new(),
            reactions: Vec::new(),
            reply: reply_to.map(|to| Reply {
                to: to.clone(),
                quote: None,
            }),
            is_text: true,
            edited: false,
            link_preview: None,
            location: None,
            deleted: false,
        }));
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

    fn react(
        &self,
        conversation: &ConversationId,
        message: &MessageId,
        emoji: &str,
    ) -> Result<(), BackendError> {
        let kind = ChangeKind::Reaction {
            emoji: emoji.into(),
            sender_name: "Synthetic owner".into(),
            outgoing: true,
        };
        self.change(conversation, message, kind)
    }

    fn unreact(
        &self,
        conversation: &ConversationId,
        reaction: &MessageId,
    ) -> Result<(), BackendError> {
        self.change(conversation, reaction, ChangeKind::Removal)
    }

    fn load_media(&self, attachment: &AttachmentId) -> Result<(), BackendError> {
        let sink = self.sink.lock().unwrap_or_else(PoisonError::into_inner);
        let sink = sink
            .as_ref()
            .ok_or_else(|| BackendError::Unavailable("not started".into()))?;
        let bytes = if attachment.as_str().ends_with(VOICE_NOTE) {
            voice_note()
        } else {
            picture()
        };
        sink.emit(DomainEvent::MediaLoaded {
            attachment: attachment.clone(),
            bytes: bytes.into(),
        });
        Ok(())
    }

    fn load_messages(
        &self,
        id: &ConversationId,
        before: Option<&PageToken>,
    ) -> Result<(), BackendError> {
        let sink = self.sink.lock().unwrap_or_else(PoisonError::into_inner);
        let sink = sink
            .as_ref()
            .ok_or_else(|| BackendError::Unavailable("not started".into()))?;
        let conversation = self.conversation(id)?;
        let mut messages = history(conversation);
        // A token is the number of messages before the page it asks for.
        let end = before
            .and_then(|token| token.as_str().parse().ok())
            .map_or(messages.len(), |end: usize| end.min(messages.len()));
        let start = end.saturating_sub(PAGE_SIZE);
        messages.truncate(end);
        sink.emit(DomainEvent::HistoryLoaded {
            conversation_id: id.clone(),
            before: before.cloned(),
            messages: messages.split_off(start),
            older: (start > 0).then(|| PageToken::new(start.to_string())),
        });
        Ok(())
    }

    fn stop(&self) {
        self.sink
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    #[test]
    fn the_history_pages_back_over_every_kind_of_message() {
        let backend = SyntheticBackend::sample();
        let (sender, events) = mpsc::channel();
        backend
            .start(Arc::new(move |event: DomainEvent| {
                let _ = sender.send(event);
            }))
            .unwrap();
        let id = ConversationId::new("synthetic-1");

        let mut before = None;
        let mut all = Vec::new();
        let mut pages = 0;
        loop {
            backend.load_messages(&id, before.as_ref()).unwrap();
            let Some(DomainEvent::HistoryLoaded {
                mut messages,
                older,
                ..
            }) = events.try_iter().last()
            else {
                panic!("no page came");
            };
            pages += 1;
            messages.append(&mut all);
            all = messages;
            match older {
                Some(older) => before = Some(older),
                None => break,
            }
        }

        assert!(pages >= 3, "{pages} pages");
        assert!(all.is_sorted_by_key(|message| message.sent_at));
        assert_eq!(all.last().unwrap().body, "See you at the station!");
        assert!(all.iter().any(|m| m.outgoing) && all.iter().any(|m| !m.outgoing));
        assert!(all.iter().any(|m| m.body.len() > 500));
        assert!(all.iter().any(|m| !m.attachments.is_empty()));
        // The voice note is a real one, as long as it says.
        let heard = unichat_audio::decode(&voice_note()).unwrap();
        assert!(
            all.iter()
                .flat_map(|m| &m.attachments)
                .any(|a| { a.kind == AttachmentKind::Voice(heard.duration().as_secs() as u32) })
        );
        let spans: Vec<_> = all.iter().flat_map(|m| &m.spans).collect();
        assert!(spans.iter().any(|span| span.link.is_some()));
        assert!(spans.iter().any(|span| span.style.bold));
        // The readable text of a formatted message is its spans' text.
        for message in all.iter().filter(|m| !m.spans.is_empty()) {
            let text: String = message.spans.iter().map(|s| s.text.as_str()).collect();
            assert_eq!(text, message.body);
        }
    }
}
