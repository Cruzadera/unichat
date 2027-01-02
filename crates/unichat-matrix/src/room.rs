//! Turns Matrix room events into domain values.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Deserialize;
use serde_json::Value;
use unichat_core::{
    Attachment, AttachmentId, AttachmentKind, BackendError, Change, ChangeKind, ContactId,
    Conversation, ConversationId, DELETED_TEXT, DomainEvent, LinkPreview, Location, Member,
    Mention, Message, MessageId, MessagePreview, Network, Pinned, Reply, Timestamp, mentions_in,
};

use crate::{
    api::JoinedRoom,
    forward, html, location,
    unread::{Kind, Unread},
};

/// What is known about a joined room.
#[derive(Default)]
pub(crate) struct Room {
    name: String,
    alias: String,
    /// Display names, by user ID.
    members: BTreeMap<String, String>,
    /// Those of `members` who are no longer in the room.
    gone: BTreeSet<String>,
    /// Who can be mentioned, kept so that it is not listed at every look.
    mentionable: Arc<[Member]>,
    /// The room's picture, and those of its members.
    avatar: Option<String>,
    faces: BTreeMap<String, String>,
    pinned: Vec<Pinned>,
    heroes: Vec<String>,
    /// How many have joined.
    joined: u64,
    /// The owner's latest messages, to tell replies to them.
    own: VecDeque<MessageId>,
    /// The owner's latest edits, to report the one the network refuses.
    edits: VecDeque<OwnEdit>,
    /// The owner's latest forwards, for the same.
    forwards: VecDeque<MessageId>,
    /// The network each bridge event names, by event type and state key.
    bridges: BTreeMap<(String, String), Network>,
    is_space: bool,
    last_message: Option<MessagePreview>,
    /// What the preview follows: the message it shows.
    latest: Option<Latest>,
    pub(crate) unread: Unread,
    /// From `com.beeper.mute`: when it ends, -1 for never, 0 when not muted.
    muted_until: i64,
}

/// The most characters kept of a preview's title or description.
const PREVIEW_TEXT: usize = 300;

/// The most of the owner's messages remembered in a room.
const OWN_KEPT: usize = 200;

/// Whether a mute that ends at `until`, in milliseconds, still holds.
fn muted(until: i64) -> bool {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as i64);
    until == -1 || until > now
}

struct OwnEdit {
    id: MessageId,
    /// The message it replaces the text of.
    message: MessageId,
    body: String,
    mentions: Vec<Mention>,
}

/// The latest message, as far as the preview needs it.
struct Latest {
    id: MessageId,
    sender: ContactId,
    text: String,
    /// The edits standing, oldest first, by their own ids.
    edits: Vec<(MessageId, String)>,
    deleted: bool,
}

/// What one sync response brought for a room.
pub(crate) struct Received {
    pub(crate) messages: Vec<Message>,
    /// Edits, reactions and removals.
    pub(crate) changes: Vec<Change>,
    /// The edits and forwards of the owner that turn out to have failed.
    pub(crate) failed: Vec<DomainEvent>,
    /// The server sent the room from its beginning, so old messages may be
    /// among the received ones.
    pub(crate) is_whole_room: bool,
    /// Who else is writing now, when it changed.
    pub(crate) typing: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct Event {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    event_id: String,
    #[serde(default)]
    sender: String,
    #[serde(default)]
    origin_server_ts: i64,
    state_key: Option<String>,
    /// The event a redaction takes back.
    redacts: Option<String>,
    #[serde(default)]
    content: Value,
}

impl Room {
    pub(crate) fn receive(&mut self, id: &str, update: JoinedRoom, owner: &str) -> Received {
        let mut people_changed = update.summary.heroes.is_some() || update.summary.joined.is_some();
        if let Some(heroes) = update.summary.heroes {
            self.heroes = heroes;
        }
        if let Some(joined) = update.summary.joined {
            self.joined = joined;
        }
        let mut received = Received {
            messages: Vec::new(),
            changes: Vec::new(),
            failed: Vec::new(),
            is_whole_room: false,
            typing: None,
        };
        let raw = update.state.events.into_iter();
        for event in events(raw.chain(update.timeline.events).collect()) {
            if let Some(key) = &event.state_key {
                received.is_whole_room |= event.kind == "m.room.create";
                people_changed |= event.kind == "m.room.member";
                self.set_state(&event.kind, key, &event.content);
                continue;
            }
            let message = message(id, &event, owner, &self.members);
            let kind = match &message {
                Some(message) if message.outgoing => Kind::Own,
                Some(_) => Kind::Message,
                None => Kind::Other,
            };
            self.unread
                .event(&event.event_id, event.origin_server_ts, kind);
            if let Some(mut message) = message {
                if message.outgoing {
                    if self.own.len() == OWN_KEPT {
                        self.own.pop_front();
                    }
                    self.own.push_back(message.id.clone());
                } else {
                    let reply = message.reply.as_ref();
                    message.for_owner |= reply.is_some_and(|r| self.own.contains(&r.to));
                }
                let is_latest = self
                    .last_message
                    .as_ref()
                    .is_none_or(|last| last.sent_at <= message.sent_at);
                if is_latest {
                    self.last_message = Some(message.preview());
                    self.latest = Some(Latest {
                        id: message.id.clone(),
                        sender: message.sender.clone(),
                        text: message.preview().text,
                        edits: Vec::new(),
                        deleted: false,
                    });
                }
                received.messages.push(message);
            }
            if event.sender == owner && event.content[forward::FORWARDED].is_object() {
                if self.forwards.len() == OWN_KEPT {
                    self.forwards.pop_front();
                }
                self.forwards.push_back(MessageId::new(&event.event_id));
            }
            if let Some(change) = change(&event, owner, &self.members) {
                self.follow(&change);
                received
                    .failed
                    .extend(self.edit_failed(id, owner, &event, &change));
                received
                    .failed
                    .extend(self.forward_failed(id, &event, &change));
                received.changes.push(change);
            }
        }
        for event in update.ephemeral.events {
            if event["type"] == "m.receipt" {
                self.unread.receipt(&event["content"], owner);
            }
            if event["type"] == "m.typing"
                && let Some(users) = event["content"]["user_ids"].as_array()
            {
                let others = users.iter().filter_map(Value::as_str);
                let names = others
                    .filter(|user| *user != owner)
                    .map(|user| sender_name(&self.members, user));
                received.typing = Some(names.collect());
            }
        }
        if people_changed {
            self.mentionable = if self.is_group() {
                self.mentionable(owner)
            } else {
                Arc::default()
            };
        }
        for event in update.account_data.events {
            let kind = event["type"].as_str().unwrap_or_default();
            if kind == "com.beeper.mute" {
                self.muted_until = event["content"]["muted_until"].as_i64().unwrap_or(0);
            }
            self.unread.account_data(kind, &event["content"]);
        }
        received
    }

