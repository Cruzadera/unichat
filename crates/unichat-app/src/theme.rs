//! Colours and fonts. The colours are named for what they are for and taken
//! from the Catppuccin Mocha palette (MIT, https://catppuccin.com), with yellow
//! as the accent.

use eframe::egui::{Color32, Context, FontId, Stroke, Theme};
use fastframe_fonts::{FontSetup, Weight};
use unichat_core::Network;

const fn rgb(hex: u32) -> Color32 {
    let [_, r, g, b] = hex.to_be_bytes();
    Color32::from_rgb(r, g, b)
}

// The palette, used only through the names below.
const CRUST: Color32 = rgb(0x11111b);
const MANTLE: Color32 = rgb(0x181825);
const BASE: Color32 = rgb(0x1e1e2e);
const SURFACE0: Color32 = rgb(0x313244);
const SURFACE1: Color32 = rgb(0x45475a);
const SURFACE2: Color32 = rgb(0x585b70);
const SUBTEXT0: Color32 = rgb(0xa6adc8);
const PALETTE_TEXT: Color32 = rgb(0xcdd6f4);
const YELLOW: Color32 = rgb(0xf9e2af);
const PEACH: Color32 = rgb(0xfab387);
const GREEN: Color32 = rgb(0xa6e3a1);
const BLUE: Color32 = rgb(0x89b4fa);

pub(crate) const SIDEBAR: Color32 = MANTLE;
pub(crate) const CONTENT: Color32 = BASE;
pub(crate) const FIELD: Color32 = SURFACE0;
/// Between the sidebar and a field, to tell hovering from choosing.
pub(crate) const HOVERED: Color32 = rgb(0x25_2536);
pub(crate) const SELECTED: Color32 = SURFACE0;
pub(crate) const TEXT: Color32 = PALETTE_TEXT;
pub(crate) const MUTED_TEXT: Color32 = SUBTEXT0;
pub(crate) const ACCENT: Color32 = YELLOW;
pub(crate) const WARNING: Color32 = PEACH;
/// Text on the accent and on the network badges.
pub(crate) const ON_ACCENT: Color32 = CRUST;
pub(crate) const INCOMING: Color32 = SURFACE0;
/// The accent, faint over the content.
pub(crate) const OUTGOING: Color32 = rgb(0x45_4142);
pub(crate) const AVATAR: Color32 = SURFACE1;

/// The badge for a network: its colour and short text. `None` when unknown.
pub(crate) fn network_badge(network: Network) -> Option<(Color32, &'static str)> {
    match network {
        Network::WhatsApp => Some((GREEN, "WA")),
        Network::Telegram => Some((BLUE, "TG")),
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
        // What egui draws by itself: menus, windows and buttons.
        let visuals = &mut style.visuals;
        visuals.window_fill = MANTLE;
        visuals.extreme_bg_color = CRUST;
        visuals.faint_bg_color = HOVERED;
        visuals.window_stroke = Stroke::new(1.0, SURFACE1);
        visuals.hyperlink_color = ACCENT;
        visuals.warn_fg_color = WARNING;
        visuals.override_text_color = None;
        let widgets = &mut visuals.widgets;
        widgets.noninteractive.fg_stroke.color = TEXT;
        widgets.noninteractive.bg_stroke.color = SURFACE1;
        for (widget, fill) in [
            (&mut widgets.inactive, SURFACE0),
            (&mut widgets.hovered, SURFACE1),
            (&mut widgets.active, SURFACE2),
            (&mut widgets.open, SURFACE1),
        ] {
            widget.bg_fill = fill;
            widget.weak_bg_fill = fill;
            widget.fg_stroke.color = TEXT;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The WCAG contrast between two opaque colours.
    fn contrast(a: Color32, b: Color32) -> f32 {
        let light = |colour: Color32| {
            let linear = |part: u8| {
                let part = f32::from(part) / 255.0;
                if part <= 0.040_45 {
                    part / 12.92
                } else {
                    ((part + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * linear(colour.r()) + 0.7152 * linear(colour.g()) + 0.0722 * linear(colour.b())
        };
        let (a, b) = (light(a), light(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn every_text_can_be_read_on_what_it_is_drawn_on() {
        for (text, under) in [
            (TEXT, SIDEBAR),
            (TEXT, CONTENT),
            (TEXT, FIELD),
            (TEXT, SELECTED),
            (TEXT, INCOMING),
            (TEXT, OUTGOING),
            (MUTED_TEXT, SIDEBAR),
            (MUTED_TEXT, SELECTED),
            (MUTED_TEXT, INCOMING),
            (MUTED_TEXT, OUTGOING),
            (ACCENT, CONTENT),
            (WARNING, CONTENT),
            (ON_ACCENT, ACCENT),
            (ON_ACCENT, GREEN),
            (ON_ACCENT, BLUE),
        ] {
            let ratio = contrast(text, under);
            assert!(ratio >= 4.5, "{text:?} on {under:?}: {ratio}");
        }
    }
}
