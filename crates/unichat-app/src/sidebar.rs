//! The unified conversation list.

use std::collections::HashMap;
use std::sync::Arc;

use eframe::egui::{
    Align2, Color32, Context, CornerRadius, FontId, Galley, Id, Painter, Pos2, Rect, Response,
    Role, ScrollArea, Sense, Stroke, TextureFilter, TextureHandle, TextureOptions, Ui, Vec2,
    WidgetInfo,
    epaint::RectShape,
    pos2,
    text::{LayoutJob, TextWrapping},
    vec2,
};
use jiff::Zoned;
use unichat_core::{Conversation, ConversationId, Network};

use crate::{
    icons,
    images::{self, Images, Picture},
    pins::Pins,
    theme, time, typing,
};

const ROW_HEIGHT: f32 = 62.0;
const AVATAR_RADIUS: f32 = 21.0;
const PADDING: f32 = 10.0;
const BADGE_SIDE: f32 = 18.0;
/// The side of the network icons in `assets/networks`.
const ICON_PIXELS: u32 = 72;

/// Draws the visible rows and returns the conversation clicked, if any.
/// What the owner chose to do with a conversation.
#[derive(Clone, Copy)]
pub(crate) enum RowAction {
    Open,
    MarkRead,
    MarkUnread,
    Pin(bool),
}

pub(crate) fn conversations(
    ui: &mut Ui,
    conversations: &[&Conversation],
    selected: Option<&ConversationId>,
    now: &Zoned,
    typing: &HashMap<ConversationId, Vec<String>>,
    pins: &Pins,
    images: &mut Images,
) -> Option<(ConversationId, RowAction)> {
    let mut chosen = None;
    ui.spacing_mut().item_spacing.y = 2.0;
    ScrollArea::vertical().auto_shrink(false).show_rows(
        ui,
        ROW_HEIGHT,
        conversations.len(),
        |ui, visible| {
            for conversation in &conversations[visible] {
                let is_selected = selected == Some(&conversation.id);
                let writing = typing.get(&conversation.id);
                let writing = writing.and_then(|names| typing::line(names, &conversation.name));
                let pinned = pins.contains(&conversation.id);
                let writing = writing.as_deref();
                // Asked for only here, where the row is on screen.
                let face = face(images, conversation);
                let face = face.as_ref();
                let response = row(ui, conversation, face, is_selected, pinned, now, writing);
                let mut action = response.clicked().then_some(RowAction::Open);
                response.context_menu(|ui| {
                    if ui.button(if pinned { "Unpin" } else { "Pin" }).clicked() {
                        action = Some(RowAction::Pin(!pinned));
                        ui.close();
                    }
                    if conversation.unread_count > 0 {
                        if ui.button("Mark as read").clicked() {
                            action = Some(RowAction::MarkRead);
                        }
                    } else if ui.button("Mark as unread").clicked() {
                        action = Some(RowAction::MarkUnread);
                    }
                });
                if let Some(action) = action {
                    chosen = Some((conversation.id.clone(), action));
                }
            }
        },
    );
    chosen
}

/// The picture of `conversation`, asked for if it has one not here yet. Call
/// only for what is on screen.
pub(crate) fn face(images: &mut Images, conversation: &Conversation) -> Option<TextureHandle> {
    let avatar = conversation.avatar.as_ref()?;
    images.portrait(avatar, &conversation.id);
    match images.see(avatar) {
        Picture::Ready(texture) => Some(texture.clone()),
        Picture::Loading | Picture::Failed => None,
    }
}

