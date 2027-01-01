use unichat_core::{
    Attachment, AttachmentId, AttachmentKind, ContactId, ConversationId, Message, MessageId,
    Network, Timestamp,
};

const SENT: i64 = 1_000_000;

fn own() -> Message {
    Message {
        id: MessageId::new("$1"),
        conversation_id: ConversationId::new("room"),
        sender: ContactId::new("owner"),
        sender_name: "Owner".into(),
        outgoing: true,
        for_owner: false,
        sent_at: Timestamp::from_millis(SENT),
        body: "Synthetic".into(),
        spans: Vec::new(),
        attachments: Vec::new(),
        reactions: Vec::new(),
        reply: None,
        is_text: true,
        edited: false,
        link_preview: None,
        location: None,
        deleted: false,
    }
}

fn after(minutes: i64) -> Timestamp {
    Timestamp::from_millis(SENT + minutes * 60_000)
}

#[test]
fn only_the_owners_own_texts_can_be_edited() {
    let can = |message: &Message| message.can_edit(Network::Telegram, after(1));
    assert!(can(&own()));

    let mut other = own();
    other.outgoing = false;
    assert!(!can(&other));

    let mut deleted = own();
    deleted.deleted = true;
    assert!(!can(&deleted));

    let mut file = own();
    file.attachments.push(Attachment {
        id: AttachmentId::new("mxc://synthetic/file"),
        kind: AttachmentKind::File,
        file_name: "notes.txt".into(),
        size_bytes: None,
        preview: None,
    });
    assert!(!can(&file));

    let mut poll = own();
    poll.is_text = false;
    assert!(!can(&poll));

    let mut empty = own();
    empty.body.clear();
    assert!(!can(&empty));
}

#[test]
fn whatsapp_takes_edits_for_a_quarter_of_an_hour() {
    assert!(own().can_edit(Network::WhatsApp, after(14)));
    assert!(!own().can_edit(Network::WhatsApp, after(15)));
    // Others say so themselves, if at all.
    assert!(own().can_edit(Network::Telegram, after(60 * 24 * 30)));
    assert!(own().can_edit(Network::Unknown, after(60 * 24 * 30)));
}