    /// Reports the forward a refusal is about.
    fn forward_failed(
        &mut self,
        room: &str,
        event: &Event,
        change: &Change,
    ) -> Option<DomainEvent> {
        if change.kind != ChangeKind::Refusal {
            return None;
        }
        let at = self.forwards.iter().position(|id| *id == change.target)?;
        self.forwards.remove(at);
        Some(DomainEvent::ForwardFailed {
            conversation_id: ConversationId::new(room),
            error: BackendError::Rejected(refusal_reason(&event.content)),
        })
    }

    /// Keeps the owner's edits, and reports the one a refusal is about.
    fn edit_failed(
        &mut self,
        room: &str,
        owner: &str,
        event: &Event,
        change: &Change,
    ) -> Option<DomainEvent> {
        match &change.kind {
            ChangeKind::Edit {
                body,
                spans,
                location: None,
                ..
            } if event.sender == owner => {
                if self.edits.len() == OWN_KEPT {
                    self.edits.pop_front();
                }
                self.edits.push_back(OwnEdit {
                    id: change.id.clone(),
                    message: change.target.clone(),
                    body: body.clone(),
                    mentions: mentions_in(body, spans),
                });
                None
            }
            ChangeKind::Refusal => {
                let at = self
                    .edits
                    .iter()
                    .position(|edit| edit.id == change.target)?;
                let edit = self.edits.remove(at)?;
                Some(DomainEvent::EditFailed {
                    conversation_id: ConversationId::new(room),
                    message: edit.message,
                    body: edit.body,
                    mentions: edit.mentions,
                    error: BackendError::Rejected(refusal_reason(&event.content)),
                })
            }
            _ => None,
        }
    }

    /// Keeps the preview of the latest message true after `change`.
    fn follow(&mut self, change: &Change) {
        let (Some(preview), Some(latest)) = (&mut self.last_message, &mut self.latest) else {
            return;
        };
        match &change.kind {
            ChangeKind::Edit { body, location, .. }
                if latest.id == change.target && latest.sender == change.sender =>
            {
                let text = location
                    .as_ref()
                    .map_or_else(|| body.clone(), Location::label);
                latest.edits.push((change.id.clone(), text));
            }
            ChangeKind::Removal if latest.id == change.target => latest.deleted = true,
            // Only an edit is listed here: a refusal takes back nothing else.
            ChangeKind::Removal | ChangeKind::Refusal => {
                latest.edits.retain(|(id, _)| *id != change.target)
            }
            _ => return,
        }
        preview.text = if latest.deleted {
            DELETED_TEXT.into()
        } else {
            let edited = latest.edits.last().map(|(_, text)| text);
            edited.unwrap_or(&latest.text).clone()
        };
    }

    fn set_state(&mut self, kind: &str, key: &str, content: &Value) {
        let text = |field: &str| {
            content[field]
                .as_str()
                .unwrap_or_default()
                .trim()
                .to_owned()
        };
        match kind {
            "m.room.create" => self.is_space = content["type"] == "m.space",
            "m.room.name" => self.name = text("name"),
            "m.room.avatar" => self.avatar = picture(content, "url"),
            "m.room.pinned_events" => self.pinned = pinned(content),
            "m.room.canonical_alias" => self.alias = text("alias"),
            "m.room.member" => {
                self.members.insert(key.into(), text("displayname"));
                if matches!(content["membership"].as_str(), Some("leave" | "ban")) {
                    self.gone.insert(key.into());
                } else {
                    self.gone.remove(key);
                }
                match picture(content, "avatar_url") {
                    Some(url) => self.faces.insert(key.into(), url),
                    None => self.faces.remove(key),
                };
            }
            // The second is the older name, which bridges still send.
            "m.bridge" | "uk.half-shot.bridge" => {
                let bridge = (kind.to_owned(), key.to_owned());
                match content["protocol"]["id"].as_str() {
                    Some(protocol) => self.bridges.insert(bridge, network(protocol)),
                    // Emptied when the bridge leaves the room.
                    None => self.bridges.remove(&bridge),
                };
            }
            _ => {}
        }
    }

