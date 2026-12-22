//! Pages of a room's history.

use unichat_core::{Message, PageToken};

use crate::{
    api::{ApiError, Client},
    room,
};

/// How many requests in a row may bring nothing readable before the empty page
/// is returned.
const MAX_REQUESTS: usize = 5;

/// The readable messages before `before`, oldest first, and where the page
/// before them starts.
pub(crate) async fn page(
    client: &Client,
    room_id: &str,
    before: Option<&PageToken>,
    owner: &str,
) -> Result<(Vec<Message>, Option<PageToken>), ApiError> {
    let mut from = before.map(|token| token.as_str().to_owned());
    for _ in 0..MAX_REQUESTS {
        let answer = client.messages(room_id, from.as_deref()).await?;
        let messages = room::history(room_id, answer.chunk, answer.state, owner);
        // An end that goes nowhere is the beginning too.
        let end = answer.end.filter(|end| Some(end) != from.as_ref());
        if !messages.is_empty() || end.is_none() {
            return Ok((messages, end.map(PageToken::new)));
        }
        from = end;
    }
    Ok((Vec::new(), from.map(PageToken::new)))
}