fn row(
    ui: &mut Ui,
    conversation: &Conversation,
    face: Option<&TextureHandle>,
    selected: bool,
    pinned: bool,
    now: &Zoned,
    writing: Option<&str>,
) -> Response {
    let colors = theme::colors(ui.visuals());
    let size = vec2(ui.available_width(), ROW_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| {
        WidgetInfo::selected(
            Role::Button,
            ui.is_enabled(),
            selected,
            accessible_name(conversation, pinned, writing),
        )
    });

    let painter = ui.painter_at(rect);
    let background = if selected {
        colors.selected
    } else if response.hovered() {
        colors.hovered
    } else {
        colors.sidebar
    };
    let radius = CornerRadius::same(theme::ROW_RADIUS);
    painter.rect_filled(rect, radius, background);
    if response.has_focus() {
        painter.rect_stroke(
            rect.shrink(1.0),
            radius,
            Stroke::new(1.5, colors.accent),
            eframe::egui::StrokeKind::Inside,
        );
    }

    let avatar = pos2(rect.left() + PADDING + AVATAR_RADIUS, rect.center().y);
    paint_avatar(
        &painter,
        avatar,
        AVATAR_RADIUS,
        conversation,
        face,
        background,
    );

    let left = avatar.x + AVATAR_RADIUS + 12.0;
    let right = rect.right() - PADDING;
    let name_y = rect.top() + 21.0;
    let preview_y = rect.top() + 42.0;
    // Something waiting that the owner has not silenced or opened.
    let loud = (conversation.unread_count > 0 || conversation.marked_unread)
        && !conversation.muted
        && !selected;

    let mut name_right = right;
    let mut preview_right = right;
    if let Some(last) = &conversation.last_message {
        let (font, color) = if loud {
            (theme::bold(12.0), colors.accent)
        } else {
            (theme::regular(12.0), colors.muted_text)
        };
        let sent_at = painter.text(
            pos2(right, name_y),
            Align2::RIGHT_CENTER,
            time::short(last.sent_at, now),
            font,
            color,
        );
        name_right = sent_at.left() - 8.0;
    }
    if conversation.unread_count > 0 {
        preview_right = paint_unread(&painter, pos2(right, preview_y), conversation).left() - 8.0;
    }

    // From the right, before the count.
    for (shown, icon) in [(conversation.muted, icons::MUTE), (pinned, icons::PIN)] {
        if shown {
            let center = pos2(preview_right - 7.0, preview_y);
            let area = Rect::from_center_size(center, Vec2::splat(14.0));
            icons::paint(&painter, area, icon, colors.muted_text);
            preview_right = area.left() - 6.0;
        }
    }
    paint_line(
        &painter,
        pos2(left, name_y),
        name_right,
        &conversation.name,
        if loud {
            theme::bold(14.5)
        } else {
            theme::medium(14.5)
        },
        colors.text,
    );
    let preview_color = if loud { colors.text } else { colors.muted_text };
    let preview = conversation.last_message.as_ref();
    let preview = preview.map(|last| (last.text.as_str(), preview_color));
    let writing = writing.map(|line| (line, colors.accent));
    if let Some((text, color)) = writing.or(preview) {
        paint_line(
            &painter,
            pos2(left, preview_y),
            preview_right,
            text,
            theme::regular(13.0),
            color,
        );
    }
    response
}

/// What a screen reader says for a row; the row itself is only painted.
fn accessible_name(conversation: &Conversation, pinned: bool, writing: Option<&str>) -> String {
    let mut name = conversation.name.clone();
    match conversation.network {
        Network::WhatsApp => name.push_str(", WhatsApp"),
        Network::Telegram => name.push_str(", Telegram"),
        Network::Unknown => {}
    }
    if conversation.unread_count > 0 {
        name.push_str(&format!(", {} unread", conversation.unread_count));
    }
    if conversation.muted {
        name.push_str(", muted");
    }
    if pinned {
        name.push_str(", pinned");
    }
    if let Some(line) = writing {
        name.push_str(", ");
        name.push_str(line);
    }
    name
}

/// The round picture or initials of a conversation, with the badge of its
/// network ringed in the colour `behind`.
pub(crate) fn paint_avatar(
    painter: &Painter,
    center: Pos2,
    radius: f32,
    conversation: &Conversation,
    face: Option<&TextureHandle>,
    behind: Color32,
) {
    let colors = theme::colors(&painter.ctx().global_style().visuals);
    if let Some(face) = face {
        // The middle square of the picture, cut to a circle.
        let size = face.resolution_vec2();
        let side = size.x.min(size.y).max(1.0);
        let uv = Rect::from_center_size(pos2(0.5, 0.5), vec2(side / size.x, side / size.y));
        let area = Rect::from_center_size(center, Vec2::splat(radius * 2.0));
        let shape = RectShape::filled(area, CornerRadius::same(radius as u8), Color32::WHITE);
        painter.add(shape.with_texture(face.id(), uv));
    } else {
        painter.circle_filled(center, radius, colors.avatar);
        painter.text(
            center,
            Align2::CENTER_CENTER,
            initials(&conversation.name),
            theme::semibold((radius * 2.0 / 3.0).round()),
            colors.text,
        );
    }
    if let Some((name, png)) = theme::network_icon(conversation.network)
        && let Some(icon) = network_texture(painter.ctx(), name, png)
    {
        let corner = Vec2::splat(radius * 2.0 / 3.0);
        let badge = Rect::from_center_size(center + corner, Vec2::splat(BADGE_SIDE));
        // The ring separates the badge from the avatar.
        painter.circle_filled(badge.center(), BADGE_SIDE / 2.0 + 2.0, behind);
        let whole = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
        painter.image(icon.id(), badge, whole, Color32::WHITE);
    }
}

