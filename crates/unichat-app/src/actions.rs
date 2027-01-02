//! What can be done to a message: its menu, the buttons beside it and the full
//! emoji picker.

use eframe::egui::{Button, Popup, Pos2, Rect, Response, Role, Sense, Ui, pos2, vec2};
use unichat_core::Message;

use crate::{composer, theme};

/// The reactions offered without opening the picker.
const QUICK: [&str; 6] = ["👍", "❤️", "😂", "😮", "😢", "🙏"];
/// Each button beside a bubble.
const BESIDE: f32 = 26.0;

pub(crate) enum Action {
    Reply,
    Forward,
    Edit,
    React(&'static str),
    PickEmoji(Pos2),
}

/// The menu a right click on `response` opens. `editable` offers to rewrite the
/// message.
pub(crate) fn menu(
    response: &Response,
    message: &Message,
    editable: bool,
    action: &mut Option<Action>,
) {
    response.context_menu(|ui| {
        quick(ui, message, action);
        ui.separator();
        if ui.button("Reply").clicked() {
            *action = Some(Action::Reply);
            ui.close();
        }
        if ui.button("Forward").clicked() {
            *action = Some(Action::Forward);
            ui.close();
        }
        if editable && ui.button("Edit").clicked() {
            *action = Some(Action::Edit);
            ui.close();
        }
    });
}

/// The quick reactions, the owner's marked, and the way to all the others.
fn quick(ui: &mut Ui, message: &Message, action: &mut Option<Action>) {
    let colors = theme::colors(ui.visuals());
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for emoji in QUICK {
            let own = message
                .reactions
                .iter()
                .any(|r| r.outgoing && r.emoji == emoji);
            let response = composer::cell(ui, emoji);
            composer::name(ui, &response, Role::Button, emoji);
            if own {
                let ring = (1.5, colors.accent);
                ui.painter()
                    .circle_stroke(response.rect.center(), 15.0, ring);
            }
            let response = if own {
                response.on_hover_text("Remove your reaction")
            } else {
                response
            };
            if response.clicked() {
                *action = Some(Action::React(emoji));
                ui.close();
            }
        }
        let more = ui.add(Button::new("+").min_size(vec2(BESIDE, BESIDE)));
        composer::name(ui, &more, Role::Button, "React with any emoji");
        if more.clicked() {
            *action = Some(Action::PickEmoji(more.rect.left_bottom()));
            ui.close();
        }
    });
}

/// The buttons shown beside `bubble` while the pointer is on its row.
pub(crate) fn beside(
    ui: &mut Ui,
    message: &Message,
    editable: bool,
    bubble: Rect,
    action: &mut Option<Action>,
) {
    let colors = theme::colors(ui.visuals());
    let id = ui.scope_id().with(("beside", message.id.as_str()));
    let choosing = id.with("quick");
    let row = Rect::from_x_y_ranges(ui.max_rect().x_range(), bubble.y_range());
    if !ui.rect_contains_pointer(row) && !Popup::is_id_open(ui.ctx(), choosing) {
        return;
    }
    // Towards the middle of the timeline.
    let step = if message.outgoing { -BESIDE } else { BESIDE };
    let first = if message.outgoing {
        bubble.left() - BESIDE - 6.0
    } else {
        bubble.right() + 6.0
    };
    let top = bubble.center().y - BESIDE / 2.0;
    let button = |ui: &mut Ui, place: f32, icon: &str, name: &str| {
        let area = Rect::from_min_size(pos2(first + place * step, top), vec2(BESIDE, BESIDE));
        let response = ui.interact(area, id.with(name), Sense::click());
        if response.hovered() {
            ui.painter()
                .circle_filled(area.center(), 13.0, colors.selected);
        }
        fastframe_emoji::paint_cluster(ui, icon, area.shrink(5.0));
        composer::name(ui, &response, Role::Button, name);
        response.on_hover_text(name)
    };
    let react = button(ui, 0.0, "🙂", "Add reaction");
    if button(ui, 1.0, "↩️", "Reply to this message").clicked() {
        *action = Some(Action::Reply);
    }
    if button(ui, 2.0, "➡️", "Forward this message").clicked() {
        *action = Some(Action::Forward);
    }
    if editable && button(ui, 3.0, "✏️", "Edit this message").clicked() {
        *action = Some(Action::Edit);
    }
    Popup::from_toggle_button_response(&react)
        .id(choosing)
        .show(|ui| quick(ui, message, action));
}
