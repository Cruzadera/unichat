//! A shared location as a bubble shows it: its map, a pin and what is known of
//! the place.

use std::sync::Arc;

use eframe::egui::{
    Color32, CornerRadius, CursorIcon, Galley, OpenUrl, Pos2, Rect, Response, Role, Sense, Shape,
    Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2,
    text::{LayoutJob, TextWrapping},
    vec2,
};
use unichat_core::{Location, Message, Position};

use crate::{
    images::{Images, Picture},
    theme,
};

const MAP_HEIGHT: f32 = 130.0;
const INSET: f32 = 9.0;

pub(crate) struct LocationCard<'a> {
    location: &'a Location,
    width: f32,
    title: Arc<Galley>,
    subtitle: Option<Arc<Galley>>,
    /// What screen readers are told it is.
    name: String,
}

impl<'a> LocationCard<'a> {
    pub(crate) fn new(ui: &Ui, location: &'a Location, width: f32) -> Self {
        let colors = theme::colors(ui.visuals());
        let title = match location.name.as_str() {
            "" if location.live => "Live location",
            "" => "Location",
            name => name,
        };
        let note = match location.position {
            None => "Position not available",
            Some(_) if location.live => "Last position received",
            Some(_) => "",
        };
        let address = location.address.as_str();
        let below: Vec<&str> = [address, note]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect();
        let line = |text: &str, font, color| {
            let mut job = LayoutJob::simple_singleline(text.replace('\n', " "), font, color);
            job.wrap = TextWrapping::truncate_at_width((width - 2.0 * INSET).max(0.0));
            ui.painter().layout_job(job)
        };
        let mut name = [title, address, &note.to_lowercase()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(", ");
        if location.position.is_some() {
            name = format!("Open location in map: {name}");
        }
        Self {
            location,
            width,
            title: line(title, theme::semibold(14.0), colors.text),
            subtitle: (!below.is_empty())
                .then(|| line(&below.join(" · "), theme::regular(12.0), colors.muted_text)),
            name,
        }
    }

    pub(crate) fn size(&self) -> Vec2 {
        let subtitle = self.subtitle.as_ref().map_or(0.0, |line| line.size().y);
        let text = self.title.size().y + subtitle + INSET;
        vec2(self.width, MAP_HEIGHT + text)
    }

    /// A click opens the place in a map.
    pub(crate) fn sense(&self, ui: &Ui, message: &Message, area: Rect) -> Response {
        let id = ui.scope_id().with(("location", message.id.as_str()));
        let mut response = ui.interact(area, id, Sense::click());
        let position = self.location.position;
        if let Some(position) = position {
            response = response.on_hover_cursor(CursorIcon::PointingHand);
            if response.clicked() {
                ui.ctx().open_url(OpenUrl::new_tab(map_url(position)));
            }
        }
        let role = match position {
            Some(_) => Role::Button,
            None => Role::Label,
        };
        response.widget_info(|| WidgetInfo::labeled(role, true, &self.name));
        response
    }

    pub(crate) fn paint(
        self,
        ui: &Ui,
        message: &Message,
        area: Rect,
        images: &mut Images,
        response: &Response,
    ) {
        let colors = theme::colors(ui.visuals());
        if !ui.is_rect_visible(area) {
            return;
        }
        let painter = ui.painter().with_clip_rect(area.intersect(ui.clip_rect()));
        let radius = CornerRadius::same(theme::CARD_RADIUS);
        painter.rect_filled(area, radius, colors.content);
        let map = Rect::from_min_size(area.min, vec2(area.width(), MAP_HEIGHT));
        let mut drawn = false;
        if let Some(preview) = &self.location.preview {
            images.belongs(preview, message);
            if let Picture::Ready(texture) = images.see(preview) {
                // Fills the map's room, cutting what does not fit.
                let size = texture.resolution_vec2();
                let scale = (map.width() / size.x).max(map.height() / size.y);
                let seen = map.size() / scale / size;
                let uv = Rect::from_center_size(pos2(0.5, 0.5), seen);
                painter.image(texture.id(), map, uv, Color32::WHITE);
                drawn = true;
            }
        }
        if !drawn {
            paint_streets(ui, map);
        }
        paint_pin(&painter, map.center());
        let mut at = pos2(area.left() + INSET, map.bottom() + INSET / 2.0);
        for line in [Some(self.title), self.subtitle].into_iter().flatten() {
            let height = line.size().y;
            painter.galley(at, line, colors.text);
            at.y += height;
        }
        if response.has_focus() {
            let stroke = Stroke::new(2.0, colors.accent);
            ui.painter()
                .rect_stroke(area, radius, stroke, StrokeKind::Inside);
        }
    }
}

/// Stands for a map that did not come with the message. It is no real place.
fn paint_streets(ui: &Ui, map: Rect) {
    let colors = theme::colors(ui.visuals());
    let painter = ui.painter().with_clip_rect(map.intersect(ui.clip_rect()));
    painter.rect_filled(map, CornerRadius::ZERO, colors.field);
    let street = Stroke::new(5.0, colors.muted_text.gamma_multiply(0.18));
    let point = |x: f32, y: f32| map.min + map.size() * vec2(x, y);
    for [from, to] in [
        [point(0.0, 0.3), point(1.0, 0.18)],
        [point(0.0, 0.78), point(1.0, 0.68)],
        [point(0.22, 0.0), point(0.34, 1.0)],
        [point(0.7, 0.0), point(0.62, 1.0)],
    ] {
        painter.line_segment([from, to], street);
    }
}

/// A map pin whose tip is at `tip`.
fn paint_pin(painter: &eframe::egui::Painter, tip: Pos2) {
    let colors = theme::colors(&painter.ctx().global_style().visuals);
    let head = tip - vec2(0.0, 19.0);
    // Edged, to stand out on a light map as on a dark one.
    let edge = Stroke::new(1.5, colors.on_accent);
    let point = [head + vec2(-9.5, 5.5), head + vec2(9.5, 5.5), tip];
    painter.add(Shape::convex_polygon(point.to_vec(), colors.map_pin, edge));
    painter.circle(head, 11.0, colors.map_pin, edge);
    // Covers the edge where the head meets the point.
    let joint = [
        head + vec2(-7.5, 6.0),
        head + vec2(7.5, 6.0),
        tip - vec2(0.0, 3.0),
    ];
    painter.add(Shape::convex_polygon(
        joint.to_vec(),
        colors.map_pin,
        Stroke::NONE,
    ));
    painter.circle_filled(head, 4.0, colors.on_accent);
}

/// Where the place is shown on the web, once the owner asks for it.
fn map_url(position: Position) -> String {
    let (latitude, longitude) = (position.latitude(), position.longitude());
    format!(
        "https://www.openstreetmap.org/?mlat={latitude:.6}&mlon={longitude:.6}\
         #map=16/{latitude:.6}/{longitude:.6}"
    )
}
