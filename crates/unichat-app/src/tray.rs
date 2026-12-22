//! The tray item: the icon, with the number of unread conversations on it, and
//! the way back to the window.

use std::{
    sync::mpsc::{Receiver, channel},
    thread,
};

use eframe::egui::Context;
use fastframe_tray::{Config, DrawIcon, Event, MenuItem};
use image::{Rgba, RgbaImage, imageops};

/// What the owner asked for at the tray.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Asked {
    Show,
    Quit,
}

pub(crate) trait Tray {
    /// Puts `unread` conversations on the icon.
    fn show_unread(&mut self, unread: usize);
    fn asked(&mut self) -> Vec<Asked>;
}

/// The desktop's StatusNotifierItem.
pub(crate) struct Desktop {
    /// The tray, once the desktop has answered.
    coming: Receiver<Option<fastframe_tray::Tray>>,
    tray: Option<fastframe_tray::Tray>,
    unread: usize,
}

impl Desktop {
    /// Asks for the tray away from the interface: a panel that does not answer
    /// must not keep the window from opening.
    pub(crate) fn spawn(ctx: &Context) -> Self {
        let (made, coming) = channel();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let waker = ctx.clone();
            let config = Config {
                id: crate::instance::APP_ID,
                title: "UniChat".into(),
                icon: |size| drawn(size, 0),
                template_icon: None,
                // The panel would draw the installed icon instead of the count.
                themed_icon: false,
                menu: vec![
                    MenuItem::action("show", "Show UniChat"),
                    MenuItem::Separator,
                    MenuItem::action("quit", "Quit"),
                ],
            };
            let tray = fastframe_tray::Tray::spawn(config, move || waker.request_repaint());
            // Fails only once the window is gone.
            if made.send(tray).is_ok() {
                ctx.request_repaint();
            }
        });
        Self {
            coming,
            tray: None,
            unread: 0,
        }
    }

    fn put_count(&mut self) {
        if let Some(tray) = &mut self.tray {
            tray.set_icon(icon(self.unread), None);
            tray.set_tooltip(tooltip(self.unread));
        }
    }
}

impl Tray for Desktop {
    fn show_unread(&mut self, unread: usize) {
        self.unread = unread;
        self.put_count();
    }

    fn asked(&mut self) -> Vec<Asked> {
        if let Ok(tray) = self.coming.try_recv() {
            self.tray = tray;
            // It may have changed while the desktop was answering.
            self.put_count();
        }
        let Some(tray) = &self.tray else {
            return Vec::new();
        };
        tray.events()
            .into_iter()
            .filter_map(|event| match event {
                Event::Toggle | Event::Show | Event::Menu("show") => Some(Asked::Show),
                Event::Menu("quit") => Some(Asked::Quit),
                _ => None,
            })
            .collect()
    }
}

fn tooltip(unread: usize) -> String {
    match unread {
        0 => "UniChat".into(),
        1 => "UniChat\n1 unread chat".into(),
        n => format!("UniChat\n{n} unread chats"),
    }
}

/// The tray takes plain functions, so each badge is one of its own.
fn icon(unread: usize) -> DrawIcon {
    fn with<const N: usize>() -> DrawIcon {
        |size| drawn(size, N)
    }
    [
        with::<0>(),
        with::<1>(),
        with::<2>(),
        with::<3>(),
        with::<4>(),
        with::<5>(),
        with::<6>(),
        with::<7>(),
        with::<8>(),
        with::<9>(),
        with::<10>(),
    ][unread.min(10)]
}

/// The digits and the plus sign, three dots wide and five high, one row after
/// another from the top bit.
const GLYPHS: [u16; 11] = [
    0b111_101_101_101_111,
    0b010_110_010_010_111,
    0b111_001_111_100_111,
    0b111_001_111_001_111,
    0b101_101_111_001_001,
    0b111_100_111_001_111,
    0b111_100_111_101_111,
    0b111_001_010_010_010,
    0b111_101_111_101_111,
    0b111_101_111_001_111,
    0b000_010_111_010_000,
];

/// The icon at `size`, as RGBA bytes, with `unread` in a red corner disc; ten
/// or more shows as `+`.
fn drawn(size: usize, unread: usize) -> Vec<u8> {
    let side = size as u32;
    // Part of the program: it decodes, or the tests say otherwise.
    let base = image::load_from_memory(include_bytes!("../../../assets/unichat.png"))
        .map_or_else(|_| RgbaImage::new(side, side), |icon| icon.to_rgba8());
    let mut icon = imageops::resize(&base, side, side, imageops::FilterType::Lanczos3);
    if unread == 0 {
        return icon.into_raw();
    }
    // The disc covers the lower right: large enough to read at 22 pixels.
    let radius = side as f32 * 0.32;
    let centre = side as f32 - radius;
    for (x, y, pixel) in icon.enumerate_pixels_mut() {
        let (dx, dy) = (x as f32 + 0.5 - centre, y as f32 + 0.5 - centre);
        if dx * dx + dy * dy <= radius * radius {
            *pixel = Rgba([0xd2, 0x0f, 0x39, 0xff]);
        }
    }
    let dot = (radius * 2.0 * 0.7 / 5.0).floor().max(1.0) as u32;
    let left = (centre - 1.5 * dot as f32).round() as u32;
    let top = (centre - 2.5 * dot as f32).round() as u32;
    let glyph = GLYPHS[unread.min(10)];
    for cell in 0..15 {
        if glyph >> (14 - cell) & 1 == 0 {
            continue;
        }
        let (column, row) = (cell % 3, cell / 3);
        for x in 0..dot {
            for y in 0..dot {
                let at = (left + column * dot + x, top + row * dot + y);
                if at.0 < side && at.1 < side {
                    icon.put_pixel(at.0, at.1, Rgba([0xff; 4]));
                }
            }
        }
    }
    icon.into_raw()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_count_draws_its_own_icon_at_panel_sizes() {
        for size in [16, 22, 32, 64] {
            let icons: Vec<_> = (0..=10).map(|unread| icon(unread)(size)).collect();
            for (unread, drawn) in icons.iter().enumerate() {
                assert_eq!(drawn.len(), size * size * 4);
                assert!(drawn.chunks(4).any(|pixel| pixel[3] > 0));
                assert!(
                    !icons[unread + 1..].contains(drawn),
                    "{unread} at {size} looks like another"
                );
            }
            assert_eq!(icon(250)(size), icons[10]);
        }
        assert_eq!(tooltip(1), "UniChat\n1 unread chat");
    }
}
