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

pub(crate) const PLAY: Icon = &[Part::Closed(&[(7.0, 4.0), (20.0, 12.0), (7.0, 20.0)])];

pub(crate) const FULL_SCREEN: Icon = &[
    Part::Line(&[(4.0, 9.0), (4.0, 4.0), (9.0, 4.0)]),
    Part::Line(&[(15.0, 4.0), (20.0, 4.0), (20.0, 9.0)]),
    Part::Line(&[(20.0, 15.0), (20.0, 20.0), (15.0, 20.0)]),
    Part::Line(&[(9.0, 20.0), (4.0, 20.0), (4.0, 15.0)]),
];

pub(crate) const LEAVE_FULL_SCREEN: Icon = &[
    Part::Line(&[(9.0, 4.0), (9.0, 9.0), (4.0, 9.0)]),
    Part::Line(&[(20.0, 9.0), (15.0, 9.0), (15.0, 4.0)]),
    Part::Line(&[(15.0, 20.0), (15.0, 15.0), (20.0, 15.0)]),
    Part::Line(&[(4.0, 15.0), (9.0, 15.0), (9.0, 20.0)]),
];

pub(crate) const PAUSE: Icon = &[
    Part::Line(&[(8.0, 5.0), (8.0, 19.0)]),
    Part::Line(&[(16.0, 5.0), (16.0, 19.0)]),
];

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

/// A wheel of eight teeth around its hub.
pub(crate) const GEAR: Icon = &[
    Part::Circle((12.0, 12.0), 3.2),
    Part::Closed(&[
        (19.1, 9.8),
        (22.0, 10.2),
        (22.0, 13.8),
        (19.1, 14.2),
        (18.5, 15.5),
        (20.4, 17.9),
        (17.9, 20.4),
        (15.5, 18.5),
        (14.2, 19.1),
        (13.8, 22.0),
        (10.2, 22.0),
        (9.8, 19.1),
        (8.5, 18.5),
        (6.1, 20.4),
        (3.6, 17.9),
        (5.5, 15.5),
        (4.9, 14.2),
        (2.0, 13.8),
        (2.0, 10.2),
        (4.9, 9.8),
        (5.5, 8.5),
        (3.6, 6.1),
        (6.1, 3.6),
        (8.5, 5.5),
        (9.8, 4.9),
        (10.2, 2.0),
        (13.8, 2.0),
        (14.2, 4.9),
        (15.5, 5.5),
        (17.9, 3.6),
        (20.4, 6.1),
        (18.5, 8.5),
    ]),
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

pub(crate) const BACK: Icon = &[Part::Line(&[(15.0, 5.0), (8.0, 12.0), (15.0, 19.0)])];

pub(crate) const CHECK: Icon = &[Part::Line(&[(5.0, 12.0), (10.0, 17.0), (19.0, 7.0)])];

/// A speech bubble.
pub(crate) const CHAT: Icon = &[Part::Closed(&[
    (4.0, 5.0),
    (20.0, 5.0),
    (20.0, 16.0),
    (9.0, 16.0),
    (4.0, 20.0),
])];

pub(crate) const ALERT: Icon = &[
    Part::Circle((12.0, 12.0), 9.0),
    Part::Line(&[(12.0, 8.0), (12.0, 13.0)]),
    Part::Dot((12.0, 16.0)),
];

/// One sheet over another.
pub(crate) const COPY: Icon = &[
    Part::Closed(&[(9.0, 9.0), (20.0, 9.0), (20.0, 20.0), (9.0, 20.0)]),
    Part::Line(&[(5.0, 15.0), (5.0, 4.0), (15.0, 4.0)]),
];

pub(crate) const EYE: Icon = &[
    Part::Closed(&[
        (2.0, 12.0),
        (5.0, 8.0),
        (8.5, 5.8),
        (12.0, 5.0),
        (15.5, 5.8),
        (19.0, 8.0),
        (22.0, 12.0),
        (19.0, 16.0),
        (15.5, 18.2),
        (12.0, 19.0),
        (8.5, 18.2),
        (5.0, 16.0),
    ]),
    Part::Circle((12.0, 12.0), 3.0),
];

/// An eye crossed out.
pub(crate) const EYE_OFF: Icon = &[
    Part::Closed(&[
        (2.0, 12.0),
        (5.0, 8.0),
        (8.5, 5.8),
        (12.0, 5.0),
        (15.5, 5.8),
        (19.0, 8.0),
        (22.0, 12.0),
        (19.0, 16.0),
        (15.5, 18.2),
        (12.0, 19.0),
        (8.5, 18.2),
        (5.0, 16.0),
    ]),
    Part::Line(&[(4.0, 4.0), (20.0, 20.0)]),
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
    let colors = theme::colors(ui.visuals());
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(side), Sense::click());
    composer::name(ui, &response, Role::Button, name);
    if ui.is_rect_visible(rect) {
        let lit = response.hovered() || response.has_focus();
        let radius = CornerRadius::same(theme::CONTROL_RADIUS);
        if lit {
            ui.painter()
                .rect_filled(rect, radius, colors.control_hovered);
        }
        if response.has_focus() {
            let stroke = Stroke::new(1.5, colors.accent);
            ui.painter()
                .rect_stroke(rect, radius, stroke, StrokeKind::Inside);
        }
        let color = if lit { colors.text } else { colors.muted_text };
        let area = Rect::from_center_size(rect.center(), Vec2::splat(IN_BUTTON));
        paint(ui.painter(), area, icon, color);
    }
    response.on_hover_text(name)
}

/// The round accent button for the one action that matters.
pub(crate) fn primary_button(ui: &mut Ui, icon: Icon, name: &str, side: f32) -> Response {
    let colors = theme::colors(ui.visuals());
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(side), Sense::click());
    composer::name(ui, &response, Role::Button, name);
    if ui.is_rect_visible(rect) {
        ui.painter()
            .circle_filled(rect.center(), side / 2.0, colors.accent);
        if response.hovered() || response.has_focus() {
            let stroke = Stroke::new(2.0, colors.text);
            ui.painter()
                .circle_stroke(rect.center(), side / 2.0 - 1.0, stroke);
        }
        // Set off a little to the left, where the arrow looks centred.
        let center = rect.center() - vec2(1.0, 0.0);
        let area = Rect::from_center_size(center, Vec2::splat(IN_BUTTON));
        paint(ui.painter(), area, icon, colors.on_accent);
    }
    response.on_hover_text(name)
}
