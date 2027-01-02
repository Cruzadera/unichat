//! Forwarding. Matrix has no event for it, so what a message carries is sent
//! again, and its files stay where the backend keeps them.

use serde_json::{Map, Value, json};

use crate::{api::ApiError, room::without_quote};

/// What the WhatsApp bridge reads to say that a message was forwarded, sending
/// its `content`. The others send the event's own.
pub(crate) const FORWARDED: &str = "org.matrix.msc4553.forwarded";

/// What ties a message to its own conversation.
const LEFT_BEHIND: [&str; 5] = [
    "m.relates_to",
    "m.new_content",
    "external_url",
    "com.beeper.disappearing_timer",
    PROFILE,
];

/// What the Telegram bridge puts before a message that had been forwarded.
const HEADER: &str = "Forwarded message from ";

/// What it puts before a reply to something said in another chat.
const SOURCE: &str = "In reply to ";

/// How it quotes the part of a message that was answered.
const PARTIAL_QUOTE: &str = "<blockquote data-telegram-partial-reply>";

/// Whom a bridge names in the text itself, as for a channel's posts.
const PROFILE: &str = "com.beeper.per_message_profile";

type Content = Map<String, Value>;

/// The type and content of the copy of `event`. `edited` is the text it shows,
/// when that is not the one first sent.
pub(crate) fn copy(event: &Value, edited: Option<&str>) -> Result<(&'static str, Value), ApiError> {
    let kind = match event["type"].as_str() {
        Some("m.room.message") => "m.room.message",
        Some("m.sticker") => "m.sticker",
        _ => {
            return Err(ApiError::Unsendable(
                "this kind of message cannot be forwarded",
            ));
        }
    };
    let content = event["content"].as_object().filter(|c| !c.is_empty());
    let mut content = content
        .cloned()
        .ok_or(ApiError::Unsendable("the message was deleted"))?;
    if content.contains_key("com.beeper.view_limited") {
        return Err(ApiError::Unsendable(
            "a message to be seen once cannot be forwarded",
        ));
    }
    let answered = event["content"]["m.relates_to"]["m.in_reply_to"].is_object();
    let mut forwarded = content.remove(FORWARDED);
    let original = forwarded
        .as_mut()
        .and_then(|forwarded| forwarded.get_mut("content"))
        .map(Value::take);
    let wrapped = matches!(original, Some(Value::Object(_)));
    // The bridge wrapped what was sent in a header of its own.
    if let Some(Value::Object(original)) = original {
        for field in ["body", "format", "formatted_body", "filename"] {
            content.remove(field);
        }
        content.extend(original);
    }
    if answered {
        without_reply(&mut content);
    }
    // The bridges write inside the text where a message is: the name first,
    // then the header of a forward, and the quote around both.
    let source = without_quoted(&mut content);
    if !wrapped {
        without_header(&mut content);
    }
    let name = without_name(&mut content);
    for field in LEFT_BEHIND {
        content.remove(field);
    }
    if let Some(text) = edited {
        // An edit's text starts as the first one did.
        let mut text = text;
        for start in source.iter().chain(&name) {
            if let Some(rest) = text.strip_prefix(start.as_str()) {
                text = rest.trim_start_matches('\n');
            }
        }
        rewrite(&mut content, text);
    }
    // Nobody of the other conversation is to be told.
    content.insert("m.mentions".into(), json!({}));
    let sent = content.clone();
    content.insert(FORWARDED.into(), json!({"content": sent}));
    Ok((kind, Value::Object(content)))
}

fn string<'a>(content: &'a Content, field: &str) -> &'a str {
    content
        .get(field)
        .and_then(Value::as_str)
        .unwrap_or_default()
}

/// Replaces the text, or the caption of a file, which keeps its name.
fn rewrite(content: &mut Content, text: &str) {
    for field in [
        "format",
        "formatted_body",
        "com.beeper.linkpreviews",
        "m.url_previews",
    ] {
        content.remove(field);
    }
    let mut body = text.to_owned();
    if content.contains_key("url") {
        let name = match string(content, "filename") {
            "" => string(content, "body"),
            name => name,
        }
        .to_owned();
        if body.is_empty() {
            body.clone_from(&name);
        }
        content.insert("filename".into(), name.into());
    }
    content.insert("body".into(), body.into());
}

