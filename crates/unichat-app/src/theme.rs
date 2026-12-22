//! Colours and fonts.

use eframe::egui::{Color32, Context, FontId, Theme};
use fastframe_fonts::{FontSetup, Weight};
use unichat_core::Network;

pub(crate) const SIDEBAR: Color32 = Color32::from_rgb(0x17, 0x1a, 0x21);
pub(crate) const CONTENT: Color32 = Color32::from_rgb(0x10, 0x12, 0x17);
pub(crate) const FIELD: Color32 = Color32::from_rgb(0x23, 0x27, 0x31);
pub(crate) const HOVERED: Color32 = Color32::from_rgb(0x1f, 0x23, 0x2c);
pub(crate) const SELECTED: Color32 = Color32::from_rgb(0x2c, 0x32, 0x40);
pub(crate) const TEXT: Color32 = Color32::from_rgb(0xec, 0xee, 0xf3);
pub(crate) const MUTED_TEXT: Color32 = Color32::from_rgb(0x9a, 0xa2, 0xb3);
pub(crate) const ACCENT: Color32 = Color32::from_rgb(0xf2, 0xc4, 0x4d);
pub(crate) const WARNING: Color32 = Color32::from_rgb(0xf0, 0x9a, 0x7a);
pub(crate) const ON_ACCENT: Color32 = Color32::from_rgb(0x1b, 0x1b, 0x1b);
pub(crate) const INCOMING: Color32 = Color32::from_rgb(0x20, 0x24, 0x2e);
pub(crate) const OUTGOING: Color32 = Color32::from_rgb(0x3a, 0x34, 0x22);
pub(crate) const AVATAR: Color32 = Color32::from_rgb(0x3a, 0x42, 0x54);

/// The badge for a network: its colour and short text. `None` when unknown.
pub(crate) fn network_badge(network: Network) -> Option<(Color32, &'static str)> {
    match network {
        Network::WhatsApp => Some((Color32::from_rgb(0x1f, 0x8f, 0x4e), "WA")),
        Network::Telegram => Some((Color32::from_rgb(0x1f, 0x78, 0xb4), "TG")),
        Network::Unknown => None,
    }
}

pub(crate) fn regular(size: f32) -> FontId {
    Weight::Regular.font_id(size)
}

pub(crate) fn semibold(size: f32) -> FontId {
    Weight::SemiBold.font_id(size)
}

pub(crate) fn monospace(size: f32) -> FontId {
    FontId::monospace(size)
}

pub(crate) fn install(ctx: &Context) {
    let mut fonts = FontSetup::default().definitions();
    let rendering = fastframe_text::detect();
    rendering.apply_to(&mut fonts);
    ctx.set_fonts(fonts);
    ctx.set_theme(Theme::Dark);
    ctx.all_styles_mut(|style| {
        rendering.apply_to_visuals(&mut style.visuals);
        style.visuals.panel_fill = CONTENT;
        style.visuals.text_edit_bg_color = Some(FIELD);
        style.visuals.selection.bg_fill = ACCENT.gamma_multiply(0.35);
        style.visuals.selection.stroke.color = ACCENT;
    });
}
