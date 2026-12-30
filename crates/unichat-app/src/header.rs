//! Over the open conversation: who it is with, on which network, and who is
//! writing.

use eframe::egui::{
    Align, Label, Layout, Rect, RichText, Sense, TextureHandle, Ui, UiBuilder, pos2, vec2,
};
use unichat_core::{Conversation, Network};

use crate::{sidebar, theme};

pub(crate) const HEIGHT: f32 = 60.0;
const AVATAR_RADIUS: f32 = 19.0;
/// The two lines of text, or the name alone.
const TEXT_HEIGHT: f32 = 40.0;
const NAME_HEIGHT: f32 = 22.0;

/// Draws the header; `writing` takes the place of the second line.
pub(crate) fn show(
    ui: &mut Ui,
    conversation: &Conversation,
    face: Option<&TextureHandle>,
    writing: Option<&str>,
) {
    let size = vec2(ui.available_width(), HEIGHT);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let center = pos2(rect.left() + AVATAR_RADIUS, rect.center().y);
    sidebar::paint_avatar(
        ui.painter(),
        center,
        AVATAR_RADIUS,
        conversation,
        face,
        theme::SIDEBAR,
    );
    let (line, color) = match writing {
        Some(writing) => (Some(writing.to_owned()), theme::ACCENT),
        None => (second_line(conversation), theme::MUTED_TEXT),
    };
    let height = if line.is_some() {
        TEXT_HEIGHT
    } else {
        NAME_HEIGHT
    };
    let left = center.x + AVATAR_RADIUS + 12.0;
    let area = Rect::from_min_max(
        pos2(left, center.y - height / 2.0),
        pos2(rect.right(), center.y + height / 2.0),
    );
    let builder = UiBuilder::new()
        .max_rect(area)
        .layout(Layout::top_down(Align::Min));
    ui.scope_builder(builder, |ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        let name = RichText::new(&conversation.name).font(theme::semibold(16.0));
        ui.add(Label::new(name.color(theme::TEXT)).truncate());
        if let Some(line) = line {
            let line = RichText::new(line).font(theme::regular(12.0));
            ui.add(Label::new(line.color(color)).truncate());
        }
    });
}

/// The network of a conversation and whether it is a group.
fn second_line(conversation: &Conversation) -> Option<String> {
    let network = match conversation.network {
        Network::WhatsApp => Some("WhatsApp"),
        Network::Telegram => Some("Telegram"),
        Network::Unknown => None,
    };
    let group = conversation.is_group.then_some("Group");
    let parts: Vec<&str> = [network, group].into_iter().flatten().collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}
