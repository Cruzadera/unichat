//! Mentioning people: who an `@` asks for, and where a mention stays as the
//! text around it changes.

use std::ops::Range;

use crate::{ContactId, Span};

/// The longest name searched for after an `@`, in characters.
const QUERY_LIMIT: usize = 30;

/// Someone who can be mentioned in a conversation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub id: ContactId,
    pub name: String,
    /// Digits only, when the backend tells it.
    pub phone: Option<String>,
}

/// A person named in a text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mention {
    pub user: ContactId,
    /// Where `@Name` is in the text, in bytes.
    pub range: Range<usize>,
}

/// The `@` being written at the end of `before`, the text up to the cursor:
/// where it is and what follows it. An `@` inside a word, as in an email
/// address, asks for nobody.
pub fn mention_query(before: &str) -> Option<(usize, &str)> {
    let at = before.rfind('@')?;
    let starts = before[..at]
        .chars()
        .next_back()
        .is_none_or(|c| c.is_whitespace() || matches!(c, '(' | '¿' | '¡' | '"'));
    let query = &before[at + 1..];
    let named = !query.starts_with(char::is_whitespace)
        && !query.contains('\n')
        && query.chars().count() <= QUERY_LIMIT;
    (starts && named).then_some((at, query))
}

/// The members `query` asks for by name or phone number, the best first.
pub fn matching<'a>(members: &'a [Member], query: &str) -> Vec<&'a Member> {
    let wanted = fold(query);
    let digits: String = query
        .chars()
        .filter(|c| !matches!(c, ' ' | '+' | '-'))
        .collect();
    let number = !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit());
    let mut found: Vec<(u8, String, &Member)> = members
        .iter()
        .filter_map(|member| {
            let name = fold(&member.name);
            let rank = if name.starts_with(&wanted) {
                0
            } else if name
                .split_whitespace()
                .any(|word| word.starts_with(&wanted))
            {
                1
            } else if name.contains(&wanted) {
                2
            } else if number && member.phone.as_ref().is_some_and(|p| p.contains(&digits)) {
                3
            } else {
                return None;
            };
            Some((rank, name, member))
        })
        .collect();
    found.sort_by(|a, b| (a.0, &a.1, &a.2.id).cmp(&(b.0, &b.1, &b.2.id)));
    found.into_iter().map(|(_, _, member)| member).collect()
}

/// Lower case and without the accents of Latin letters.
fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            other => other,
        })
        .collect()
}

/// Moves `mentions` from the text `before` a change to the text `after` it,
/// and drops those the change touched: none stays where its name is not.
pub fn rebase_mentions(mentions: &mut Vec<Mention>, before: &str, after: &str) {
    if before == after {
        return;
    }
    let common = |a: &mut dyn Iterator<Item = (char, char)>| {
        a.take_while(|(a, b)| a == b)
            .map(|(a, _)| a.len_utf8())
            .sum::<usize>()
    };
    let starting = |a: &str, b: &str| common(&mut a.chars().zip(b.chars()));
    let ending = |a: &str, b: &str| common(&mut a.chars().rev().zip(b.chars().rev()));
    // What changed can be told apart in two ways when characters repeat, as
    // with an `@` typed right before a mention. Either may keep it.
    let prefix = starting(before, after);
    let suffix = ending(&before[prefix..], &after[prefix..]);
    let last = ending(before, after);
    let first = starting(&before[..before.len() - last], &after[..after.len() - last]);
    let alignments = [(prefix, suffix), (first, last)];
    mentions.retain_mut(|mention| {
        for (prefix, suffix) in alignments {
            if mention.range.end <= prefix {
                return true;
            }
            if mention.range.start >= before.len() - suffix {
                let moved = |at: usize| at + after.len() - before.len();
                mention.range = moved(mention.range.start)..moved(mention.range.end);
                return true;
            }
        }
        false
    });
}

/// The people a sent text names: the links of its `spans` that lead to
/// someone, where their names are in its `body`.
pub fn mentions_in(body: &str, spans: &[Span]) -> Vec<Mention> {
    let mut mentions = Vec::new();
    let mut read = 0;
    // What the spans say before the one looked at.
    let mut before = String::new();
    for span in spans {
        let seen = before.len();
        before.push_str(&span.text);
        let user = span
            .link
            .as_deref()
            .and_then(|link| link.strip_prefix("https://matrix.to/#/"))
            .map(decoded)
            .filter(|user| user.starts_with('@'));
        let name = span.text.trim();
        let (Some(user), false) = (user, name.is_empty()) else {
            continue;
        };
        // The link may leave out the `@` the text has.
        let bare = name.strip_prefix('@').unwrap_or(name);
        // The name may be written before as well, also inside another word.
        let earlier = before[..seen].matches(bare).count();
        let Some((mut start, _)) = body.match_indices(bare).nth(earlier) else {
            continue;
        };
        let end = start + bare.len();
        if body[..start].ends_with('@') {
            start -= 1;
        }
        if start < read {
            continue;
        }
        read = end;
        mentions.push(Mention {
            user: ContactId::new(user),
            range: start..end,
        });
    }
    mentions
}

/// `address` without its percent encoding.
fn decoded(address: &str) -> String {
    let mut bytes = Vec::with_capacity(address.len());
    let mut rest = address.as_bytes();
    while let Some((&first, after)) = rest.split_first() {
        let hex = after
            .get(..2)
            .filter(|_| first == b'%')
            .and_then(|hex| std::str::from_utf8(hex).ok())
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        bytes.push(hex.unwrap_or(first));
        rest = &after[if hex.is_some() { 2 } else { 0 }..];
    }
    String::from_utf8_lossy(&bytes).into_owned()
}
