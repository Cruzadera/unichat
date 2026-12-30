//! Icons drawn with the painter, and the buttons that show only one.
//!
//! An icon is a few strokes on a 24 by 24 grid, `y` growing downwards. A new
//! one is another [`Icon`] constant here.

use std::f32::consts::PI;

use eframe::egui::{
    Color32, CornerRadius, Painter, Pos2, Rect, Response, Role, Sense, Shape, Stroke, StrokeKind,
    Ui, Vec2, vec2,
};

use crate::{composer, theme};

pub(crate) enum Part {
    Line(&'static [(f32, f32)]),
    Closed(&'static [(f32, f32)]),
    /// The centre and radius.
    Circle((f32, f32), f32),
    Dot((f32, f32)),
    /// The centre, radius, and start and sweep in degrees, clockwise.
    Arc((f32, f32), f32, f32, f32),
}

pub(crate) type Icon = &'static [Part];

pub(crate) const ATTACH: Icon = &[
    Part::Line(&[(21.0, 11.0), (12.0, 20.0)]),
    Part::Arc((8.5, 16.5), 4.95, 45.0, 180.0),
    Part::Line(&[(5.0, 13.0), (14.0, 4.0)]),
    Part::Arc((16.5, 6.5), 3.54, 225.0, 180.0),
    Part::Line(&[(19.0, 9.0), (10.0, 18.0)]),
    Part::Arc((8.5, 16.5), 2.12, 45.0, 180.0),
    Part::Line(&[(7.0, 15.0), (15.0, 7.0)]),
];

pub(crate) const EMOJI: Icon = &[
    Part::Circle((12.0, 12.0), 9.0),
    Part::Line(&[
        (8.0, 14.0),
        (9.5, 15.6),
        (12.0, 16.2),
        (14.5, 15.6),
        (16.0, 14.0),
    ]),
    Part::Dot((9.0, 9.0)),
    Part::Dot((15.0, 9.0)),
];

pub(crate) const SEND: Icon = &[Part::Closed(&[
    (4.0, 12.0),
    (20.0, 4.0),
    (14.0, 20.0),
    (11.0, 14.0),
])];

pub(crate) const FILE: Icon = &[
    Part::Closed(&[
        (6.0, 3.0),
        (14.0, 3.0),
        (19.0, 8.0),
        (19.0, 21.0),
        (6.0, 21.0),
    ]),
    Part::Line(&[(14.0, 3.0), (14.0, 8.0), (19.0, 8.0)]),
];

pub(crate) const DOWNLOAD: Icon = &[
    Part::Line(&[(12.0, 4.0), (12.0, 15.0)]),
    Part::Line(&[(7.0, 11.0), (12.0, 16.0), (17.0, 11.0)]),
    Part::Line(&[(5.0, 20.0), (19.0, 20.0)]),
];

pub(crate) const GEAR: Icon = &[
    Part::Circle((12.0, 12.0), 3.0),
    Part::Line(&[(12.0, 2.0), (12.0, 5.0)]),
    Part::Line(&[(12.0, 19.0), (12.0, 22.0)]),
    Part::Line(&[(2.0, 12.0), (5.0, 12.0)]),
    Part::Line(&[(19.0, 12.0), (22.0, 12.0)]),
    Part::Line(&[(4.9, 4.9), (7.0, 7.0)]),
    Part::Line(&[(17.0, 17.0), (19.1, 19.1)]),
    Part::Line(&[(19.1, 4.9), (17.0, 7.0)]),
    Part::Line(&[(7.0, 17.0), (4.9, 19.1)]),
];

pub(crate) const SEARCH: Icon = &[
    Part::Circle((11.0, 11.0), 7.0),
    Part::Line(&[(20.0, 20.0), (16.0, 16.0)]),
];

pub(crate) const CLOSE: Icon = &[
    Part::Line(&[(6.0, 6.0), (18.0, 18.0)]),
    Part::Line(&[(18.0, 6.0), (6.0, 18.0)]),
];

pub(crate) const PLUS: Icon = &[
    Part::Line(&[(12.0, 5.0), (12.0, 19.0)]),
    Part::Line(&[(5.0, 12.0), (19.0, 12.0)]),
];

pub(crate) const PENCIL: Icon = &[Part::Closed(&[
    (4.0, 20.0),
    (5.0, 16.0),
    (16.0, 5.0),
    (19.0, 8.0),
    (8.0, 19.0),
])];

pub(crate) const PIN: Icon = &[
    Part::Closed(&[
        (9.0, 3.0),
        (15.0, 3.0),
        (14.0, 9.0),
        (17.0, 13.0),
        (7.0, 13.0),
        (10.0, 9.0),
    ]),
    Part::Line(&[(12.0, 13.0), (12.0, 21.0)]),
];

/// A speaker crossed out.
pub(crate) const MUTE: Icon = &[
    Part::Closed(&[
        (11.0, 5.0),
        (6.0, 9.0),
        (3.0, 9.0),
        (3.0, 15.0),
        (6.0, 15.0),
        (11.0, 19.0),
    ]),
    Part::Line(&[(16.0, 9.0), (21.0, 15.0)]),
    Part::Line(&[(21.0, 9.0), (16.0, 15.0)]),
];

pub(crate) const PLUG: Icon = &[
    Part::Line(&[(9.0, 3.0), (9.0, 8.0)]),
    Part::Line(&[(15.0, 3.0), (15.0, 8.0)]),
    Part::Line(&[(7.0, 11.0), (7.0, 8.0), (17.0, 8.0), (17.0, 11.0)]),
    Part::Arc((12.0, 11.0), 5.0, 0.0, 180.0),
    Part::Line(&[(12.0, 16.0), (12.0, 21.0)]),
];

/// The side of the square an icon is drawn in inside a button.
const IN_BUTTON: f32 = 19.0;

/// Draws `icon` in the square at the middle of `area`.
pub(crate) fn paint(painter: &Painter, area: Rect, icon: Icon, color: Color32) {
    let side = area.width().min(area.height());
    let corner = area.center() - Vec2::splat(side / 2.0);
    let unit = side / 24.0;
    let at = |(x, y): (f32, f32)| corner + vec2(x, y) * unit;
    let width = (side / 11.0).max(1.3);
    let stroke = Stroke::new(width, color);
    let points = |points: &[(f32, f32)]| points.iter().map(|&p| at(p)).collect::<Vec<Pos2>>();
    for part in icon {
        match *part {
            Part::Line(line) => {
                painter.add(Shape::line(points(line), stroke));
            }
            Part::Closed(line) => {
                painter.add(Shape::closed_line(points(line), stroke));
            }
            Part::Circle(center, radius) => {
                painter.circle_stroke(at(center), radius * unit, stroke);
            }
            Part::Dot(center) => {
                painter.circle_filled(at(center), width * 0.75, color);
            }
            Part::Arc((x, y), radius, start, sweep) => {
                let arc = (0..=12).map(|step| {
                    let angle = (start + sweep * step as f32 / 12.0) * PI / 180.0;
                    at((x + radius * angle.cos(), y + radius * angle.sin()))
                });
                painter.add(Shape::line(arc.collect(), stroke));
            }
        }
    }
}

/// A square button of `side` points showing only `icon`; `name` is what screen
/// readers, and tests, know it by.
pub(crate) fn button(ui: &mut Ui, icon: Icon, name: &str, side: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(side), Sense::click());
    composer::name(ui, &response, Role::Button, name);
    if ui.is_rect_visible(rect) {
        let lit = response.hovered() || response.has_focus();
        let radius = CornerRadius::same(theme::CONTROL_RADIUS);
        if lit {
            ui.painter()
                .rect_filled(rect, radius, theme::CONTROL_HOVERED);
        }
        if response.has_focus() {
            let stroke = Stroke::new(1.5, theme::ACCENT);
            ui.painter()
                .rect_stroke(rect, radius, stroke, StrokeKind::Inside);
        }
        let color = if lit { theme::TEXT } else { theme::MUTED_TEXT };
        let area = Rect::from_center_size(rect.center(), Vec2::splat(IN_BUTTON));
        paint(ui.painter(), area, icon, color);
    }
    response.on_hover_text(name)
}

/// The round accent button for the one action that matters.
pub(crate) fn primary_button(ui: &mut Ui, icon: Icon, name: &str, side: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(side), Sense::click());
    composer::name(ui, &response, Role::Button, name);
    if ui.is_rect_visible(rect) {
        ui.painter()
            .circle_filled(rect.center(), side / 2.0, theme::ACCENT);
        if response.hovered() || response.has_focus() {
            let stroke = Stroke::new(2.0, theme::TEXT);
            ui.painter()
                .circle_stroke(rect.center(), side / 2.0 - 1.0, stroke);
        }
        // Set off a little to the left, where the arrow looks centred.
        let center = rect.center() - vec2(1.0, 0.0);
        let area = Rect::from_center_size(center, Vec2::splat(IN_BUTTON));
        paint(ui.painter(), area, icon, theme::ON_ACCENT);
    }
    response.on_hover_text(name)
}
