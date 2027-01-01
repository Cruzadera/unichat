//! The rounded search field, the keys that reach it and leave it, and the bar
//! other fields share with it.

use eframe::egui::{
    Align, Context, CornerRadius, Frame, Id, Key, Layout, Margin, Modifiers, Role, Sense, Stroke,
    StrokeKind, TextEdit, Ui, Vec2, vec2,
};

use crate::{composer, icons, theme};

const HEIGHT: f32 = 36.0;
const ICON: f32 = 16.0;
/// Kept at the end of the bar for the shortcut or the clear button.
const TRAILING: f32 = 44.0;

/// Ctrl+K reaches the field `id`, and Esc in it clears it and leaves. Call this
/// before anything is drawn: text fields delete on Ctrl+K, and other things
/// close on Esc. True when Ctrl+K was pressed.
pub(crate) fn keys(ctx: &Context, id: Id, query: &mut String) -> bool {
    // A dialog keeps the keyboard to itself.
    if ctx.memory(|memory| memory.top_modal_layer().is_some()) {
        return false;
    }
    let reached = ctx.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::K));
    if reached {
        ctx.memory_mut(|memory| memory.request_focus(id));
    }
    escape(ctx, id, query);
    reached
}

/// Esc in the field `id` clears it and leaves. Call before what would also
/// close on it is drawn.
pub(crate) fn escape(ctx: &Context, id: Id, query: &mut String) {
    // egui has already dropped the focus for this Esc.
    if ctx.memory(|memory| memory.had_focus_last_frame(id))
        && ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape))
    {
        query.clear();
        ctx.memory_mut(|memory| memory.surrender_focus(id));
    }
}

/// A rounded bar of `height` for the field `id` and what goes with it, outlined
/// in the accent while the field has the focus.
pub(crate) fn bar(ui: &mut Ui, id: Id, radius: u8, height: f32, contents: impl FnOnce(&mut Ui)) {
    let colors = theme::colors(ui.visuals());
    let edge = if ui.memory(|memory| memory.has_focus(id)) {
        colors.accent
    } else {
        colors.field
    };
    let bar = Frame::new()
        .fill(colors.field)
        .stroke(Stroke::new(1.0, edge))
        .corner_radius(radius)
        .inner_margin(Margin::symmetric(11, 0));
    bar.show(ui, |ui| {
        let size = vec2(ui.available_width(), height);
        ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
            ui.set_min_size(size);
            contents(ui);
        });
    });
}

/// The field: `hint` is what it says while empty, `name` what screen readers
/// know it by, and `shortcut` the keys that reach it, if any.
pub(crate) fn field(
    ui: &mut Ui,
    id: Id,
    query: &mut String,
    hint: &str,
    name: &str,
    shortcut: Option<&str>,
) {
    let colors = theme::colors(ui.visuals());
    bar(ui, id, theme::SEARCH_RADIUS, HEIGHT, |ui| {
        let (area, _) = ui.allocate_exact_size(Vec2::splat(ICON), Sense::hover());
        icons::paint(ui.painter(), area, icons::SEARCH, colors.muted_text);
        let spacing = ui.spacing().item_spacing.x;
        let width = (ui.available_width() - TRAILING - spacing).max(0.0);
        let edit = TextEdit::singleline(query)
            .id(id)
            .hint_text(hint)
            .font(theme::regular(14.0))
            .frame(Frame::NONE)
            .desired_width(width);
        let response = ui.add(edit);
        ui.ctx()
            .accesskit_node_builder(response.id, |node| node.set_label(name));
        // At the end of the bar.
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if query.is_empty() {
                if let Some(keys) = shortcut {
                    keycap(ui, keys);
                }
            } else if icons::button(ui, icons::CLOSE, "Clear search", 26.0).clicked() {
                query.clear();
                ui.memory_mut(|memory| memory.request_focus(id));
            }
        });
    });
}

/// The keys of a shortcut, drawn as one.
fn keycap(ui: &mut Ui, keys: &str) {
    let colors = theme::colors(ui.visuals());
    let font = theme::regular(11.0);
    let galley = ui
        .painter()
        .layout_no_wrap(keys.into(), font, colors.muted_text);
    let size = galley.size() + vec2(10.0, 2.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    composer::name(ui, &response, Role::Label, keys);
    let edge = Stroke::new(1.0, colors.key_edge);
    ui.painter()
        .rect_stroke(rect, CornerRadius::same(5), edge, StrokeKind::Inside);
    let corner = rect.center() - galley.size() / 2.0;
    ui.painter().galley(corner, galley, colors.muted_text);
}
