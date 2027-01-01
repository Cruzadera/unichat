//! Colours and fonts. The colours are named for what they are for and taken
//! from the Catppuccin palette (MIT, https://catppuccin.com), with yellow as
//! the accent: Mocha in the dark theme, Latte in the light one, where the
//! accents are darkened until text in them can be read.

use eframe::egui::{Color32, Context, FontId, Stroke, Theme, Visuals};
use fastframe_fonts::{FontSetup, Weight};
use unichat_core::Network;

const fn rgb(hex: u32) -> Color32 {
    let [_, r, g, b] = hex.to_be_bytes();
    Color32::from_rgb(r, g, b)
}

/// The colours of one theme.
pub(crate) struct Palette {
    pub(crate) sidebar: Color32,
    pub(crate) content: Color32,
    pub(crate) field: Color32,
    /// Between the sidebar and a field, to tell hovering from choosing.
    pub(crate) hovered: Color32,
    pub(crate) selected: Color32,
    pub(crate) text: Color32,
    pub(crate) muted_text: Color32,
    pub(crate) accent: Color32,
    pub(crate) warning: Color32,
    /// The pin of a shared location.
    pub(crate) map_pin: Color32,
    /// Text on the accent.
    pub(crate) on_accent: Color32,
    pub(crate) incoming: Color32,
    /// The accent, faint over the content.
    pub(crate) outgoing: Color32,
    pub(crate) avatar: Color32,
    /// Between a header and what is under it.
    pub(crate) line: Color32,
    /// Behind a quote: apart from the bubble it is in.
    pub(crate) quote_incoming: Color32,
    pub(crate) quote_outgoing: Color32,
    /// Behind a drawn button under the pointer.
    pub(crate) control_hovered: Color32,
    /// Behind the date between the messages of two days.
    pub(crate) pill: Color32,
    /// Around a chip that is not chosen.
    pub(crate) outline: Color32,
    /// Behind the chosen chip: the accent, faint.
    pub(crate) chip_selected: Color32,
    /// Around the keys of a shortcut, and a button of a card under the pointer.
    pub(crate) key_edge: Color32,
    /// Behind a command to copy.
    pub(crate) code_box: Color32,
    /// The buttons egui draws by itself: at rest, under the pointer, pressed.
    button: [Color32; 3],
    /// How strongly the accent marks selected text.
    selection: f32,
    /// What the names of the people in a conversation are told apart by.
    senders: [Color32; 6],
}

impl Palette {
    /// The colour of a person's name, the same one every time.
    pub(crate) fn sender(&self, name: &str) -> Color32 {
        // FNV-1a: the standard library's hash may change between releases.
        let hash = name.bytes().fold(0x811c_9dc5_u32, |hash, byte| {
            (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
        });
        self.senders[hash as usize % self.senders.len()]
    }
}

/// Catppuccin Mocha.
pub(crate) static DARK: Palette = Palette {
    sidebar: rgb(0x18_1825),
    content: rgb(0x1e_1e2e),
    field: rgb(0x31_3244),
    hovered: rgb(0x25_2536),
    selected: rgb(0x31_3244),
    text: rgb(0xcd_d6f4),
    muted_text: rgb(0xa6_adc8),
    accent: rgb(0xf9_e2af),
    warning: rgb(0xfa_b387),
    map_pin: rgb(0xf3_8ba8),
    on_accent: rgb(0x11_111b),
    incoming: rgb(0x31_3244),
    outgoing: rgb(0x45_4142),
    avatar: rgb(0x45_475a),
    line: rgb(0x31_3244),
    quote_incoming: rgb(0x1e_1e2e),
    quote_outgoing: rgb(0x31_3244),
    control_hovered: rgb(0x45_475a),
    pill: rgb(0x31_3244),
    outline: rgb(0x45_475a),
    chip_selected: rgb(0x45_4142),
    key_edge: rgb(0x58_5b70),
    code_box: rgb(0x11_111b),
    button: [rgb(0x31_3244), rgb(0x45_475a), rgb(0x58_5b70)],
    selection: 0.35,
    // Mauve, green, blue, pink, peach and teal.
    senders: [
        rgb(0xcb_a6f7),
        rgb(0xa6_e3a1),
        rgb(0x89_b4fa),
        rgb(0xf5_c2e7),
        rgb(0xfa_b387),
        rgb(0x94_e2d5),
    ],
};

/// Catppuccin Latte, with white for what stands on the content.
pub(crate) static LIGHT: Palette = Palette {
    sidebar: rgb(0xe6_e9ef),
    content: rgb(0xef_f1f5),
    field: rgb(0xff_ffff),
    hovered: rgb(0xdf_e2ea),
    selected: rgb(0xd8_dce6),
    text: rgb(0x4c_4f69),
    muted_text: rgb(0x5a_5d75),
    // Latte's yellow, darkened: as it is, it cannot be read on a light theme.
    accent: rgb(0x7f_4b00),
    warning: rgb(0xab_2f0a),
    map_pin: rgb(0xd2_0f39),
    on_accent: rgb(0xff_ffff),
    incoming: rgb(0xff_ffff),
    outgoing: rgb(0xfb_edcf),
    avatar: rgb(0xcc_d0da),
    line: rgb(0xcc_d0da),
    quote_incoming: rgb(0xef_f1f5),
    quote_outgoing: rgb(0xff_ffff),
    control_hovered: rgb(0xd5_d9e3),
    pill: rgb(0xdc_e0e8),
    outline: rgb(0xbc_c0cc),
    chip_selected: rgb(0xfb_edcf),
    key_edge: rgb(0x9c_a0b0),
    code_box: rgb(0xdc_e0e8),
    button: [rgb(0xdc_e0e8), rgb(0xd5_d9e3), rgb(0xcc_d0da)],
    selection: 0.15,
    senders: [
        rgb(0x7b_2fd6),
        rgb(0x29_6719),
        rgb(0x1a_55c9),
        rgb(0xa6_2d7c),
        rgb(0x9e_3f00),
        rgb(0x0c_656b),
    ],
};

/// The colours of the theme something is drawn in.
pub(crate) fn colors(visuals: &Visuals) -> &'static Palette {
    if visuals.dark_mode { &DARK } else { &LIGHT }
}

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
    // Until the choice in Settings is applied.
    ctx.set_theme(Theme::Dark);
    for (theme, colors) in [(Theme::Dark, &DARK), (Theme::Light, &LIGHT)] {
        ctx.style_mut_of(theme, |style| {
            rendering.apply_to_visuals(&mut style.visuals);
            style_visuals(&mut style.visuals, colors);
        });
    }
}

