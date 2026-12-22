//! Matrix's HTML formatting as spans of styled text.

use std::sync::Arc;

use unichat_core::{Span, SpanStyle};

/// Longer addresses stay plain text, which bounds what every span repeats.
const MAX_LINK: usize = 2048;
/// Deeper quotes look the same.
const MAX_QUOTE_MARKS: u32 = 3;

/// The text of `html` with the styles and links of the supported tags. Other
/// tags disappear and their text stays. It never fails, never recurses, and
/// takes time in proportion to the input.
pub(crate) fn spans(html: &str) -> Vec<Span> {
    let mut writer = Writer::default();
    let mut rest = html;
    // Once a tag does not end, no later one does either.
    let mut tags = true;
    while let Some(first) = rest.chars().next() {
        if tags && first == '<' {
            if let Some(comment) = rest.strip_prefix("<!--") {
                rest = comment.split_once("-->").map_or("", |(_, after)| after);
                continue;
            }
            let opens = rest[1..]
                .starts_with(|c: char| c.is_ascii_alphabetic() || matches!(c, '/' | '!' | '?'));
            if opens {
                if let Some(end) = tag_end(rest) {
                    writer.tag(&rest[1..end]);
                    rest = &rest[end + 1..];
                    continue;
                }
                tags = false;
            }
        }
        let (c, length) = entity(rest).unwrap_or((first, first.len_utf8()));
        writer.character(c);
        rest = &rest[length..];
    }
    writer.finish()
}

/// Where the `>` of the tag at the start of `tag` is. One inside a quoted
/// attribute value does not count.
fn tag_end(tag: &str) -> Option<usize> {
    let mut quote = None;
    let mut previous = 0;
    for (index, byte) in tag.bytes().enumerate() {
        match quote {
            Some(open) if byte == open => quote = None,
            Some(_) => {}
            None if byte == b'>' => return Some(index),
            None if previous == b'=' && matches!(byte, b'"' | b'\'') => quote = Some(byte),
            None => {}
        }
        if !byte.is_ascii_whitespace() {
            previous = byte;
        }
    }
    None
}

/// The character an entity at the start of `text` stands for, and its length.
fn entity(text: &str) -> Option<(char, usize)> {
    let body = text.strip_prefix('&')?;
    let end = body.bytes().take(10).position(|byte| byte == b';')?;
    let c = match &body[..end] {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{a0}',
        name => {
            let number = name.strip_prefix('#')?;
            let (digits, radix) = match number.strip_prefix(['x', 'X']) {
                Some(hex) => (hex, 16),
                None => (number, 10),
            };
            let code = u32::from_str_radix(digits, radix).ok()?;
            char::from_u32(code)
                .filter(|c| !c.is_control() || c.is_ascii_whitespace())
                .unwrap_or(char::REPLACEMENT_CHARACTER)
        }
    };
    Some((c, end + 2))
}

/// The `href` among a tag's attributes, when it is a web or mail address.
fn link(mut attributes: &str) -> Option<Arc<str>> {
    let is_space = |c: char| c.is_ascii_whitespace() || c == '/';
    loop {
        attributes = attributes.trim_start_matches(is_space);
        if attributes.is_empty() {
            return None;
        }
        let end = attributes
            .find(|c| is_space(c) || c == '=')
            .unwrap_or(attributes.len());
        // A stray `=` is a name of its own.
        let (name, after) = attributes.split_at(end.max(1));
        attributes = after.trim_start();
        let Some(value) = attributes.strip_prefix('=') else {
            continue;
        };
        let value = value.trim_start();
        let (value, after) = match value.chars().next() {
            Some(quote @ ('"' | '\'')) => value[1..].split_once(quote).unwrap_or((&value[1..], "")),
            _ => value.split_at(
                value
                    .find(|c: char| c.is_ascii_whitespace())
                    .unwrap_or(value.len()),
            ),
        };
        attributes = after;
        if name.eq_ignore_ascii_case("href") {
            return address(value);
        }
    }
}

fn address(value: &str) -> Option<Arc<str>> {
    let mut address = String::new();
    let mut rest = value.trim();
    while let Some(first) = rest.chars().next() {
        let (c, length) = entity(rest).unwrap_or((first, first.len_utf8()));
        if c.is_whitespace() || c.is_control() || address.len() > MAX_LINK {
            return None;
        }
        address.push(c);
        rest = &rest[length..];
    }
    let (scheme, _) = address.split_once(':')?;
    ["http", "https", "mailto"]
        .iter()
        .any(|allowed| scheme.eq_ignore_ascii_case(allowed))
        .then(|| address.into())
}

/// Collects the text of the tags seen so far. Counters, not a tree, so that
/// unclosed and badly nested tags need no care.
#[derive(Default)]
struct Writer {
    spans: Vec<Span>,
    bold: u32,
    italic: u32,
    strikethrough: u32,
    code: u32,
    preformatted: u32,
    quote: u32,
    /// Inside the quoted message of a reply, which is dropped.
    reply: u32,
    /// The next number of each open list; `None` for unnumbered ones.
    lists: Vec<Option<u32>>,
    link: Option<Arc<str>>,
    /// Line breaks owed before the next text.
    breaks: u32,
    /// Collapsed whitespace owed before the next text.
    space: bool,
    /// The newline right after `<pre>` is not part of the text.
    skip_newline: bool,
    /// The style or link changed since the last span.
    changed: bool,
}

