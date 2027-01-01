//! The card under a message about the page its link leads to, made only of
//! what the network attached to it.

use std::sync::Arc;

use eframe::egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontId, Galley, OpenUrl, Pos2, Rect, Response, Role,
    Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2,
    text::{LayoutJob, TextWrapping},
    vec2,
};
use unichat_core::{LinkPreview, Message};
use url::Url;

use crate::{
    images::{Images, Picture},
    theme,
};

const INSET: f32 = 8.0;
const LINE_GAP: f32 = 2.0;
/// The room the picture of the page takes.
const PICTURE_HEIGHT: f32 = 135.0;
const TITLE_SIZE: f32 = 13.0;
const DESCRIPTION_SIZE: f32 = 12.5;
const HOST_SIZE: f32 = 11.5;
/// No real host name is longer.
const LONGEST_HOST: usize = 253;

pub(crate) struct LinkCard<'a> {
    preview: &'a LinkPreview,
    /// What a click opens.
    address: String,
    /// Where that is, as a browser reads it.
    host: String,
    /// The title, the description and the host, those there are.
    lines: Vec<Arc<Galley>>,
    width: f32,
}

impl<'a> LinkCard<'a> {
    /// `None` when the preview leads nowhere the card may open. `links` are
    /// those of the text `body`.
    pub(crate) fn new(
        ui: &Ui,
        preview: &'a LinkPreview,
        links: &[Arc<str>],
        body: &str,
        widest: f32,
    ) -> Option<Self> {
        let colors = theme::colors(ui.visuals());
        let address = target(&preview.address, links, body)?;
        // A card says where it leads, or there is none.
        let host = host(&address)?;
        let width = widest.max(0.0);
        let line = |text: &str, font: FontId, color: Color32, max_rows: usize| {
            (!text.is_empty()).then(|| {
                let mut job = LayoutJob::simple_singleline(text.into(), font, color);
                job.wrap = TextWrapping {
                    max_width: (width - 2.0 * INSET).max(0.0),
                    max_rows,
                    break_anywhere: max_rows > 2,
                    ..TextWrapping::default()
                };
                ui.painter().layout_job(job)
            })
        };
        let lines = [
            line(&preview.title, theme::semibold(TITLE_SIZE), colors.text, 2),
            line(
                &preview.description,
                theme::regular(DESCRIPTION_SIZE),
                colors.muted_text,
                2,
            ),
            // Never cut short: its end says whose it is.
            line(
                &host,
                theme::regular(HOST_SIZE),
                colors.muted_text,
                usize::MAX,
            ),
        ]
        .into_iter()
        .flatten()
        .collect();
        Some(Self {
            preview,
            address,
            host,
            lines,
            width,
        })
    }

    pub(crate) fn size(&self) -> Vec2 {
        let picture = self.preview.image.as_ref().map_or(0.0, |_| PICTURE_HEIGHT);
        let text: f32 = self.lines.iter().map(|l| l.size().y + LINE_GAP).sum();
        vec2(self.width, picture + text - LINE_GAP + 2.0 * INSET)
    }