    pub(crate) fn last_message_at(&self) -> Option<Timestamp> {
        self.last_message.as_ref().map(|last| last.sent_at)
    }

    /// `None` for spaces, which group rooms and hold no messages.
    pub(crate) fn conversation(&self, id: &str) -> Option<Conversation> {
        (!self.is_space).then(|| Conversation {
            id: ConversationId::new(id),
            network: self.network(),
            name: self.display_name(),
            last_message: self.last_message.clone(),
            unread_count: self.unread.count(),
            muted: muted(self.muted_until),
            is_group: self.is_group(),
            marked_unread: self.unread.only_marked(),
            avatar: self.picture().map(AttachmentId::new),
            pinned: self.pinned.clone(),
            members: self.mentionable.clone(),
        })
    }

    fn is_group(&self) -> bool {
        self.joined > 3 || self.heroes.len() > 1
    }

    /// Everyone in the room but the owner and the bridges' bots.
    fn mentionable(&self, owner: &str) -> Arc<[Member]> {
        self.members
            .keys()
            .filter(|user| *user != owner && !self.gone.contains(*user))
            .filter(|user| !matches!(localpart(user), "whatsappbot" | "telegrambot"))
            .map(|user| Member {
                id: ContactId::new(user),
                name: sender_name(&self.members, user),
                phone: phone(user),
            })
            .collect()
    }

    /// The one network that all bridge events agree on.
    fn network(&self) -> Network {
        let mut networks = self.bridges.values().copied();
        match networks.next() {
            Some(first) if networks.all(|other| other == first) => first,
            _ => Network::Unknown,
        }
    }

    /// The room's picture, or the other person's where there is only one.
    fn picture(&self) -> Option<&str> {
        let other = match self.heroes.as_slice() {
            [only] => self.faces.get(only),
            _ => None,
        };
        self.avatar.as_ref().or(other).map(String::as_str)
    }

