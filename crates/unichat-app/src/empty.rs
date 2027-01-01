//! What fills a pane with nothing to show: an icon, a title and a hint.

use eframe::egui::{
    Align, CornerRadius, Frame, Id, Label, Layout, Margin, RichText, Sense, Stroke, Ui, Vec2, vec2,
};

use crate::{icons, theme};

/// What starts the backend that UniChat runs.
const START: &str = "systemctl --user start unichat-backend";
/// The widest a hint is, to stay easy to read.
const HINT_WIDTH: f32 = 380.0;
const CIRCLE: f32 = 72.0;

/// Draws `contents` in the middle of the room left. `id` tells apart what is
/// centred: its height is learnt by drawing it.
pub(crate) fn centred<R>(ui: &mut Ui, id: Id, contents: impl FnOnce(&mut Ui) -> R) -> R {
    let known: f32 = ui.data(|data| data.get_temp(id)).unwrap_or_default();
    ui.add_space(((ui.available_height() - known) / 2.0).max(0.0));
    let drawn = ui.vertical_centered(contents);
    let height = drawn.response.rect.height();
    if (height - known).abs() > 0.5 {
        ui.data_mut(|data| data.insert_temp(id, height));
        ui.ctx()
            .request_discard("something centred changed its height");
    }
    drawn.inner
}

/// An empty or failed state, with `extra` under its hint.
pub(crate) fn state(
    ui: &mut Ui,
    icon: icons::Icon,
    title: &str,
    hint: &str,
    extra: impl FnOnce(&mut Ui),
) {
    let colors = theme::colors(ui.visuals());
    centred(ui, Id::unique(("empty", title)), |ui| {
        ui.spacing_mut().item_spacing.y = 12.0;
        let (circle, _) = ui.allocate_exact_size(Vec2::splat(CIRCLE), Sense::hover());
        ui.painter()
            .circle_filled(circle.center(), CIRCLE / 2.0, colors.field);
        let area = eframe::egui::Rect::from_center_size(circle.center(), Vec2::splat(34.0));
        icons::paint(ui.painter(), area, icon, colors.accent);
        let heading = RichText::new(title)
            .font(theme::semibold(18.0))
            .color(colors.text);
        ui.add(Label::new(heading).wrap());
        let width = ui.available_width().min(HINT_WIDTH);
        ui.allocate_ui(vec2(width, 0.0), |ui| {
            ui.vertical_centered(|ui| {
                ui.add(Label::new(RichText::new(hint).color(colors.muted_text)).wrap());
            });
        });
        extra(ui);
    });
}

/// Said where the conversations would be while there are none to show and the
/// backend does not answer; `own` when UniChat runs it, and can tell how.
pub(crate) fn backend_down(ui: &mut Ui, own: bool) {
    let hint = if own {
        "UniChat reconnects by itself as soon as it answers. To start it:"
    } else {
        "UniChat reconnects by itself as soon as it answers."
    };
    state(ui, icons::PLUG, "The backend is not running", hint, |ui| {
        if own {
            command(ui, START);
        }
    });
}

/// A command in a box, with a button that copies it.
fn command(ui: &mut Ui, command: &str) {
    let colors = theme::colors(ui.visuals());
    let text = RichText::new(command)
        .font(theme::monospace(13.0))
        .color(colors.text);
    let font = theme::monospace(13.0);
    let line = ui
        .painter()
        .layout_no_wrap(command.into(), font, colors.text);
    // The text, the button and the margins around them.
    let width = (line.size().x + 62.0).min(ui.available_width());
    let size = vec2(width, 46.0);
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
        Frame::new()
            .fill(colors.code_box)
            .stroke(Stroke::new(1.0, colors.outline))
            .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS))
            .inner_margin(Margin {
                left: 14,
                right: 8,
                top: 7,
                bottom: 7,
            })
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let room = (ui.available_width() - 30.0 - ui.spacing().item_spacing.x).max(0.0);
                    ui.allocate_ui(vec2(room, 0.0), |ui| {
                        ui.add(Label::new(text).wrap());
                    });
                    if icons::button(ui, icons::COPY, "Copy command", 30.0).clicked() {
                        ui.ctx().copy_text(command.into());
                    }
                });
            });
    });
}
