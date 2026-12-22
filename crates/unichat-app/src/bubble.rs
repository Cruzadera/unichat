//! One message as a bubble of selectable text with links.

use std::ops::Range;

use eframe::egui::{
    Color32, CornerRadius, CursorIcon, FontId, Galley, OpenUrl, Rect, Response, Role, Sense,
    Stroke, TextFormat, Ui, Vec2, WidgetInfo, pos2, text::LayoutJob,
    text_selection::LabelSelectionState, vec2,
};
use unichat_core::{AttachmentKind, Message, Span};

use crate::theme;

const PADDING: Vec2 = vec2(10.0, 7.0);
const TEXT_SIZE: f32 = 14.5;
const TIME_SIZE: f32 = 11.0;
/// Of the width of the timeline.
const MAX_WIDTH: f32 = 0.7;

/// Draws the message at the side of whoever sent it and returns where.
pub(crate) fn show(ui: &mut Ui, message: &Message, time: &str) -> Rect {
    let (job, links) = layout(&content(message), ui.available_width() * MAX_WIDTH);
    let galley = ui.painter().layout_job(job);
    let time_galley = ui.painter().layout_no_wrap(
        time.to_owned(),
        theme::regular(TIME_SIZE),
        theme::MUTED_TEXT,
    );
    let size = vec2(
        galley.size().x.max(time_galley.size().x),
        galley.size().y + time_galley.size().y,
    ) + 2.0 * PADDING;
    let row = vec2(ui.available_width(), size.y);
    let (row, _) = ui.allocate_exact_size(row, Sense::hover());
    let left = if message.outgoing {
        row.right() - size.x
    } else {
        row.left()
    };
    let bubble = Rect::from_min_size(pos2(left, row.top()), size);

    let text_at = bubble.min + PADDING;
    let response = ui.interact(
        Rect::from_min_size(text_at, galley.size()),
        ui.scope_id().with(("message", message.id.as_str())),
        Sense::click_and_drag(),
    );
    let who = if message.outgoing {
        "You"
    } else {
        &message.sender_name
    };
    response.widget_info(|| {
        let name = format!("{who}: {}, {time}", galley.text());
        WidgetInfo::labeled(Role::Label, true, name)
    });
    if !ui.is_rect_visible(bubble) {
        return bubble;
    }
    let fill = if message.outgoing {
        theme::OUTGOING
    } else {
        theme::INCOMING
    };
    ui.painter()
        .rect_filled(bubble, CornerRadius::same(10), fill);
    ui.painter().galley(
        bubble.max - PADDING - time_galley.size(),
        time_galley,
        theme::MUTED_TEXT,
    );
    LabelSelectionState::label_text_selection(
        ui,
        &response,
        text_at,
        galley.clone(),
        theme::TEXT,
        Stroke::NONE,
    );
    follow_link(ui, response, &galley, &links, text_at.to_vec2());
    bubble
}

/// Shows the address of the link under the pointer and opens it on a click.
fn follow_link(ui: &Ui, response: Response, galley: &Galley, links: &[Link], at: Vec2) {
    let Some(pointer) = response.hover_pos().or(response.interact_pointer_pos()) else {
        return;
    };
    let Some(index) = character_at(galley, pointer - at) else {
        return;
    };
    let Some((_, address)) = links.iter().find(|(range, _)| range.contains(&index)) else {
        return;
    };
    ui.set_cursor_icon(CursorIcon::PointingHand);
    if response.clicked() {
        ui.ctx().open_url(OpenUrl::new_tab(address));
    }
    response.on_hover_text_at_pointer(address);
}

/// The character drawn at `position`, not merely the closest one.
fn character_at(galley: &Galley, position: eframe::egui::Pos2) -> Option<usize> {
    let mut before = 0;
    for row in &galley.rows {
        if row.rect().y_range().contains(position.y) {
            let x = position.x - row.pos.x;
            return row
                .glyphs
                .iter()
                .position(|glyph| (glyph.pos.x..glyph.pos.x + glyph.advance_width).contains(&x))
                .map(|index| before + index);
        }
        before += row.glyphs.len() + usize::from(row.ends_with_newline);
    }
    None
}