    fn display_name(&self) -> String {
        if !self.name.is_empty() {
            return self.name.clone();
        }
        if !self.alias.is_empty() {
            return self.alias.clone();
        }
        let heroes: Vec<&str> = self
            .heroes
            .iter()
            .map(|hero| match self.members.get(hero) {
                Some(name) if !name.is_empty() => name.as_str(),
                _ => hero.as_str(),
            })
            .collect();
        if heroes.is_empty() {
            "Unnamed conversation".into()
        } else {
            heroes.join(", ")
        }
    }
}

/// The most pins kept of a conversation.
const PINS: usize = 100;

/// The pinned messages, with what the backend says of each: the standard only
/// lists their IDs.
fn pinned(content: &Value) -> Vec<Pinned> {
    let details = content["com.tuimessenger.pinned"].as_array();
    let ids = content["pinned"].as_array();
    let ids = ids.into_iter().flatten().filter_map(Value::as_str);
    let mut pins: Vec<Pinned> = ids
        .rev()
        .take(PINS)
        .map(|id| {
            let mut details = details.into_iter().flatten();
            let detail = details.find(|detail| detail["event_id"] == id);
            let text = |field: &str| {
                let value = detail.and_then(|detail| detail[field].as_str());
                value.unwrap_or_default().trim().to_owned()
            };
            let body = text("body");
            Pinned {
                id: MessageId::new(id),
                sender_name: text("sender_name"),
                text: location::pinned_text(&body).unwrap_or(body),
            }
        })
        .collect();
    pins.reverse();
    pins
}

/// The address of a picture on the backend, when `content` names one.
pub(crate) fn picture(content: &Value, field: &str) -> Option<String> {
    let url = content[field].as_str()?;
    let plain = !url.chars().any(char::is_control);
    (url.starts_with("mxc://") && plain).then(|| url.to_owned())
}

/// The readable events; a malformed one is skipped.
fn events(raw: Vec<Value>) -> impl Iterator<Item = Event> {
    raw.into_iter()
        .filter_map(|event| serde_json::from_value(event).ok())
}

/// The messages of a page of history that came newest first, with the member
/// events that came with it, oldest first, and the changes found in it.
pub(crate) fn history(
    room: &str,
    chunk: Vec<Value>,
    state: Vec<Value>,
    owner: &str,
) -> (Vec<Message>, Vec<Change>) {
    let mut known = Room::default();
    for event in events(state) {
        if let Some(key) = &event.state_key {
            known.set_state(&event.kind, key, &event.content);
        }
    }
    let mut messages = Vec::new();
    let mut changes = Vec::new();
    for event in events(chunk) {
        messages.extend(message(room, &event, owner, &known.members));
        changes.extend(change(&event, owner, &known.members));
    }
    messages.reverse();
    changes.reverse();
    (messages, changes)
}

/// The edit, reaction or removal an event carries.
fn change(event: &Event, owner: &str, members: &BTreeMap<String, String>) -> Option<Change> {
    let relation = &event.content["m.relates_to"];
    let (target, kind) = match event.kind.as_str() {
        "m.room.redaction" => {
            let target = event.redacts.as_deref();
            let target = target.or_else(|| event.content["redacts"].as_str())?;
            (target, ChangeKind::Removal)
        }
        "m.reaction" if relation["rel_type"] == "m.annotation" => {
            let kind = ChangeKind::Reaction {
                emoji: one_line(relation["key"].as_str()?),
                sender_name: sender_name(members, &event.sender),
                outgoing: event.sender == owner,
            };
            (relation["event_id"].as_str()?, kind)
        }
        // What the network did with a sent event, by its bridge.
        "com.beeper.message_send_status" if relation["rel_type"] == "m.reference" => {
            let status = event.content["status"].as_str()?;
            if !status.starts_with("FAIL") {
                return None;
            }
            (relation["event_id"].as_str()?, ChangeKind::Refusal)
        }
        // An edit of a location replaces the place, not the text.
        "m.room.message"
            if relation["rel_type"] == "m.replace"
                && event.content["m.new_content"]["msgtype"] == "m.location" =>
        {
            let (location, body) = location::read(&event.content["m.new_content"]);
            let kind = ChangeKind::Edit {
                body,
                spans: Vec::new(),
                preview: None,
                hidden: false,
                location: Some(location),
            };
            (relation["event_id"].as_str()?, kind)
        }
        "m.room.message" if relation["rel_type"] == "m.replace" => {
            let new = &event.content["m.new_content"];
            let body = new["body"].as_str()?;
            let formatted = new["formatted_body"]
                .as_str()
                .filter(|_| new["format"] == "org.matrix.custom.html");
            let kind = ChangeKind::Edit {
                body: body.into(),
                spans: formatted.map(html::spans).unwrap_or_default(),
                preview: link_preview(new),
                hidden: event.content["com.beeper.dont_render_edited"] == true,
                location: None,
            };
            (relation["event_id"].as_str()?, kind)
        }
        _ => return None,
    };
    Some(Change {
        id: MessageId::new(&event.event_id),
        target: MessageId::new(target),
        sender: ContactId::new(&event.sender),
        sent_at: Timestamp::from_millis(event.origin_server_ts),
        kind,
    })
}

/// The first of the previews a bridge attached that has something to show.
fn link_preview(content: &Value) -> Option<LinkPreview> {
    let previews = content["com.beeper.linkpreviews"].as_array()?;
    previews.iter().find_map(|found| {
        let text = |field: &str| {
            let said = found[field].as_str().unwrap_or_default();
            let words: Vec<&str> = said.split_whitespace().collect();
            words
                .join(" ")
                .chars()
                .take(PREVIEW_TEXT)
                .collect::<String>()
        };
        let address = found["matched_url"].as_str()?.trim();
        let (title, description) = (text("og:title"), text("og:description"));
        // Only what the backend holds: nothing is fetched from outside.
        let image = found["og:image"]
            .as_str()
            .filter(|image| image.starts_with("mxc://"))
            .map(AttachmentId::new);
        let shows = !title.is_empty() || !description.is_empty() || image.is_some();
        (shows && !address.is_empty()).then(|| LinkPreview {
            address: address.into(),
            title,
            description,
            image,
        })
    })
}

/// Why a status event says something was not delivered.
fn refusal_reason(content: &Value) -> String {
    let said = ["message", "internal_error", "error"]
        .iter()
        .filter_map(|field| content[*field].as_str())
        .find(|said| !said.is_empty());
    said.unwrap_or("the network refused it").into()
}

/// Anyone can send any text as a reaction; only so much of it is shown.
fn one_line(key: &str) -> String {
    let line = key.lines().next().unwrap_or_default();
    line.chars().take(16).collect()
}

/// A reply's text without the copy of the original some senders put first.
pub(crate) fn without_quote(body: String) -> String {
    if !body.starts_with("> <") {
        return body;
    }
    match body.split_once("\n\n") {
        Some((quote, rest)) if quote.lines().all(|line| line.starts_with('>')) => rest.into(),
        _ => body,
    }
}

fn network(protocol: &str) -> Network {
    match protocol {
        "whatsapp" => Network::WhatsApp,
        "telegram" => Network::Telegram,
        _ => Network::Unknown,
    }
}

/// What the bridges put beside a text that stands for something else.
const NOT_WRITTEN: [&str; 14] = [
    "fi.mau.telegram.contact",
    "fi.mau.telegram.dice",
    "fi.mau.whatsapp.buttons_response_message",
    "fi.mau.whatsapp.business_message_type",
    "fi.mau.whatsapp.hydrated_template_id",
    "fi.mau.whatsapp.interactive_response_message",
    "fi.mau.whatsapp.invite",
    "fi.mau.whatsapp.list_reply",
    "fi.mau.whatsapp.non_json_rich_message",
    "fi.mau.whatsapp.poll",
    "fi.mau.whatsapp.rich_message",
    "fi.mau.whatsapp.rich_response_id",
    "fi.mau.whatsapp.template_button_reply",
    "fi.mau.whatsapp.unsupported_message_data",
];

/// How the texts the bridges write without marking them end or go on.
const BRIDGE_SENTENCES: [&str; 3] = [
    "Open the Telegram app to vote.",
    "Open the Telegram app to play.",
    ". Open WhatsApp to see the details.",
];

/// Whether `body` is a text someone wrote, which can be written anew.
fn is_written(content: &Value, body: &str) -> bool {
    // A channel post's text starts with the channel's name, which is not its.
    let named = content["com.beeper.per_message_profile"]["has_fallback"] == true;
    !named
        && NOT_WRITTEN.iter().all(|mark| content.get(mark).is_none())
        && BRIDGE_SENTENCES.iter().all(|said| !body.contains(said))
}

/// `None` for anything but a new, readable message.
fn message(
    room: &str,
    event: &Event,
    owner: &str,
    members: &BTreeMap<String, String>,
) -> Option<Message> {
    #[derive(Deserialize)]
    struct Content {
        #[serde(default)]
        msgtype: String,
        body: Option<String>,
        filename: Option<String>,
        url: Option<String>,
        #[serde(default)]
        info: Value,
    }

    // An edit repeats a message that already arrived.
    let is_edit = event.content["m.relates_to"]["rel_type"] == "m.replace";
    let sticker = event.kind == "m.sticker";
    // WhatsApp's polls; their body lists the question and the options.
    let poll = event.kind == "org.matrix.msc3381.poll.start";
    if !(event.kind == "m.room.message" || sticker || poll) || is_edit {
        return None;
    }
    let content = Content::deserialize(&event.content).ok()?;
    // A moving sticker is not a picture that can be drawn: it stays a file.
    let still = content.info["mimetype"]
        .as_str()
        .is_none_or(|mimetype| mimetype.starts_with("image/"));
    let kind = match content.msgtype.as_str() {
        _ if sticker && still => Some(AttachmentKind::Sticker),
        _ if sticker => Some(AttachmentKind::File),
        "m.image" => Some(AttachmentKind::Image),
        "m.video" => Some(AttachmentKind::Video),
        "m.audio" if event.content["org.matrix.msc3245.voice"].is_object() => {
            let duration = &event.content["org.matrix.msc1767.audio"]["duration"];
            let seconds = duration.as_u64().unwrap_or_default() / 1000;
            Some(AttachmentKind::Voice(
                u32::try_from(seconds).unwrap_or(u32::MAX),
            ))
        }
        "m.audio" => Some(AttachmentKind::Audio),
        "m.file" => Some(AttachmentKind::File),
        _ => None,
    };
    let place = event.kind == "m.room.message" && content.msgtype == "m.location";
    let (location, caption) = place.then(|| location::read(&event.content)).unzip();
    // A location is readable without a text; nothing else is.
    let text = caption.or(content.body)?;
    let is_text = event.kind == "m.room.message"
        && content.msgtype == "m.text"
        && is_written(&event.content, &text);
    let (body, attachments) = match (kind, content.url) {
        (Some(kind), Some(url)) => {
            // The body is a caption only when it differs from the file name.
            let file_name = content.filename.unwrap_or_else(|| text.clone());
            // A sticker's body describes it; it is not a caption.
            let caption = if sticker || text == file_name {
                String::new()
            } else {
                text
            };
            let attachment = Attachment {
                id: AttachmentId::new(url),
                kind,
                file_name,
                size_bytes: content.info["size"].as_u64(),
                preview: content.info["thumbnail_url"]
                    .as_str()
                    .map(AttachmentId::new),
            };
            (caption, vec![attachment])
        }
        _ => (text, Vec::new()),
    };
    let relation = &event.content["m.relates_to"];
    // A thread message names the previous one only for clients without threads.
    let reply = relation["m.in_reply_to"]["event_id"]
        .as_str()
        .filter(|_| relation["is_falling_back"] != true)
        .map(|to| Reply {
            to: MessageId::new(to),
            quote: None,
        });
    let body = if reply.is_some() {
        without_quote(body)
    } else {
        body
    };
    let formatted = event.content["formatted_body"]
        .as_str()
        .filter(|_| !poll && !sticker && location.is_none())
        .filter(|_| event.content["format"] == "org.matrix.custom.html" && !body.is_empty());
    let mentions = &event.content["m.mentions"];
    let named = mentions["user_ids"]
        .as_array()
        .is_some_and(|ids| ids.iter().any(|id| id == owner));
    let outgoing = event.sender == owner;
    Some(Message {
        id: MessageId::new(&event.event_id),
        conversation_id: ConversationId::new(room),
        sender: ContactId::new(&event.sender),
        sender_name: sender_name(members, &event.sender),
        outgoing,
        for_owner: !outgoing && (named || mentions["room"] == true),
        sent_at: Timestamp::from_millis(event.origin_server_ts),
        spans: formatted.map(html::spans).unwrap_or_default(),
        body,
        attachments,
        location,
        reactions: Vec::new(),
        reply,
        is_text,
        edited: false,
        link_preview: link_preview(&event.content),
        deleted: false,
    })
}

/// The member's display name or, without one, the user ID's localpart.
fn sender_name(members: &BTreeMap<String, String>, sender: &str) -> String {
    match members.get(sender) {
        Some(name) if !name.is_empty() => name.clone(),
        _ => localpart(sender).into(),
    }
}

fn localpart(user: &str) -> &str {
    let user = user.strip_prefix('@').unwrap_or(user);
    user.split_once(':')
        .map_or(user, |(localpart, _)| localpart)
}

/// The phone number in a WhatsApp ghost's user ID. Hidden ones (`lid-…`) and
/// Telegram's account numbers are not phone numbers.
fn phone(user: &str) -> Option<String> {
    let number = localpart(user).strip_prefix("whatsapp_")?;
    (!number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit())).then(|| number.into())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn room(events: Value) -> Room {
        update(Room::default(), events)
    }