/// The texture of a network's icon, decoded the first time it is painted.
fn network_texture(ctx: &Context, name: &'static str, png: &[u8]) -> Option<TextureHandle> {
    let id = Id::unique(name);
    if let Some(texture) = ctx.data(|data| data.get_temp::<TextureHandle>(id)) {
        return Some(texture);
    }
    let picture = images::decode_source(png, ICON_PIXELS)?;
    // Mipmaps keep the shape smooth at a quarter of its size.
    let options = TextureOptions {
        mipmap_mode: Some(TextureFilter::Linear),
        ..TextureOptions::LINEAR
    };
    let texture = ctx.load_texture(name, picture, options);
    ctx.data_mut(|data| data.insert_temp(id, texture.clone()));
    Some(texture)
}

fn paint_unread(painter: &Painter, right_center: Pos2, conversation: &Conversation) -> Rect {
    let colors = theme::colors(&painter.ctx().global_style().visuals);
    let (fill, color) = if conversation.muted {
        (colors.avatar, colors.text)
    } else {
        (colors.accent, colors.on_accent)
    };
    let count = match conversation.unread_count {
        count @ 0..=999 => count.to_string(),
        _ => "999+".into(),
    };
    let galley = painter.layout_no_wrap(count, theme::semibold(11.5), color);
    let size = vec2((galley.size().x + 12.0).max(20.0), 20.0);
    let pill = Rect::from_min_size(right_center - vec2(size.x, size.y / 2.0), size);
    painter.rect_filled(pill, CornerRadius::same(10), fill);
    painter.galley(pill.center() - galley.size() / 2.0, galley, color);
    pill
}

/// One line of text, vertically centred on `left_center`, cut with "…" at `right`.
fn paint_line(
    painter: &Painter,
    left_center: Pos2,
    right: f32,
    text: &str,
    font: FontId,
    color: Color32,
) {
    let mut job = LayoutJob::simple_singleline(text.replace('\n', " "), font, color);
    job.wrap = TextWrapping::truncate_at_width((right - left_center.x).max(0.0));
    let galley: Arc<Galley> = painter.layout_job(job);
    painter.galley(
        left_center - vec2(0.0, galley.size().y / 2.0),
        galley,
        color,
    );
}

/// The first letter of the first two words that start with one.
fn initials(name: &str) -> String {
    name.split_whitespace()
        .filter_map(|word| word.chars().next())
        .filter(|c| c.is_alphanumeric())
        .take(2)
        .flat_map(char::to_uppercase)
        .collect()
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Context, RawInput, Shape, TextureId};

    use super::*;

    /// What the picture of a conversation on `network` is painted with, drawn
    /// twice: the number of shapes, the texts and the textures by name.
    fn painted(network: Network) -> (usize, Vec<String>, Vec<(TextureId, String)>) {
        let ctx = Context::default();
        theme::install(&ctx);
        let conversation = Conversation {
            id: ConversationId::new("room"),
            network,
            name: "Ada Example".into(),
            last_message: None,
            unread_count: 0,
            muted: false,
            is_group: false,
            marked_unread: false,
            avatar: None,
            pinned: Vec::new(),
            members: Vec::new().into(),
        };
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            for x in [50.0, 150.0] {
                paint_avatar(
                    ui.painter(),
                    pos2(x, 50.0),
                    AVATAR_RADIUS,
                    &conversation,
                    None,
                    theme::DARK.sidebar,
                );
            }
        });
        let mut texts = Vec::new();
        let mut textures = Vec::new();
        for clipped in &output.shapes {
            if let Shape::Text(text) = &clipped.shape {
                texts.push(text.galley.text().to_owned());
            }
            let texture = clipped.shape.texture_id();
            if texture != TextureId::default() {
                let manager = ctx.tex_manager();
                let name = manager.read().meta(texture).unwrap().name.clone();
                textures.push((texture, name));
            }
        }
        // Nothing draws them here.
        output.textures_delta.clear();
        (output.shapes.len(), texts, textures)
    }

    #[test]
    fn a_conversation_shows_the_icon_of_its_network() {
        for (network, icon) in [
            (Network::WhatsApp, "whatsapp icon"),
            (Network::Telegram, "telegram icon"),
        ] {
            let (_, texts, textures) = painted(network);
            assert_eq!(texts, ["AE", "AE"]);
            // Loaded once, however many times it is painted.
            assert_eq!(textures.len(), 2);
            assert_eq!(textures[0], textures[1]);
            assert_eq!(textures[0].1, icon);
        }
    }

    #[test]
    fn a_conversation_of_an_unknown_network_has_no_badge() {
        let (shapes, texts, textures) = painted(Network::Unknown);
        // The circle and the initials, twice.
        assert_eq!(shapes, 4);
        assert_eq!(texts, ["AE", "AE"]);
        assert_eq!(textures, []);
    }

    #[test]
    fn initials_skip_words_without_a_leading_letter() {
        assert_eq!(initials("María Sample"), "MS");
        assert_eq!(initials("Dentist (fictional)"), "D");
        assert_eq!(initials("🎉"), "");
    }
}