/// The attachments as lines of their own, then the text.
fn content(message: &Message) -> Vec<Span> {
    let plain = |text: String| Span {
        text,
        ..Span::default()
    };
    let mut lines: Vec<_> = message
        .attachments
        .iter()
        .map(|attachment| {
            let kind = match attachment.kind {
                AttachmentKind::Image => "Photo",
                AttachmentKind::Video => "Video",
                AttachmentKind::Audio => "Audio",
                AttachmentKind::File => "File",
            };
            format!("{kind}: {}", attachment.file_name)
        })
        .collect();
    let text = if message.spans.is_empty() {
        linkified(&message.body)
    } else {
        message.spans.clone()
    };
    if !text.is_empty() && !lines.is_empty() {
        lines.push(String::new());
    }
    let mut content = Vec::new();
    if !lines.is_empty() {
        content.push(plain(lines.join("\n")));
    }
    content.extend(text);
    content
}

/// Unformatted text with its `http` and `https` addresses as links.
fn linkified(text: &str) -> Vec<Span> {
    let lower = text.to_ascii_lowercase();
    let mut spans = Vec::new();
    let mut done = 0;
    for (start, _) in lower.match_indices("http") {
        let rest = &lower[start..];
        let Some(scheme) = ["http://", "https://"]
            .into_iter()
            .find(|scheme| rest.starts_with(scheme))
        else {
            continue;
        };
        let inside_word = text[..start].ends_with(char::is_alphanumeric);
        if start < done || inside_word {
            continue;
        }
        let end = text[start..]
            .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"'))
            .map_or(text.len(), |length| start + length);
        let address = without_punctuation(&text[start..end]);
        if address.len() <= scheme.len() {
            continue;
        }
        if start > done {
            spans.push(Span {
                text: text[done..start].into(),
                ..Span::default()
            });
        }
        spans.push(Span {
            text: address.into(),
            link: Some(address.into()),
            ..Span::default()
        });
        done = start + address.len();
    }
    if done < text.len() {
        spans.push(Span {
            text: text[done..].into(),
            ..Span::default()
        });
    }
    spans
}

/// Drops what closes the sentence around an address rather than the address.
fn without_punctuation(mut address: &str) -> &str {
    while let Some(last) = address.chars().last() {
        let closes = |open: char| address.matches(last).count() > address.matches(open).count();
        let trailing = match last {
            '.' | ',' | ';' | ':' | '!' | '?' | '\'' => true,
            ')' => closes('('),
            ']' => closes('['),
            _ => false,
        };
        if !trailing {
            break;
        }
        address = &address[..address.len() - last.len_utf8()];
    }
    address
}

/// The characters of a link and its address.
type Link = (Range<usize>, String);

fn layout(spans: &[Span], width: f32) -> (LayoutJob, Vec<Link>) {
    let mut job = LayoutJob::default();
    job.wrap.max_width = width - 2.0 * PADDING.x;
    let mut links = Vec::new();
    let mut characters = 0;
    for span in spans {
        let style = span.style;
        let font: FontId = if style.code {
            theme::monospace(TEXT_SIZE - 1.0)
        } else if style.bold {
            theme::semibold(TEXT_SIZE)
        } else {
            theme::regular(TEXT_SIZE)
        };
        let color = if span.link.is_some() {
            theme::ACCENT
        } else {
            theme::TEXT
        };
        let line = |on: bool| {
            if on {
                Stroke::new(1.0, color)
            } else {
                Stroke::NONE
            }
        };
        let format = TextFormat {
            italics: style.italic,
            strikethrough: line(style.strikethrough),
            underline: line(span.link.is_some()),
            background: if style.code {
                theme::FIELD
            } else {
                Color32::TRANSPARENT
            },
            ..TextFormat::simple(font, color)
        };
        job.append(&span.text, 0.0, format);
        let end = characters + span.text.chars().count();
        if let Some(address) = &span.link {
            links.push((characters..end, address.clone()));
        }
        characters = end;
    }
    (job, links)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn links(text: &str) -> Vec<String> {
        let spans = linkified(text);
        let joined: String = spans.iter().map(|span| span.text.as_str()).collect();
        assert_eq!(joined, text);
        spans.into_iter().filter_map(|span| span.link).collect()
    }

    #[test]
    fn plain_web_addresses_are_links() {
        assert_eq!(
            links("See https://a.test/x, or (HTTP://b.test/w_(1)). Ok?"),
            ["https://a.test/x", "HTTP://b.test/w_(1)"]
        );
        assert_eq!(
            links("https://a.test/?q=http://c.test"),
            ["https://a.test/?q=http://c.test"]
        );
        for text in [
            "no address",
            "http://",
            "xhttps://a.test",
            "ftp://a.test",
            "javascript:x",
        ] {
            assert!(links(text).is_empty(), "{text}");
        }
    }
}