    fn update(mut room: Room, events: Value) -> Room {
        let update = serde_json::from_value(json!({"state": {"events": events}})).unwrap();
        room.receive("!r:synthetic.test", update, "@owner:synthetic.test");
        room
    }

    fn bridge(kind: &str, key: &str, protocol: &str) -> Value {
        json!({"type": kind, "state_key": key, "content": {"protocol": {"id": protocol}}})
    }

    #[test]
    fn the_bridge_protocol_names_the_network() {
        for (protocol, expected) in [
            ("whatsapp", Network::WhatsApp),
            ("telegram", Network::Telegram),
            ("signal", Network::Unknown),
        ] {
            for kind in ["m.bridge", "uk.half-shot.bridge"] {
                let room = room(json!([bridge(kind, "synthetic", protocol)]));
                assert_eq!(room.network(), expected, "{kind} {protocol}");
            }
        }
    }

    #[test]
    fn without_a_clear_answer_the_network_is_unknown() {
        assert_eq!(room(json!([])).network(), Network::Unknown);
        let undecided = room(json!([
            bridge("m.bridge", "a", "whatsapp"),
            bridge("m.bridge", "b", "telegram"),
        ]));
        assert_eq!(undecided.network(), Network::Unknown);
        // Names and members are no evidence.
        let named = room(json!([
            {"type": "m.room.name", "state_key": "", "content": {"name": "WhatsApp"}},
            {"type": "m.room.member", "state_key": "@whatsapp_1:synthetic.test", "content": {}},
        ]));
        assert_eq!(named.network(), Network::Unknown);
    }