fn style_visuals(visuals: &mut Visuals, colors: &Palette) {
    visuals.panel_fill = colors.content;
    visuals.text_edit_bg_color = Some(colors.field);
    visuals.selection.bg_fill = colors.accent.gamma_multiply(colors.selection);
    visuals.selection.stroke.color = colors.accent;
    // What egui draws by itself: menus, windows and buttons.
    visuals.window_fill = colors.sidebar;
    visuals.extreme_bg_color = colors.code_box;
    visuals.faint_bg_color = colors.hovered;
    visuals.window_stroke = Stroke::new(1.0, colors.outline);
    visuals.hyperlink_color = colors.accent;
    visuals.warn_fg_color = colors.warning;
    visuals.override_text_color = None;
    let widgets = &mut visuals.widgets;
    widgets.noninteractive.fg_stroke.color = colors.text;
    widgets.noninteractive.bg_stroke.color = colors.outline;
    let [resting, hovered, pressed] = colors.button;
    for (widget, fill) in [
        (&mut widgets.inactive, resting),
        (&mut widgets.hovered, hovered),
        (&mut widgets.active, pressed),
        (&mut widgets.open, hovered),
    ] {
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.fg_stroke.color = colors.text;
    }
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
        for (theme, colors) in [("dark", &DARK), ("light", &LIGHT)] {
            // Names, in a bubble and in the quote of either kind of bubble.
            let names = colors.senders.iter().flat_map(|&name| {
                [
                    colors.incoming,
                    colors.quote_incoming,
                    colors.quote_outgoing,
                ]
                .map(|under| (name, under))
            });
            // A mention is marked with the accent, faint over its bubble.
            let mentions = [colors.incoming, colors.outgoing].map(|under| {
                let mark = colors.accent.gamma_multiply(0.18);
                (colors.accent, under.blend(mark))
            });
            let pairs = [
                (colors.text, colors.sidebar),
                (colors.text, colors.content),
                (colors.text, colors.field),
                (colors.text, colors.selected),
                (colors.text, colors.incoming),
                (colors.text, colors.outgoing),
                (colors.text, colors.avatar),
                (colors.text, colors.pill),
                (colors.muted_text, colors.sidebar),
                (colors.muted_text, colors.selected),
                (colors.muted_text, colors.incoming),
                (colors.muted_text, colors.outgoing),
                (colors.accent, colors.content),
                (colors.accent, colors.field),
                (colors.accent, colors.incoming),
                (colors.accent, colors.outgoing),
                (colors.warning, colors.content),
                (colors.warning, colors.field),
                (colors.warning, colors.incoming),
                (colors.warning, colors.outgoing),
                (colors.on_accent, colors.accent),
                (colors.on_accent, colors.warning),
                (colors.accent, colors.sidebar),
                (colors.accent, colors.quote_outgoing),
                (colors.accent, colors.quote_incoming),
                (colors.warning, colors.sidebar),
                (colors.muted_text, colors.content),
                (colors.muted_text, colors.field),
                (colors.muted_text, colors.pill),
                (colors.muted_text, colors.quote_incoming),
                (colors.muted_text, colors.quote_outgoing),
                (colors.text, colors.control_hovered),
                (colors.text, colors.hovered),
                (colors.muted_text, colors.hovered),
                (colors.accent, colors.hovered),
                (colors.accent, colors.chip_selected),
                (colors.warning, colors.control_hovered),
                (colors.text, colors.code_box),
                (colors.text, colors.button[0]),
                (colors.text, colors.button[1]),
            ];
            // The option chosen in a menu, a list or the mention list.
            let chosen = [colors.sidebar, colors.content].map(|under| {
                let mark = colors.accent.gamma_multiply(colors.selection);
                (colors.accent, under.blend(mark))
            });
            let marked = mentions.into_iter().chain(chosen);
            for (text, under) in pairs.into_iter().chain(names).chain(marked) {
                let ratio = contrast(text, under);
                assert!(ratio >= 4.5, "{theme}: {text:?} on {under:?}: {ratio}");
            }
        }
    }

    #[test]
    fn egui_draws_by_itself_in_the_colours_of_each_theme() {
        let ctx = Context::default();
        install(&ctx);
        for (theme, palette) in [(Theme::Dark, &DARK), (Theme::Light, &LIGHT)] {
            let visuals = &ctx.style_of(theme).visuals;
            assert!(std::ptr::eq(colors(visuals), palette));
            assert_eq!(visuals.panel_fill, palette.content);
            assert_eq!(visuals.window_fill, palette.sidebar);
            assert_eq!(visuals.widgets.noninteractive.fg_stroke.color, palette.text);
        }
    }
}