impl Writer {
    fn tag(&mut self, tag: &str) {
        let (closing, tag) = match tag.strip_prefix('/') {
            Some(tag) => (true, tag),
            None => (false, tag),
        };
        let end = tag
            .find(|c: char| !c.is_ascii_alphanumeric() && c != '-')
            .unwrap_or(tag.len());
        let (name, attributes) = tag.split_at(end);
        let name = name.to_ascii_lowercase();
        let count = |counter: &mut u32| {
            *counter = if closing {
                counter.saturating_sub(1)
            } else {
                counter.saturating_add(1)
            };
        };
        if name == "mx-reply" {
            count(&mut self.reply);
        }
        if self.reply > 0 {
            return;
        }
        self.changed = true;
        match name.as_str() {
            "br" => {
                self.flush();
                if !self.spans.is_empty() {
                    self.separate("\n");
                }
            }
            "b" | "strong" => count(&mut self.bold),
            "i" | "em" => count(&mut self.italic),
            "del" | "s" | "strike" => count(&mut self.strikethrough),
            "code" => count(&mut self.code),
            "a" => self.link = if closing { None } else { link(attributes) },
            "p" => self.block(2),
            "div" => self.block(1),
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                self.block(2);
                count(&mut self.bold);
            }
            "pre" => {
                self.block(1);
                count(&mut self.preformatted);
                self.skip_newline = !closing;
            }
            "blockquote" => {
                self.block(1);
                count(&mut self.quote);
            }
            "ul" | "ol" => {
                self.block(1);
                if closing {
                    self.lists.pop();
                } else {
                    self.lists.push((name == "ol").then_some(1));
                }
            }
            "li" if !closing => {
                self.block(1);
                let marker = match self.lists.last_mut() {
                    Some(Some(number)) => {
                        let marker = format!("{number}. ");
                        *number = number.saturating_add(1);
                        marker
                    }
                    _ => "• ".into(),
                };
                self.word(&marker);
            }
            _ => {}
        }
    }

    fn block(&mut self, breaks: u32) {
        self.breaks = self.breaks.max(breaks);
    }

    fn character(&mut self, c: char) {
        if self.reply > 0 || c == '\r' {
            return;
        }
        if std::mem::take(&mut self.skip_newline) && c == '\n' {
            return;
        }
        if self.preformatted == 0 && c.is_ascii_whitespace() {
            self.space = true;
        } else {
            self.word(c.encode_utf8(&mut [0; 4]));
        }
    }

    fn ends_with_newline(&self) -> bool {
        self.spans
            .last()
            .is_none_or(|span| span.text.ends_with('\n'))
    }

    /// Writes the breaks or the space owed.
    fn flush(&mut self) {
        let breaks = std::mem::take(&mut self.breaks);
        let space = std::mem::take(&mut self.space);
        let Some(last) = self.spans.last() else {
            return;
        };
        if breaks > 0 {
            // Looks no further back, however many line breaks came before.
            let written = last
                .text
                .bytes()
                .rev()
                .take(breaks as usize)
                .take_while(|byte| *byte == b'\n')
                .count();
            for _ in written..breaks as usize {
                self.separate("\n");
            }
        } else if space && !last.text.ends_with(|c: char| c.is_ascii_whitespace()) {
            self.separate(" ");
        }
    }

    /// Whitespace goes with the text before it, but never lengthens a link.
    fn separate(&mut self, whitespace: &str) {
        match self.spans.last_mut() {
            Some(last) if last.link.is_none() || last.link == self.link => {
                last.text.push_str(whitespace);
            }
            _ => {
                self.spans.push(Span {
                    text: whitespace.into(),
                    ..Span::default()
                });
                self.changed = true;
            }
        }
    }

    fn word(&mut self, text: &str) {
        self.flush();
        if self.quote > 0 && self.ends_with_newline() && text != "\n" {
            for _ in 0..self.quote.min(MAX_QUOTE_MARKS) {
                self.append("> ");
            }
        }
        self.append(text);
    }

    fn append(&mut self, text: &str) {
        if std::mem::take(&mut self.changed) || self.spans.is_empty() {
            let style = SpanStyle {
                bold: self.bold > 0,
                italic: self.italic > 0,
                strikethrough: self.strikethrough > 0,
                code: self.code > 0 || self.preformatted > 0,
            };
            let goes_on = self
                .spans
                .last()
                .is_some_and(|last| last.style == style && last.link == self.link);
            if !goes_on {
                self.spans.push(Span {
                    text: String::new(),
                    style,
                    link: self.link.clone(),
                });
            }
        }
        if let Some(span) = self.spans.last_mut() {
            span.text.push_str(text);
        }
    }

    fn finish(mut self) -> Vec<Span> {
        while let Some(last) = self.spans.last_mut() {
            let kept = last
                .text
                .trim_end_matches(|c: char| c.is_ascii_whitespace())
                .len();
            last.text.truncate(kept);
            if kept > 0 {
                break;
            }
            self.spans.pop();
        }
        self.spans
    }
}

#[cfg(test)]
mod tests;