    #[test]
    fn a_removed_bridge_no_longer_counts() {
        let before = room(json!([bridge("m.bridge", "a", "whatsapp")]));
        let after = update(
            before,
            json!([{"type": "m.bridge", "state_key": "a", "content": {}}]),
        );
        assert_eq!(after.network(), Network::Unknown);
    }

    #[test]
    fn a_nameless_room_is_named_after_its_alias_or_people() {
        let update = json!({
            "summary": {"m.heroes": ["@a:synthetic.test", "@b:synthetic.test"]},
            "state": {"events": [
                {"type": "m.room.member", "state_key": "@a:synthetic.test", "content": {"displayname": "Noor"}},
            ]},
        });
        let mut room = Room::default();
        room.receive("!r", serde_json::from_value(update).unwrap(), "@owner");
        assert_eq!(room.display_name(), "Noor, @b:synthetic.test");
        room.set_state("m.room.canonical_alias", "", &json!({"alias": "#club"}));
        assert_eq!(room.display_name(), "#club");
        assert_eq!(Room::default().display_name(), "Unnamed conversation");
    }

    #[test]
    fn spaces_are_not_conversations() {
        let space = room(json!([
            {"type": "m.room.create", "state_key": "", "content": {"type": "m.space"}},
        ]));
        assert_eq!(space.conversation("!r"), None);
    }

    #[test]
    fn edits_deleted_messages_and_other_events_are_not_new_messages() {
        let events = json!({"timeline": {"events": [
            {"type": "m.room.message", "event_id": "$1", "sender": "@a", "origin_server_ts": 1,
             "content": {"msgtype": "m.text", "body": "Original"}},
            {"type": "m.room.message", "event_id": "$2", "sender": "@a", "origin_server_ts": 2,
             "content": {"msgtype": "m.text", "body": "* Fixed", "m.relates_to": {"rel_type": "m.replace", "event_id": "$1"}}},
            {"type": "m.room.message", "event_id": "$3", "sender": "@a", "origin_server_ts": 3, "content": {}},
            {"type": "m.reaction", "event_id": "$4", "sender": "@a", "origin_server_ts": 4, "content": {}},
        ]}});
        let mut room = Room::default();
        let received = room.receive("!r", serde_json::from_value(events).unwrap(), "@owner");
        assert_eq!(received.messages.len(), 1);
        assert_eq!(room.last_message.unwrap().text, "Original");
    }

    #[test]
    fn a_file_without_a_caption_has_an_empty_body() {
        let events = json!({"timeline": {"events": [
            {"type": "m.room.message", "event_id": "$1", "sender": "@a", "origin_server_ts": 1,
             "content": {"msgtype": "m.file", "body": "notes.pdf", "url": "mxc://synthetic.test/1"}},
        ]}});
        let mut room = Room::default();
        let received = room.receive("!r", serde_json::from_value(events).unwrap(), "@owner");
        assert_eq!(received.messages[0].body, "");
        assert_eq!(room.last_message.unwrap().text, "notes.pdf");
    }

    #[test]
    fn a_video_brings_its_still_picture() {
        let events = json!({"timeline": {"events": [
            {"type": "m.room.message", "event_id": "$1", "sender": "@a", "origin_server_ts": 1,
             "content": {"msgtype": "m.video", "body": "a.mp4", "url": "mxc://synthetic.test/1",
                         "info": {"thumbnail_url": "mxc://synthetic.test/2"}}},
        ]}});
        let mut room = Room::default();
        let received = room.receive("!r", serde_json::from_value(events).unwrap(), "@owner");
        let preview = received.messages[0].attachments[0].preview.clone();
        assert_eq!(preview.unwrap().as_str(), "mxc://synthetic.test/2");
    }

