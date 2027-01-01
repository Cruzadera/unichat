//! Over the open conversation: who it is with, on which network, and who is
//! writing.

use eframe::egui::{
    Align, Frame, Label, Layout, Margin, Panel, Rect, RichText, Sense, TextureHandle, Ui,
    UiBuilder, pos2, vec2,
};
use unichat_core::{Conversation, Network};

use crate::{icons, sidebar, theme};

pub(crate) const HEIGHT: f32 = 60.0;
const AVATAR_RADIUS: f32 = 19.0;
const BACK_SIDE: f32 = 34.0;
/// The two lines of text, or the name alone.
const TEXT_HEIGHT: f32 = 40.0;
const NAME_HEIGHT: f32 = 22.0;

/// A bar over a page, on the sidebar's colour with a line under it; `margin`
/// keeps its sides.
pub(crate) fn bar<R>(
    ui: &mut Ui,
    id: &'static str,
    margin: i8,
    contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    let colors = theme::colors(ui.visuals());
    let frame = Frame::new()
        .fill(colors.sidebar)
        .inner_margin(Margin::symmetric(margin, 0));
    let top = Panel::top(id)
        .frame(frame)
        .resizable(false)
        .show_separator_line(false)
        .show(ui, contents);
    let under = top.response.rect;
    ui.painter()
        .hline(under.x_range(), under.bottom() - 0.5, (1.0, colors.line));
    top.inner
}

/// The button that leaves a page for the list, in a narrow window.
pub(crate) fn back_button(ui: &mut Ui) -> bool {
    icons::button(ui, icons::BACK, "Back to conversations", BACK_SIDE).clicked()
}

/// Draws the header of a conversation; `writing` takes the place of the second
/// line, and `back` adds the button that leaves it. True when that is clicked.
pub(crate) fn show(
    ui: &mut Ui,
    conversation: &Conversation,
    face: Option<&TextureHandle>,
    writing: Option<&str>,
    back: bool,
) -> bool {
    let colors = theme::colors(ui.visuals());
    let size = vec2(ui.available_width(), HEIGHT);
    let (mut rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let mut left_it = false;
    if back {
        let area = Rect::from_center_size(
            pos2(rect.left() + BACK_SIDE / 2.0, rect.center().y),
            vec2(BACK_SIDE, BACK_SIDE),
        );
        left_it = back_button(&mut ui.new_child(UiBuilder::new().max_rect(area)));
        rect.min.x = area.right() + 8.0;
    }
    let center = pos2(rect.left() + AVATAR_RADIUS, rect.center().y);
    sidebar::paint_avatar(
        ui.painter(),
        center,
        AVATAR_RADIUS,
        conversation,
        face,
        colors.sidebar,
    );
    let (line, color) = match writing {
        Some(writing) => (Some(writing.to_owned()), colors.accent),
        None => (second_line(conversation), colors.muted_text),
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
        ui.add(Label::new(name.color(colors.text)).truncate());
        if let Some(line) = line {
            let line = RichText::new(line).font(theme::regular(12.0));
            ui.add(Label::new(line.color(color)).truncate());
        }
    });
    left_it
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