/// Replaces the text by what is left of it. A file left without a caption is
/// called by its name.
fn keep(content: &mut Content, body: String) {
    let name = string(content, "filename").to_owned();
    if content.contains_key("url") && (body.is_empty() || body == name) {
        content.remove("format");
        content.remove("formatted_body");
        content.insert("body".into(), name.into());
    } else {
        content.insert("body".into(), body.into());
    }
}

/// The HTML after the quote `html` starts with.
fn after_quote(html: &str) -> Option<&str> {
    let mut depth = 0_usize;
    for (at, _) in html.match_indices('<') {
        let tag = &html[at..];
        if tag.starts_with("<blockquote") {
            depth += 1;
        } else if let Some(rest) = tag.strip_prefix("</blockquote>") {
            depth = depth.checked_sub(1)?;
            if depth == 0 {
                return Some(rest);
            }
        }
    }
    None
}

/// Takes off what the Telegram bridge quotes of the message answered, and the
/// line naming the chat it is in, which is returned. A quote someone wrote has
/// no such line in the text.
fn without_quoted(content: &mut Content) -> Option<String> {
    let formatted = string(content, "formatted_body");
    let partial = formatted.strip_prefix(PARTIAL_QUOTE);
    let quoted = partial.or_else(|| formatted.strip_prefix("<blockquote>"))?;
    let body = string(content, "body");
    let source = (quoted.starts_with(SOURCE) && body.starts_with(SOURCE))
        .then(|| body.split("\n\n").next().unwrap_or(body).to_owned());
    if partial.is_none() && source.is_none() {
        return None;
    }
    let rest = after_quote(formatted)?.to_owned();
    let body = match &source {
        Some(source) => body[source.len()..].trim_start_matches('\n'),
        None => body,
    }
    .to_owned();
    content.insert("formatted_body".into(), rest.into());
    keep(content, body);
    source
}

/// Takes off the name a bridge put before the text, and returns what it put.
fn without_name(content: &mut Content) -> Option<String> {
    let profile = content.get(PROFILE)?;
    if profile["has_fallback"] != true {
        return None;
    }
    let start = format!("{}: ", profile["displayname"].as_str()?);
    let formatted = string(content, "formatted_body");
    if let Some((before, marked)) = formatted.split_once("<strong data-mx-profile-fallback")
        && let Some((_, after)) = marked.split_once("</strong>")
    {
        let formatted = format!("{before}{after}");
        content.insert("formatted_body".into(), formatted.into());
    }
    let body = string(content, "body");
    let body = body.strip_prefix(&start).unwrap_or(body).to_owned();
    keep(content, body);
    Some(start)
}

/// Takes the copy of the answered message off the text.
fn without_reply(content: &mut Content) {
    let body = without_quote(string(content, "body").to_owned());
    content.insert("body".into(), body.into());
    let formatted = string(content, "formatted_body");
    if let Some((_, said)) = formatted
        .strip_prefix("<mx-reply>")
        .and_then(|rest| rest.split_once("</mx-reply>"))
    {
        let said = said.to_owned();
        content.insert("formatted_body".into(), said.into());
    }
}

/// Takes off the header the Telegram bridge wrote, so that it is not sent on as
/// text. The same words written by someone have no quote after them.
fn without_header(content: &mut Content) {
    let body = string(content, "body");
    let formatted = string(content, "formatted_body");
    if !body.starts_with(HEADER) || !formatted.starts_with(HEADER) {
        return;
    }
    let quoted = formatted
        .split_once("<br><blockquote data-telegram-forward>")
        .and_then(|(_, quoted)| quoted.strip_suffix("</blockquote>"))
        .map(str::to_owned);
    let is_file = content.contains_key("url");
    // A file without a caption gets the header alone.
    if quoted.is_none() && !is_file {
        return;
    }
    let said: Vec<&str> = body
        .lines()
        .skip(1)
        .filter_map(|line| line.strip_prefix('>'))
        .map(|line| line.strip_prefix(' ').unwrap_or(line))
        .collect();
    let said = said.join("\n");
    match quoted {
        Some(quoted) => {
            content.insert("formatted_body".into(), quoted.into());
        }
        None => {
            content.remove("format");
            content.remove("formatted_body");
        }
    }
    keep(content, said);
}