    #[test]
    fn stickers_voice_notes_and_polls_are_messages() {
        let event = |id: &str, kind: &str, content: serde_json::Value| json!({"type": kind, "event_id": id, "sender": "@a", "origin_server_ts": 1, "content": content});
        let url = "mxc://synthetic.test/1";
        let events = json!({"timeline": {"events": [
            event("$1", "m.sticker", json!({"body": "a cat", "url": url, "info": {"mimetype": "image/webp"}})),
            event("$2", "m.sticker", json!({"body": "moving", "url": url, "info": {"mimetype": "video/lottie+json"}})),
            event("$3", "m.room.message", json!({"msgtype": "m.audio", "body": "Voice message.ogg", "url": url,
                "org.matrix.msc3245.voice": {}, "org.matrix.msc1767.audio": {"duration": 12_400}})),
            event("$4", "org.matrix.msc3381.poll.start", json!({"msgtype": "m.text", "body": "Lunch?\n\n1. Yes\n2. No",
                "format": "org.matrix.custom.html", "formatted_body": "<ol><li>Yes</li></ol>"})),
        ]}});
        let mut room = Room::default();
        let received = room.receive("!r", serde_json::from_value(events).unwrap(), "@owner");
        let kind = |n: usize| received.messages[n].attachments[0].kind;
        assert_eq!(received.messages.len(), 4);
        assert_eq!(kind(0), AttachmentKind::Sticker);
        assert_eq!(kind(1), AttachmentKind::File);
        assert_eq!(kind(2), AttachmentKind::Voice(12));
        assert!(received.messages[0].body.is_empty() && received.messages[1].body.is_empty());
        assert_eq!(received.messages[0].preview().text, "Sticker");
        assert_eq!(received.messages[2].preview().text, "Voice message");
        assert!(received.messages[3].body.starts_with("Lunch?"));
        assert!(received.messages[3].spans.is_empty());
    }

    #[test]
    fn a_room_shows_its_picture_or_the_only_other_persons() {
        let update = |state: serde_json::Value, heroes: &[&str]| {
            let raw = json!({"summary": {"m.heroes": heroes}, "state": {"events": state}});
            let mut room = Room::default();
            room.receive(
                "!r",
                serde_json::from_value(raw).unwrap(),
                "@me:synthetic.test",
            );
            let avatar = room.conversation("!r").unwrap().avatar;
            avatar.map(|id| id.to_string())
        };
        let face = |user: &str, url: &str| json!({"type": "m.room.member", "state_key": user, "content": {"avatar_url": url}});
        let own = json!({"type": "m.room.avatar", "state_key": "", "content": {"url": "mxc://synthetic.test/room"}});
        let (ada, bo) = ("@ada:synthetic.test", "@bo:synthetic.test");
        let faces = [
            face(ada, "mxc://synthetic.test/ada"),
            face(bo, "mxc://synthetic.test/bo"),
        ];
        let ada_only = Some("mxc://synthetic.test/ada".to_owned());
        assert_eq!(update(json!(faces), &[ada]), ada_only);
        assert_eq!(update(json!(faces), &[ada, bo]), None);
        let with_own = json!([own, faces[0]]);
        assert_eq!(
            update(with_own, &[ada]),
            Some("mxc://synthetic.test/room".to_owned())
        );
        assert_eq!(
            update(json!([face(ada, "https://example.invalid/a.png")]), &[ada]),
            None
        );
    }

    #[test]
    fn pinned_messages_follow_the_room_state() {
        let state = |content: serde_json::Value| json!([{"type": "m.room.pinned_events", "state_key": "", "content": content}]);
        let pinned = room(state(json!({
            "pinned": ["$1", "$2"],
            "com.tuimessenger.pinned": [{"event_id": "$2", "sender_name": "Ada", "body": "Friday"}],
        })));
        let pins = pinned.conversation("!r").unwrap().pinned;
        assert_eq!(pins.len(), 2);
        assert_eq!((pins[0].id.as_str(), pins[0].text.as_str()), ("$1", ""));
        assert_eq!(
            (pins[1].sender_name.as_str(), pins[1].text.as_str()),
            ("Ada", "Friday")
        );
        let none = update(pinned, state(json!({"pinned": []})));
        assert!(none.conversation("!r").unwrap().pinned.is_empty());
    }

    fn text(id: &str, sender: &str, extra: Value) -> Value {
        let mut content = json!({"msgtype": "m.text", "body": "Hi"});
        for (key, value) in extra.as_object().unwrap() {
            content[key] = value.clone();
        }
        json!({"type": "m.room.message", "event_id": id, "sender": sender,
               "origin_server_ts": 1, "content": content})
    }

    #[test]
    fn a_mention_of_the_owner_or_a_reply_to_them_is_marked() {
        let owner = "@owner:synthetic.test";
        let mentions = |content: Value| json!({"m.mentions": content});
        let reply = |to: &str| json!({"m.relates_to": {"m.in_reply_to": {"event_id": to}}});
        let events = json!({"timeline": {"events": [
            text("$mine", owner, json!({})),
            text("$theirs", "@a", json!({})),
            text("$named", "@a", mentions(json!({"user_ids": [owner]}))),
            text("$all", "@a", mentions(json!({"room": true}))),
            text("$other", "@a", mentions(json!({"user_ids": ["@b"]}))),
            text("$to-mine", "@a", reply("$mine")),
            text("$to-theirs", "@a", reply("$theirs")),
        ]}});
        let mut room = Room::default();
        let received = room.receive("!r", serde_json::from_value(events).unwrap(), owner);
        let marked: Vec<_> = received
            .messages
            .iter()
            .filter(|message| message.for_owner)
            .map(|message| message.id.as_str())
            .collect();
        assert_eq!(marked, ["$named", "$all", "$to-mine"]);
    }

