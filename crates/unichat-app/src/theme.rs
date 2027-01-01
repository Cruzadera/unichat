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
const RED: Color32 = rgb(0xf38ba8);
const GREEN: Color32 = rgb(0xa6e3a1);
const BLUE: Color32 = rgb(0x89b4fa);
const MAUVE: Color32 = rgb(0xcba6f7);
const PINK: Color32 = rgb(0xf5c2e7);
const TEAL: Color32 = rgb(0x94e2d5);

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
/// The pin of a shared location.
pub(crate) const MAP_PIN: Color32 = RED;
/// Text on the accent.
pub(crate) const ON_ACCENT: Color32 = CRUST;
pub(crate) const INCOMING: Color32 = SURFACE0;
/// The accent, faint over the content.
pub(crate) const OUTGOING: Color32 = rgb(0x45_4142);
pub(crate) const AVATAR: Color32 = SURFACE1;
/// Between a header and what is under it.
pub(crate) const LINE: Color32 = SURFACE0;
/// Behind a quote: apart from the bubble it is in.
pub(crate) const QUOTE_INCOMING: Color32 = BASE;
pub(crate) const QUOTE_OUTGOING: Color32 = SURFACE0;
/// Behind a drawn button under the pointer.
pub(crate) const CONTROL_HOVERED: Color32 = SURFACE1;
/// Behind the date between the messages of two days.
pub(crate) const PILL: Color32 = SURFACE0;
/// Around a chip that is not chosen.
pub(crate) const OUTLINE: Color32 = SURFACE1;
/// Behind the chosen chip: the accent, faint.
pub(crate) const CHIP_SELECTED: Color32 = OUTGOING;
/// Around the keys of a shortcut, and a button of a card under the pointer.
pub(crate) const KEY_EDGE: Color32 = SURFACE2;
/// Behind a command to copy.
pub(crate) const CODE_BOX: Color32 = CRUST;

pub(crate) const BUBBLE_RADIUS: u8 = 14;
/// Cards inside a bubble.
pub(crate) const CARD_RADIUS: u8 = 10;
pub(crate) const QUOTE_RADIUS: u8 = 6;
/// Drawn buttons.
pub(crate) const CONTROL_RADIUS: u8 = 10;
pub(crate) const PILL_RADIUS: u8 = 10;
/// The bar messages are written in.
pub(crate) const BAR_RADIUS: u8 = 24;
/// The rows of the conversation list.
pub(crate) const ROW_RADIUS: u8 = 12;
pub(crate) const CHIP_RADIUS: u8 = 14;
pub(crate) const SEARCH_RADIUS: u8 = 18;
/// The cards of Settings.
pub(crate) const GROUP_RADIUS: u8 = 12;
/// The buttons and lists inside a card or a dialog.
pub(crate) const BUTTON_RADIUS: u8 = 8;
/// Dialogs and the login card.
pub(crate) const DIALOG_RADIUS: u8 = 16;

/// What the names of the people in a conversation are told apart by.
const SENDERS: [Color32; 6] = [MAUVE, GREEN, BLUE, PINK, PEACH, TEAL];

/// The colour of a person's name, the same one every time.
pub(crate) fn sender(name: &str) -> Color32 {
    // FNV-1a: the standard library's hash may change between releases.
    let hash = name.bytes().fold(0x811c_9dc5_u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    });
    SENDERS[hash as usize % SENDERS.len()]
}

/// The icon of a network, in its brand's colours: a name and a PNG. `None`
/// when unknown. Where they come from is in `docs/license-decision.md`.
pub(crate) fn network_icon(network: Network) -> Option<(&'static str, &'static [u8])> {
    match network {
        Network::WhatsApp => Some((
            "whatsapp icon",
            include_bytes!("../../../assets/networks/whatsapp.png"),
        )),
        Network::Telegram => Some((
            "telegram icon",
            include_bytes!("../../../assets/networks/telegram.png"),
        )),
        Network::Unknown => None,
    }
}

pub(crate) fn regular(size: f32) -> FontId {
    Weight::Regular.font_id(size)
}

pub(crate) fn medium(size: f32) -> FontId {
    Weight::Medium.font_id(size)
}

pub(crate) fn bold(size: f32) -> FontId {
    Weight::Bold.font_id(size)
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
        // Names, in a bubble and in the quote of either kind of bubble.
        let names = SENDERS.iter().flat_map(|&name| {
            [INCOMING, QUOTE_INCOMING, QUOTE_OUTGOING].map(|under| (name, under))
        });
        let pairs = [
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
            (ACCENT, FIELD),
            (ACCENT, INCOMING),
            (ACCENT, OUTGOING),
            (WARNING, CONTENT),
            (ON_ACCENT, ACCENT),
            (ON_ACCENT, WARNING),
            (ACCENT, SIDEBAR),
            (ACCENT, QUOTE_OUTGOING),
            (ACCENT, QUOTE_INCOMING),
            (WARNING, SIDEBAR),
            (MUTED_TEXT, CONTENT),
            (MUTED_TEXT, FIELD),
            (MUTED_TEXT, PILL),
            (MUTED_TEXT, QUOTE_INCOMING),
            (MUTED_TEXT, QUOTE_OUTGOING),
            (TEXT, CONTROL_HOVERED),
            (TEXT, HOVERED),
            (MUTED_TEXT, HOVERED),
            (ACCENT, HOVERED),
            (ACCENT, CHIP_SELECTED),
            (WARNING, CONTROL_HOVERED),
            (TEXT, CODE_BOX),
        ];
        for (text, under) in pairs.into_iter().chain(names) {
            let ratio = contrast(text, under);
            assert!(ratio >= 4.5, "{text:?} on {under:?}: {ratio}");
        }
    }
}
