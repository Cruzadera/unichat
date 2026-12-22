//! Pages of a room's history.

use std::collections::HashSet;

use unichat_core::{Change, Message, MessageId, PageToken, Quote};

use crate::{
    api::{ApiError, Client},
    room,
};

/// How many requests in a row may bring nothing readable before the empty page
/// is returned.
const MAX_REQUESTS: usize = 5;

/// How many quoted originals are asked for, for one page, at most.
const MAX_QUOTES: usize = 10;

pub(crate) struct Page {
    /// Oldest first.
    pub(crate) messages: Vec<Message>,
    pub(crate) changes: Vec<Change>,
    /// Asks for the page before this one.
    pub(crate) older: Option<PageToken>,
}

/// The readable messages before `before`, and what changed since they were
/// sent.
pub(crate) async fn page(
    client: &Client,
    room_id: &str,
    before: Option<&PageToken>,
    owner: &str,
) -> Result<Page, ApiError> {
    let mut from = before.map(|token| token.as_str().to_owned());
    // Kept from requests without messages: their targets are further back.
    let mut changes = Vec::new();
    for _ in 0..MAX_REQUESTS {
        let answer = client.messages(room_id, from.as_deref()).await?;
        let (mut messages, found) = room::history(room_id, answer.chunk, answer.state, owner);
        changes.extend(found);
        // An end that goes nowhere is the beginning too.
        let end = answer.end.filter(|end| Some(end) != from.as_ref());
        if !messages.is_empty() || end.is_none() {
            quote(client, room_id, owner, &mut messages).await;
            return Ok(Page {
                messages,
                changes,
                older: end.map(PageToken::new),
            });
        }
        from = end;
    }
    Ok(Page {
        messages: Vec::new(),
        changes,
        older: from.map(PageToken::new),
    })
}

/// Fills in the quotes of replies whose original is not in the page. One that
/// cannot be fetched stays unknown.
async fn quote(client: &Client, room_id: &str, owner: &str, messages: &mut [Message]) {
    let held: HashSet<MessageId> = messages.iter().map(|m| m.id.clone()).collect();
    let replies = messages.iter_mut().filter_map(|m| m.reply.as_mut());
    for reply in replies.filter(|r| !held.contains(&r.to)).take(MAX_QUOTES) {
        let Ok(event) = client.event(room_id, reply.to.as_str()).await else {
            continue;
        };
        reply.quote = room::single(room_id, event, owner).map(|original| Quote {
            text: original.preview().text,
            sender_name: original.sender_name,
            outgoing: original.outgoing,
        });
    }
}