    #[test]
    fn a_group_is_more_than_the_owner_and_one_other() {
        let group = |heroes: &[&str], joined: u32| {
            let update = json!({"summary": {"m.heroes": heroes, "m.joined_member_count": joined}});
            let mut room = Room::default();
            room.receive("!r", serde_json::from_value(update).unwrap(), "@owner");
            room.conversation("!r").unwrap().is_group
        };
        // The owner, the other person and the network's bot.
        assert!(!group(&["@a"], 3));
        assert!(group(&["@a"], 4));
        assert!(group(&["@a", "@b"], 3));
    }

    #[test]
    fn a_groups_members_can_be_mentioned() {
        let member = |user: &str, membership: &str| {
            json!({"type": "m.room.member", "state_key": user,
                   "content": {"membership": membership, "displayname": "Name"}})
        };
        let events = json!([
            member("@owner:synthetic.test", "join"),
            member("@whatsappbot:synthetic.test", "join"),
            member("@whatsapp_34600000001:synthetic.test", "join"),
            member("@whatsapp_lid-9:synthetic.test", "join"),
            member("@telegram_7:synthetic.test", "join"),
            member("@gone:synthetic.test", "leave"),
        ]);
        let listed = |joined: u64| {
            let update = serde_json::from_value(
                json!({"summary": {"m.joined_member_count": joined}, "state": {"events": events}}),
            )
            .unwrap();
            let mut room = Room::default();
            room.receive("!r:synthetic.test", update, "@owner:synthetic.test");
            let members = room.conversation("!r").unwrap().members;
            members
                .iter()
                .map(|member| (member.id.to_string(), member.phone.clone()))
                .collect::<Vec<_>>()
        };
        let user = |local: &str| format!("@{local}:synthetic.test");
        assert_eq!(
            listed(5),
            [
                (user("telegram_7"), None),
                (user("whatsapp_34600000001"), Some("34600000001".into())),
                (user("whatsapp_lid-9"), None),
            ]
        );
        // A chat with one other person names nobody.
        assert_eq!(listed(3), []);
    }

    const PREVIEWS: &str = "com.beeper.linkpreviews";

    fn one_message(extra: Value) -> Message {
        let events = json!({"timeline": {"events": [text("$1", "@a", extra)]}});
        let received =
            Room::default().receive("!r", serde_json::from_value(events).unwrap(), "@owner");
        received.messages.into_iter().next().unwrap()
    }

    #[test]
    fn the_preview_the_network_attached_comes_with_the_message() {
        let found = one_message(json!({PREVIEWS: [
            {"matched_url": "https://example.test/bare"},
            {"matched_url": "https://example.test/notes", "og:title": " Synthetic notes ",
             "og:description": "What was said", "og:image": "mxc://synthetic.test/p"},
        ]}));
        assert_eq!(
            found.link_preview,
            Some(LinkPreview {
                address: "https://example.test/notes".into(),
                title: "Synthetic notes".into(),
                description: "What was said".into(),
                image: Some(AttachmentId::new("mxc://synthetic.test/p")),
            })
        );
    }

    #[test]
    fn a_preview_with_nothing_to_show_is_none() {
        for previews in [
            json!([]),
            json!("not a list"),
            json!([{"matched_url": "https://example.test"}]),
            json!([{"og:title": "No address"}]),
            json!([{"matched_url": "https://example.test", "og:title": " ",
                    "og:image": "https://example.test/picture.png"}]),
        ] {
            let found = one_message(json!({PREVIEWS: previews}));
            assert_eq!(found.link_preview, None, "{previews}");
        }
        assert_eq!(one_message(json!({})).link_preview, None);
    }

    #[test]
    fn a_preview_takes_no_picture_from_outside_and_only_so_much_text() {
        let found = one_message(json!({PREVIEWS: [
            {"matched_url": "https://example.test", "og:title": "é".repeat(5000),
             "og:description": "two\nlines", "og:image": "https://example.test/picture.png"},
        ]}));
        let preview = found.link_preview.unwrap();
        assert_eq!(preview.image, None);
        assert_eq!(preview.title, "é".repeat(PREVIEW_TEXT));
        assert_eq!(preview.description, "two lines");
    }

    #[test]
    fn an_edit_brings_its_preview_and_may_be_hidden() {
        let found = |hidden: Value| {
            let mut content = json!({"msgtype": "m.text", "body": "* Hi",
                "m.relates_to": {"rel_type": "m.replace", "event_id": "$1"},
                "m.new_content": {"msgtype": "m.text", "body": "Hi", PREVIEWS: [
                    {"matched_url": "https://example.test", "og:title": "Late"}]}});
            content["com.beeper.dont_render_edited"] = hidden;
            let raw = json!([{"type": "m.room.message", "event_id": "$2", "sender": "@a",
                              "origin_server_ts": 2, "content": content}]);
            let changes = history("!r", raw.as_array().unwrap().clone(), Vec::new(), "@owner").1;
            match changes.into_iter().next().unwrap().kind {
                ChangeKind::Edit {
                    preview, hidden, ..
                } => (preview.unwrap().title, hidden),
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(found(json!(true)), ("Late".into(), true));
        assert_eq!(found(Value::Null), ("Late".into(), false));
    }
}
