//! Mentions as Matrix sends them, for the bridges to turn into their own.

use serde_json::{Value, json};
use unichat_core::Mention;

/// Adds to `content` the links and the list of the people `body` names. A text
/// that names nobody stays as it is.
pub(crate) fn add(content: &mut Value, body: &str, mentions: &[Mention]) {
    let mut ordered: Vec<&Mention> = mentions.iter().collect();
    ordered.sort_by_key(|mention| mention.range.start);
    let mut html = String::new();
    let mut users: Vec<&str> = Vec::new();
    let mut written = 0;
    for mention in ordered {
        let range = mention.range.clone();
        // One that overlaps or is not in the text is left as plain text.
        let Some(name) = body.get(range.clone()).filter(|_| range.start >= written) else {
            continue;
        };
        let user = mention.user.as_str();
        html.push_str(&text(&body[written..range.start]));
        let link = format!("<a href=\"https://matrix.to/#/{}\">", address(user));
        html.push_str(&link);
        // The bridges write their own `@`.
        html.push_str(&text(name.strip_prefix('@').unwrap_or(name)));
        html.push_str("</a>");
        written = range.end;
        if !users.contains(&user) {
            users.push(user);
        }
    }
    if users.is_empty() {
        return;
    }
    html.push_str(&text(&body[written..]));
    content["format"] = json!("org.matrix.custom.html");
    content["formatted_body"] = json!(html);
    content["m.mentions"] = json!({"user_ids": users});
}

fn text(plain: &str) -> String {
    plain
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\n', "<br>")
}

/// A user ID as part of a `matrix.to` address.
fn address(user: &str) -> String {
    user.replace('%', "%25")
        .replace('/', "%2F")
        .replace('?', "%3F")
        .replace('#', "%23")
        .replace('"', "%22")
        .replace(' ', "%20")
}