    /// Opens the page when clicked.
    pub(crate) fn sense(&self, ui: &Ui, message: &Message, area: Rect) -> Response {
        let id = ui.scope_id().with(("link card", message.id.as_str()));
        let response = ui
            .interact(area, id, Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let said: Vec<&str> = [
            self.preview.title.as_str(),
            &self.preview.description,
            &self.host,
        ]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect();
        let name = format!("Link preview: {}", said.join(", "));
        response.widget_info(|| WidgetInfo::labeled(Role::Link, true, &name));
        if response.clicked() {
            ui.ctx().open_url(OpenUrl::new_tab(&self.address));
        }
        response.clone().on_hover_text_at_pointer(&self.address);
        response
    }

    pub(crate) fn paint(
        self,
        ui: &Ui,
        message: &Message,
        response: &Response,
        background: Color32,
        images: &mut Images,
    ) {
        let colors = theme::colors(ui.visuals());
        let area = response.rect;
        let radius = CornerRadius::same(theme::QUOTE_RADIUS);
        ui.painter().rect_filled(area, radius, background);
        let mut top = area.top() + INSET;
        if let Some(id) = &self.preview.image {
            let picture = Rect::from_min_size(area.min, vec2(area.width(), PICTURE_HEIGHT));
            images.belongs(id, message);
            match images.see(id) {
                Picture::Ready(texture) => {
                    let size = texture.resolution_vec2();
                    let scale = (picture.width() / size.x).min(picture.height() / size.y);
                    let fitted = Rect::from_center_size(picture.center(), size * scale);
                    let whole = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
                    ui.painter()
                        .image(texture.id(), fitted, whole, Color32::WHITE);
                }
                Picture::Loading => {}
                Picture::Failed => {
                    ui.painter().text(
                        picture.center(),
                        Align2::CENTER_CENTER,
                        "Picture could not be shown",
                        theme::regular(DESCRIPTION_SIZE),
                        colors.muted_text,
                    );
                }
            }
            top = picture.bottom() + INSET;
        }
        for line in self.lines {
            let height = line.size().y;
            // Each carries its colour.
            ui.painter()
                .galley(pos2(area.left() + INSET, top), line, colors.text);
            top += height + LINE_GAP;
        }
        if response.has_focus() {
            let stroke = Stroke::new(2.0, colors.accent);
            ui.painter()
                .rect_stroke(area, radius, stroke, StrokeKind::Inside);
        }
    }
}

/// Where the card leads. The network may have read the link of the text in
/// another form; only web addresses are opened.
fn target(read: &str, links: &[Arc<str>], body: &str) -> Option<String> {
    let mut pages: Vec<&str> = links
        .iter()
        .map(|link| &**link)
        .filter(|link| is_web(link))
        .collect();
    pages.dedup();
    if let Some(link) = pages.iter().find(|link| bare(link) == bare(read)) {
        return Some((*link).to_owned());
    }
    // A domain written without its scheme is not a link of the text.
    if is_domain(read) && written_apart(read, links, body) {
        return Some(format!("https://{read}"));
    }
    if let [only] = pages[..] {
        return Some(only.to_owned());
    }
    is_web(read).then(|| read.to_owned())
}

/// Whether `read` starts like a domain name, with or without a port.
fn is_domain(read: &str) -> bool {
    let start = read.split(['/', '?', '#']).next().unwrap_or_default();
    // An `@` or a backslash would make a browser go somewhere else.
    start.contains('.') && !start.contains(['@', '\\'])
}

/// Whether the text says `read` somewhere that is not part of a link.
fn written_apart(read: &str, links: &[Arc<str>], body: &str) -> bool {
    let apart = links
        .iter()
        .fold(body.to_owned(), |text, link| text.replace(&**link, " "));
    apart.contains(read)
}

/// What follows the scheme of a web address.
fn after_scheme(address: &str) -> Option<&str> {
    let (scheme, rest) = address.split_once("://")?;
    ["http", "https"]
        .iter()
        .any(|web| scheme.eq_ignore_ascii_case(web))
        .then_some(rest)
}

fn is_web(address: &str) -> bool {
    after_scheme(address).is_some()
}

/// An address without what two ways of writing it may differ in.
fn bare(address: &str) -> &str {
    let address = after_scheme(address).unwrap_or(address);
    let address = address.strip_prefix("www.").unwrap_or(address);
    address.trim_end_matches('/')
}

/// The host a browser goes to, with other alphabets spelt out so that none
/// passes for another.
fn host(address: &str) -> Option<String> {
    let url = Url::parse(address).ok()?;
    let host = url.host_str()?;
    (!host.is_empty() && host.len() <= LONGEST_HOST).then(|| host.to_owned())
}
