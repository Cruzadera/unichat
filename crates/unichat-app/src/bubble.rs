//! One message as a bubble of selectable text with links.

use std::sync::Arc;

use eframe::egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontId, Galley, OpenUrl, Pos2, Rect, Response, Role,
    Sense, Shape, Stroke, StrokeKind, TextFormat, Ui, Vec2, WidgetInfo, pos2,
    text::{LayoutJob, TextWrapping},
    text_selection::LabelSelectionState,
    vec2,
};
use unichat_core::{
    Attachment, AttachmentKind, DELETED_TEXT, Message, MessageId, Reaction, Reply, Span, SpanStyle,
};
use unichat_store::safe_name;

use crate::{
    actions::{self, Action},
    audio::{self, Player},
    files::{self, Files, Status},
    icons,
    images::{Images, Picture},
    link_card::LinkCard,
    location_card::LocationCard,
    save::{self, Saves},
    theme, video,
};

const PADDING: Vec2 = vec2(11.0, 7.0);
const TEXT_SIZE: f32 = 14.5;
const TIME_SIZE: f32 = 11.0;
/// That of the font at `TEXT_SIZE`; every glyph of a message has it.
const LINE_HEIGHT: f32 = 17.0;
/// Of the width of the timeline.
const MAX_WIDTH: f32 = 0.7;
/// What a bubble never goes past, however wide the window is.
const WIDEST: f32 = 520.0;
const NAME_SIZE: f32 = 12.5;
const NAME_GAP: f32 = 2.0;
/// Between the text and the time on its line.
const TIME_GAP: f32 = 10.0;

/// What a click on a bubble asks for.
pub(crate) enum Clicked {
    /// The message its quote shows.
    Quote(MessageId),
    Action(Action),
    /// An attachment to open.
    Open(Attachment),
    /// An image to preview.
    View(Attachment),
    /// A video to play.
    Play(Attachment),
    /// An attachment to save.
    Download(Attachment),
    /// What a player of audio was asked.
    Audio(Attachment, audio::Ask),
}

/// A message as drawn.
pub(crate) struct Shown {
    /// The bubble, its reactions included.
    pub(crate) rect: Rect,
    /// Where what was said starts, below the name of who said it: it stays put
    /// when the name goes, as when older messages are loaded above.
    pub(crate) body: f32,
    pub(crate) clicked: Option<Clicked>,
}

/// What a bubble says about its message besides what is in it.
pub(crate) struct About<'a> {
    /// Their name, when the bubble is to say it.
    pub(crate) sender: Option<&'a str>,
    pub(crate) time: &'a str,
    /// The owner can still rewrite it.
    pub(crate) editable: bool,
}

/// What holds and fetches what messages carry.
pub(crate) struct Media<'a> {
    pub(crate) images: &'a mut Images,
    pub(crate) files: &'a Files,
    pub(crate) saves: &'a Saves,
    pub(crate) player: &'a Player,
}

/// Draws the message at the side of whoever sent it.
pub(crate) fn show(
    ui: &mut Ui,
    message: &Message,
    about: About<'_>,
    media: &mut Media<'_>,
) -> Shown {
    let colors = theme::colors(ui.visuals());
    let Media {
        images,
        files,
        saves,
        player,
    } = media;
    let About {
        sender,
        time,
        editable,
    } = about;
    let widest = (ui.available_width() * MAX_WIDTH).min(WIDEST);
    let (job, links) = layout(&content(message), widest, colors);
    let galley = ui.painter().layout_job(job);
    let preview = message.link_preview.as_ref();
    let link_card = preview.filter(|_| !message.deleted).and_then(|preview| {
        let widest = (widest - 2.0 * PADDING.x).min(PHOTO.x);
        LinkCard::new(ui, preview, &links, &message.body, widest)
    });
    let link_size = link_card
        .as_ref()
        .map_or(Vec2::ZERO, |card| card.size() + vec2(0.0, QUOTE_GAP));
    let quote = message
        .reply
        .as_ref()
        .map(|reply| Quoted::new(ui, reply, widest));
    let quote_size = quote.as_ref().map_or(Vec2::ZERO, Quoted::size);
    let name = sender.map(|sender| {
        let color = colors.sender(sender);
        let mut job =
            LayoutJob::simple_singleline(sender.into(), theme::semibold(NAME_SIZE), color);
        job.wrap = TextWrapping::truncate_at_width((widest - 2.0 * PADDING.x).max(0.0));
        ui.painter().layout_job(job)
    });
    let name_width = name.as_ref().map_or(0.0, |name| name.size().x);
    let name_height = name.as_ref().map_or(0.0, |name| name.size().y + NAME_GAP);
    let footer = if message.edited {
        format!("edited {time}")
    } else {
        time.to_owned()
    };
    let time_galley =
        ui.painter()
            .layout_no_wrap(footer, theme::regular(TIME_SIZE), colors.muted_text);
    let photos: Vec<&Attachment> = photos(message).collect();
    // A fixed box, so that nothing moves when a picture arrives.
    let photo = vec2(widest.min(PHOTO.x), PHOTO.y);
    let photos_height = photos.len() as f32 * (photo.y + QUOTE_GAP);
    let cards: Vec<&Attachment> = cards(message).collect();
    let card = vec2(widest.min(PHOTO.x), CARD);
    let cards_height = cards.len() as f32 * (card.y + QUOTE_GAP);
    let place = message.location.as_ref().filter(|_| !message.deleted);
    let place = place.map(|location| LocationCard::new(ui, location, photo.x));
    let place_size = place.as_ref().map_or(Vec2::ZERO, LocationCard::size);
    let place_height = place.as_ref().map_or(0.0, |_| place_size.y + QUOTE_GAP);
    let photos_width = if photos.is_empty() && cards.is_empty() && place.is_none() {
        0.0
    } else {
        photo.x
    };
    // Only a picture: there is no line of text to make room for.
    let text_height = if galley.text().is_empty() {
        0.0
    } else {
        galley.size().y
    };
    // The time goes after the last line of text, where there is room for it.
    let after = galley
        .rows
        .last()
        .filter(|_| !galley.text().is_empty() && link_card.is_none())
        .map(|row| row.rect().right() + TIME_GAP + time_galley.size().x)
        .filter(|&after| after <= widest - 2.0 * PADDING.x);
    let footer_height = match after {
        Some(_) => 0.0,
        None => time_galley.size().y,
    };
    let width = galley
        .size()
        .x
        .max(after.unwrap_or(time_galley.size().x))
        .max(name_width)
        .max(quote_size.x)
        .max(photos_width)
        .max(link_size.x);
    let attached_height = photos_height + cards_height + place_height;
    let height =
        name_height + quote_size.y + attached_height + text_height + link_size.y + footer_height;
    let size = vec2(width, height) + 2.0 * PADDING;
    let row = vec2(ui.available_width(), size.y);
    let (row, _) = ui.allocate_exact_size(row, Sense::hover());
    let left = if message.outgoing {
        row.right() - size.x
    } else {
        row.left()
    };
    let bubble = Rect::from_min_size(pos2(left, row.top()), size);

    let quote_top = bubble.min + PADDING + vec2(0.0, name_height);
    let photos_at = quote_top + vec2(0.0, quote_size.y);
    let cards_at = photos_at + vec2(0.0, photos_height);
    let place_at = cards_at + vec2(0.0, cards_height);
    let text_at = place_at + vec2(0.0, place_height);
    let mut go_to = None;
    let mut action = None;
    // Under the text, for what is done on the rest of the bubble.
    if !message.deleted {
        let id = ui.scope_id().with(("bubble", message.id.as_str()));
        let around = ui.interact(bubble, id, Sense::click());
        if around.double_clicked() {
            action = Some(Action::Reply);
        }
        actions::menu(&around, message, editable, &mut action);
    }
    // Before the text, so that a selection runs through both in order.
    let name = name.map(|name| {
        let id = ui.scope_id().with(("sender", message.id.as_str()));
        let area = Rect::from_min_size(bubble.min + PADDING, name.size());
        let response = ui.interact(area, id, Sense::click_and_drag());
        let said = name.text().to_owned();
        response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &said));
        if !message.deleted {
            actions::menu(&response, message, editable, &mut action);
        }
        (name, response)
    });
    let response = ui.interact(
        Rect::from_min_size(text_at, galley.size()),
        ui.scope_id().with(("message", message.id.as_str())),
        Sense::click_and_drag(),
    );
    let who = if message.outgoing {
        "You"
    } else {
        &message.sender_name
    };
    let edited = if message.edited { ", edited" } else { "" };
    response.widget_info(|| {
        let said = match (galley.text(), &message.location) {
            ("", Some(location)) => location.label(),
            ("", None) => cards.first().map_or("Photo", |a| kind_name(a.kind)).into(),
            (text, _) => text.into(),
        };
        let name = format!("{who}: {said}{edited}, {time}");
        WidgetInfo::labeled(Role::Label, true, name)
    });
    let quote_at = quote.as_ref().map(|quote| {
        let width = size.x - 2.0 * PADDING.x;
        let area = Rect::from_min_size(quote_top, vec2(width, quote.height()));
        if quote.sense(ui, message, area) {
            go_to = message.reply.as_ref().map(|reply| reply.to.clone());
        }
        area
    });
    if !message.deleted {
        actions::menu(&response, message, editable, &mut action);
        actions::beside(ui, message, editable, bubble, &mut action);
    }
    let link_card = link_card.map(|card| {
        let at = text_at + vec2(0.0, text_height + QUOTE_GAP);
        let area = vec2(size.x - 2.0 * PADDING.x, card.size().y);
        let response = card.sense(ui, message, Rect::from_min_size(at, area));
        actions::menu(&response, message, editable, &mut action);
        (card, response)
    });
    let areas: Vec<Rect> = (0..photos.len())
        .map(|n| {
            let down = n as f32 * (photo.y + QUOTE_GAP);
            Rect::from_min_size(photos_at + vec2(0.0, down), photo)
        })
        .collect();
    let mut open = None;
    let mut watch = None;
    let mut card_areas = Vec::new();
    let mut players = Vec::new();
    let mut heard = None;
    for (n, attachment) in cards.iter().enumerate() {
        let down = n as f32 * (card.y + QUOTE_GAP);
        let area = Rect::from_min_size(cards_at + vec2(0.0, down), card);
        if audio::is_audio(attachment.kind) {
            let (about, saving) = (detail(attachment), saves.status(&attachment.id));
            let (sensed, ask) =
                audio::card::sense(ui, message, attachment, area, &about, player, saving);
            if let Some(ask) = ask {
                heard = Some(((*attachment).clone(), ask));
            }
            players.push((*attachment, area, sensed));
        } else if sense_card(ui, message, attachment, area, files, saves) {
            match video::is_played(attachment) {
                true => watch = Some((*attachment).clone()),
                false => open = Some((*attachment).clone()),
            }
        }
        card_areas.push((*attachment, area));
    }
    let place = place.map(|card| {
        let area = Rect::from_min_size(place_at, card.size());
        let response = card.sense(ui, message, area);
        actions::menu(&response, message, editable, &mut action);
        (card, area, response)
    });
    let mut videos = Vec::new();
    let mut view = None;
    let mut pictures = Vec::new();
    for (attachment, area) in photos.iter().zip(&areas) {
        if attachment.kind != AttachmentKind::Video {
            let id = ui
                .scope_id()
                .with(("photo", message.id.as_str(), attachment.id.as_str()));
            let response = ui
                .interact(*area, id, Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            actions::menu(&response, message, editable, &mut action);
            if response.clicked() {
                view = Some((*attachment).clone());
            }
            pictures.push(Some(response));
        }
        if attachment.kind == AttachmentKind::Video {
            let id = ui
                .scope_id()
                .with(("play", message.id.as_str(), attachment.id.as_str()));
            let play = ui.interact(*area, id, Sense::click());
            let name = format!("Play video: {}", safe_name(&attachment.file_name));
            play.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
            if play.clicked() {
                // Only a video is drawn this way.
                watch = Some((*attachment).clone());
            }
            videos.push((*area, saves.status(&attachment.id)));
            pictures.push(None);
        }
    }
    // Sensed after what they are on, so that the click is theirs.
    let attached = card_areas
        .iter()
        .map(|(attachment, area)| (*attachment, card_button(*area)))
        .chain(
            photos
                .iter()
                .zip(&areas)
                .map(|(a, area)| (*a, corner_button(*area))),
        );
    let mut downloads = Vec::new();
    let mut download = None;
    for (attachment, area) in attached {
        let response = sense_download(ui, message, attachment, area);
        if response.clicked() {
            download = Some(attachment.clone());
        }
        downloads.push((attachment, response));
    }
    let pill = reactions(ui, message, bubble);
    let drawn = pill.map_or(bubble, |pill| bubble.union(pill));
    let clicked = go_to
        .map(Clicked::Quote)
        .or(open.map(Clicked::Open))
        .or(view.map(Clicked::View))
        .or(watch.map(Clicked::Play))
        .or(download.map(Clicked::Download))
        .or(heard.map(|(attachment, ask)| Clicked::Audio(attachment, ask)))
        .or(action.map(Clicked::Action));
    let shown = Shown {
        rect: drawn,
        body: bubble.top() + name_height,
        clicked,
    };
    if !ui.is_rect_visible(bubble) {
        return shown;
    }
    let fill = if message.outgoing {
        colors.outgoing
    } else {
        colors.incoming
    };
    // A sticker on its own floats on the background, as in ZapFast.
    let bare = quote.is_none()
        && message.body.is_empty()
        && message
            .attachments
            .iter()
            .all(|a| a.kind == AttachmentKind::Sticker)
        && !message.attachments.is_empty()
        && !message.deleted;
    if !bare {
        ui.painter()
            .rect_filled(bubble, CornerRadius::same(theme::BUBBLE_RADIUS), fill);
    }
    if let Some((name, response)) = name {
        let color = colors.sender(name.text());
        let at = response.rect.min;
        LabelSelectionState::label_text_selection(ui, &response, at, name, color, Stroke::NONE);
    }
    let inset = if message.outgoing {
        colors.quote_outgoing
    } else {
        colors.quote_incoming
    };
    if let (Some(quote), Some(area)) = (quote, quote_at) {
        quote.paint(ui, area, inset);
    }
    if let Some((card, response)) = link_card {
        card.paint(ui, message, &response, inset, images);
    }
    for ((attachment, area), response) in photos.iter().zip(areas).zip(pictures) {
        // A video is shown by its still picture.
        let mut still = (*attachment).clone();
        if let Some(preview) = &still.preview
            && still.kind == AttachmentKind::Video
        {
            still.id = preview.clone();
        }
        images.belongs(&still.id, message);
        paint_photo(ui, &still, area, images, response);
        // A video says it over its play button.
        if attachment.kind != AttachmentKind::Video {
            paint_saving(ui, area, saves.status(&attachment.id));
        }
    }
    for (area, saving) in videos {
        paint_play(ui, area);
        paint_saving(ui, area, saving);
    }
    for (attachment, area, sensed) in &players {
        let saving = saves.status(&attachment.id);
        audio::card::paint(ui, attachment, *area, sensed, player, saving);
    }
    for (attachment, area) in card_areas {
        if audio::is_audio(attachment.kind) {
            continue;
        }
        let (opening, saving) = (files.status(&attachment.id), saves.status(&attachment.id));
        paint_card(ui, attachment, area, opening, saving);
    }
    for (_, response) in &downloads {
        paint_download(ui, response);
    }
    if let Some((card, area, response)) = place {
        card.paint(ui, message, area, images, &response);
    }
    if let Some(pill) = pill {
        paint_reactions(ui, message, pill);
    }
    // Raised by a point beside text, whose baseline is higher.
    let raised = vec2(0.0, if after.is_some() { 1.0 } else { 0.0 });
    ui.painter().galley(
        bubble.max - PADDING - time_galley.size() - raised,
        time_galley,
        colors.muted_text,
    );
    LabelSelectionState::label_text_selection(
        ui,
        &response,
        text_at,
        galley.clone(),
        colors.text,
        Stroke::NONE,
    );
    follow_link(ui, response, &galley, &links, text_at.to_vec2());
    shown
}

/// The room a picture takes.
const PHOTO: Vec2 = vec2(260.0, 195.0);

/// The pictures a message shows.
fn photos(message: &Message) -> impl Iterator<Item = &Attachment> {
    let shown = message.attachments.iter();
    shown.filter(move |a| drawn(a) && !message.deleted)
}

/// Whether an attachment is shown as a picture.
fn drawn(attachment: &Attachment) -> bool {
    match attachment.kind {
        AttachmentKind::Image | AttachmentKind::Sticker => true,
        // Only what is really a video hides its name behind a picture.
        AttachmentKind::Video => {
            attachment.preview.is_some() && files::is_video(&attachment.file_name)
        }
        AttachmentKind::Audio | AttachmentKind::File | AttachmentKind::Voice(_) => false,
    }
}

/// The attachments shown as a card that opens them.
fn cards(message: &Message) -> impl Iterator<Item = &Attachment> {
    let shown = message.attachments.iter();
    shown.filter(move |a| !drawn(a) && !message.deleted)
}

const fn kind_name(kind: AttachmentKind) -> &'static str {
    match kind {
        AttachmentKind::Image => "Photo",
        AttachmentKind::Video => "Video",
        AttachmentKind::Audio => "Audio",
        AttachmentKind::File => "File",
        AttachmentKind::Sticker => "Sticker",
        AttachmentKind::Voice(_) => "Voice message",
    }
}

/// The kind of an attachment and, when known, its size.
fn detail(attachment: &Attachment) -> String {
    let kind = kind_name(attachment.kind).to_owned();
    match attachment.size_bytes {
        None => kind,
        Some(bytes) if bytes < 1024 => format!("{kind} · {bytes} B"),
        Some(bytes) if bytes < 1024 * 1024 => format!("{kind} · {} KB", bytes / 1024),
        Some(bytes) => format!("{kind} · {:.1} MB", bytes as f64 / (1024.0 * 1024.0)),
    }
}

/// Whether the card was clicked.
fn sense_card(
    ui: &Ui,
    message: &Message,
    attachment: &Attachment,
    area: Rect,
    files: &Files,
    saves: &Saves,
) -> bool {
    let id = ui
        .scope_id()
        .with(("card", message.id.as_str(), attachment.id.as_str()));
    let response = ui.interact(area, id, Sense::click());
    let state = match files.status(&attachment.id) {
        _ if !files::can_open(&attachment.file_name) => ", not opened by UniChat",
        Status::Idle => "",
        Status::Downloading => ", downloading",
        Status::Failed => ", could not be opened",
    };
    let state = match saves.status(&attachment.id) {
        None => state,
        Some(save::Status::Downloading) => ", downloading",
        Some(save::Status::Failed) => ", download failed",
    };
    let (verb, state) = match video::is_played(attachment) {
        // It is not handed to the desktop, so nothing is said of that.
        true => (
            "Play video",
            match saves.status(&attachment.id) {
                None => "",
                _ => state,
            },
        ),
        false => ("Open", state),
    };
    let name = format!(
        "{verb} {}, {}{state}",
        safe_name(&attachment.file_name),
        detail(attachment)
    );
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
    response.clicked()
}

/// The button that saves what a card holds, at its end.
fn card_button(card: Rect) -> Rect {
    let center = pos2(card.right() - 20.0, card.center().y);
    Rect::from_center_size(center, Vec2::splat(DOWNLOAD))
}

/// The same over a picture, in its top corner.
fn corner_button(picture: Rect) -> Rect {
    let corner = picture.right_top() + vec2(-DOWNLOAD - 6.0, 6.0);
    Rect::from_min_size(corner, Vec2::splat(DOWNLOAD))
}

fn sense_download(ui: &Ui, message: &Message, attachment: &Attachment, area: Rect) -> Response {
    let id = ui
        .scope_id()
        .with(("download", message.id.as_str(), attachment.id.as_str()));
    let response = ui
        .interact(area, id, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("Download");
    let name = format!("Download {}", safe_name(&attachment.file_name));
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
    response
}

fn paint_download(ui: &Ui, button: &Response) {
    let colors = theme::colors(ui.visuals());
    let painter = ui.painter();
    let center = button.rect.center();
    painter.circle_filled(center, DOWNLOAD / 2.0, colors.content.gamma_multiply(0.85));
    if button.hovered() || button.has_focus() {
        let stroke = Stroke::new(1.5, colors.accent);
        painter.circle_stroke(center, DOWNLOAD / 2.0, stroke);
    }
    let area = Rect::from_center_size(center, Vec2::splat(15.0));
    icons::paint(painter, area, icons::DOWNLOAD, colors.text);
}

/// What a picture says about being saved.
fn paint_saving(ui: &Ui, area: Rect, status: Option<save::Status>) {
    let colors = theme::colors(ui.visuals());
    let note = match status {
        None => return,
        Some(save::Status::Downloading) => "Downloading…",
        Some(save::Status::Failed) => "Download failed",
    };
    let painter = ui.painter();
    let line = Rect::from_min_max(pos2(area.left(), area.bottom() - 20.0), area.max);
    painter.rect_filled(
        line,
        CornerRadius::ZERO,
        colors.content.gamma_multiply(0.85),
    );
    painter.text(
        line.center(),
        Align2::CENTER_CENTER,
        note,
        theme::regular(12.0),
        colors.text,
    );
}

fn paint_card(
    ui: &Ui,
    attachment: &Attachment,
    area: Rect,
    status: Status,
    saving: Option<save::Status>,
) {
    let colors = theme::colors(ui.visuals());
    let painter = ui.painter().with_clip_rect(area.intersect(ui.clip_rect()));
    let radius = CornerRadius::same(theme::CARD_RADIUS);
    painter.rect_filled(area, radius, colors.content);
    let center = pos2(area.left() + 21.0, area.center().y);
    let icon = Rect::from_center_size(center, Vec2::splat(22.0));
    let played = video::is_played(attachment);
    let kind = if played { icons::PLAY } else { icons::FILE };
    icons::paint(&painter, icon, kind, colors.accent);
    let at = pos2(area.left() + 42.0, area.center().y);
    // Shortened in the middle: the end says what kind of file it is.
    let room = card_button(area).left() - at.x - 6.0;
    let name: Vec<char> = safe_name(&attachment.file_name).chars().collect();
    let layout = |text: String| painter.layout_no_wrap(text, theme::regular(14.0), colors.text);
    let mut shown = layout(name.iter().collect());
    let mut head = name.len().saturating_sub(10);
    while shown.size().x > room && head > 0 {
        head -= 1;
        let tail = name.len().saturating_sub(9);
        let parts = name[..head].iter().chain(&['…']).chain(&name[tail..]);
        shown = layout(parts.collect());
    }
    painter.galley(at - vec2(0.0, shown.size().y), shown, colors.text);
    let below = match status {
        _ if !files::can_open(&attachment.file_name) => {
            "UniChat does not open this kind of file".into()
        }
        _ if played => detail(attachment),
        Status::Idle => detail(attachment),
        Status::Downloading => "Downloading…".into(),
        Status::Failed => "Could not be opened. Click to retry.".into(),
    };
    let below = match saving {
        None => below,
        Some(save::Status::Downloading) => "Downloading…".into(),
        Some(save::Status::Failed) => "Download failed".into(),
    };
    painter.text(
        at + vec2(0.0, 2.0),
        Align2::LEFT_TOP,
        below,
        theme::regular(12.0),
        colors.muted_text,
    );
}

fn paint_play(ui: &Ui, area: Rect) {
    let colors = theme::colors(ui.visuals());
    let painter = ui.painter();
    let center = area.center();
    painter.circle_filled(center, 22.0, colors.content.gamma_multiply(0.8));
    let tip = [
        center + vec2(-6.0, -10.0),
        center + vec2(11.0, 0.0),
        center + vec2(-6.0, 10.0),
    ];
    painter.add(Shape::convex_polygon(
        tip.to_vec(),
        colors.text,
        Stroke::NONE,
    ));
}

/// The side of a download button.
const DOWNLOAD: f32 = 26.0;

/// The room a card takes.
const CARD: f32 = 52.0;

/// Draws a picture within `area`, keeping its shape.
fn paint_photo(
    ui: &Ui,
    attachment: &Attachment,
    area: Rect,
    images: &mut Images,
    clickable: Option<Response>,
) {
    let colors = theme::colors(ui.visuals());
    if !ui.is_rect_visible(area) {
        return;
    }
    // A video's still picture is clicked through its play button.
    let is_image = clickable.is_some();
    let response = clickable.unwrap_or_else(|| {
        let id = ui.scope_id().with(("still", attachment.id.as_str()));
        ui.interact(area, id, Sense::hover())
    });
    if response.has_focus() {
        let stroke = Stroke::new(2.0, colors.accent);
        ui.painter()
            .rect_stroke(area, CornerRadius::same(8), stroke, StrokeKind::Inside);
    }
    let name = &attachment.file_name;
    let (label, note) = match images.see(&attachment.id) {
        Picture::Loading => (format!("Loading photo: {name}"), Some("Loading photo…")),
        Picture::Failed => (
            format!("Photo not shown: {name}"),
            Some("Photo could not be shown"),
        ),
        Picture::Ready(texture) => {
            let size = texture.resolution_vec2();
            let scale = (area.width() / size.x).min(area.height() / size.y);
            let fitted = Rect::from_center_size(area.center(), size * scale);
            let whole = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
            ui.painter()
                .image(texture.id(), fitted, whole, Color32::WHITE);
            (format!("Photo: {name}"), None)
        }
    };
    if let Some(note) = note {
        ui.painter()
            .rect_filled(area, CornerRadius::same(6), colors.field);
        ui.painter().text(
            area.center(),
            Align2::CENTER_CENTER,
            note,
            theme::regular(12.0),
            colors.muted_text,
        );
    }
    let role = if is_image { Role::Button } else { Role::Image };
    response.widget_info(|| WidgetInfo::labeled(role, true, label.clone()));
}

const QUOTE_SIZE: f32 = 12.5;
/// The bar on the left of a quote and the room around its two lines.
const QUOTE_INSET: f32 = 10.0;
const QUOTE_GAP: f32 = 4.0;

/// The block above a reply that shows what it answers.
struct Quoted {
    who: Option<Arc<Galley>>,
    text: Arc<Galley>,
}

impl Quoted {
    fn new(ui: &Ui, reply: &Reply, widest: f32) -> Self {
        let colors = theme::colors(ui.visuals());
        let width = (widest - 2.0 * PADDING.x - 2.0 * QUOTE_INSET).max(0.0);
        let line = |text: &str, font: FontId, color: Color32| {
            let mut job = LayoutJob::simple_singleline(text.replace('\n', " "), font, color);
            job.wrap = TextWrapping::truncate_at_width(width);
            ui.painter().layout_job(job)
        };
        let quote = reply.quote.as_ref();
        let who = quote.map(|quote| {
            let who = if quote.outgoing {
                "You"
            } else {
                &quote.sender_name
            };
            let color = if quote.outgoing {
                colors.accent
            } else {
                colors.sender(who)
            };
            line(who, theme::semibold(QUOTE_SIZE), color)
        });
        let text = quote.map_or("Original message not loaded", |quote| &quote.text);
        let text = line(text, theme::regular(QUOTE_SIZE), colors.muted_text);
        Self { who, text }
    }

    fn height(&self) -> f32 {
        self.who.as_ref().map_or(0.0, |who| who.size().y) + self.text.size().y + 8.0
    }

    /// The room it takes in a bubble.
    fn size(&self) -> Vec2 {
        let who = self.who.as_ref().map_or(0.0, |who| who.size().x);
        let width = who.max(self.text.size().x) + 2.0 * QUOTE_INSET;
        vec2(width, self.height() + QUOTE_GAP)
    }

    /// Whether it was clicked.
    fn sense(&self, ui: &Ui, message: &Message, area: Rect) -> bool {
        let id = ui.scope_id().with(("quote", message.id.as_str()));
        let response = ui.interact(area, id, Sense::click());
        response.widget_info(|| {
            let who = self.who.as_ref();
            let name = who.map_or_else(
                || format!("Reply: {}", self.text.text()),
                |who| format!("Reply to {}: {}", who.text(), self.text.text()),
            );
            WidgetInfo::labeled(Role::Button, true, name)
        });
        response.on_hover_cursor(CursorIcon::PointingHand).clicked()
    }

    fn paint(self, ui: &Ui, area: Rect, background: Color32) {
        let colors = theme::colors(ui.visuals());
        let painter = ui.painter();
        let radius = CornerRadius::same(theme::QUOTE_RADIUS);
        painter.rect_filled(area, radius, background);
        let bar = Rect::from_min_size(area.min, vec2(3.0, area.height()));
        painter.rect_filled(bar, CornerRadius::same(2), colors.accent);
        let mut at = area.min + vec2(QUOTE_INSET, 4.0);
        if let Some(who) = self.who {
            let height = who.size().y;
            // It carries its colour.
            painter.galley(at, who, colors.text);
            at.y += height;
        }
        painter.galley(at, self.text, colors.muted_text);
    }
}

/// The emoji of `reactions`, most used first, each with who used it.
fn grouped(reactions: &[Reaction]) -> Vec<(&str, Vec<&str>)> {
    let mut groups: Vec<(&str, Vec<&str>)> = Vec::new();
    for reaction in reactions {
        let who = if reaction.outgoing {
            "You"
        } else {
            &reaction.sender_name
        };
        match groups
            .iter_mut()
            .find(|(emoji, _)| *emoji == reaction.emoji)
        {
            Some((_, names)) => names.push(who),
            None => groups.push((&reaction.emoji, vec![who])),
        }
    }
    groups.sort_by_key(|(_, names)| std::cmp::Reverse(names.len()));
    groups
}

/// The side of the square each emoji of the pill is drawn in.
const PILL_EMOJI: f32 = 16.0;

/// Up to three emoji, and how many reactions there are when more than one.
fn pill_content(reactions: &[Reaction]) -> (Vec<&str>, Option<usize>) {
    let groups = grouped(reactions);
    let emoji = groups.iter().take(3).map(|(emoji, _)| *emoji).collect();
    (emoji, Some(reactions.len()).filter(|&count| count > 1))
}

fn pill_count(ui: &Ui, count: Option<usize>) -> Option<Arc<Galley>> {
    let colors = theme::colors(ui.visuals());
    count.map(|count| {
        let text = format!(" {count}");
        ui.painter()
            .layout_no_wrap(text, theme::regular(12.0), colors.text)
    })
}

/// How far the pill of reactions overlaps its bubble.
const OVERLAP: f32 = 7.0;

/// Makes room below `bubble` for the pill, and says who reacted on hovering it.
fn reactions(ui: &mut Ui, message: &Message, bubble: Rect) -> Option<Rect> {
    if message.reactions.is_empty() {
        return None;
    }
    let (emoji, count) = pill_content(&message.reactions);
    let count = pill_count(ui, count).map_or(0.0, |count| count.size().x);
    let size = vec2(
        emoji.len() as f32 * PILL_EMOJI + count + 14.0,
        PILL_EMOJI + 6.0,
    );
    let left = if message.outgoing {
        bubble.right() - size.x - 8.0
    } else {
        bubble.left() + 8.0
    };
    let pill = Rect::from_min_size(pos2(left, bubble.bottom() - OVERLAP), size);
    // The row of the bubble is already taken; take what hangs below it.
    ui.allocate_space(vec2(0.0, size.y - OVERLAP));
    let id = ui.scope_id().with(("reactions", message.id.as_str()));
    let response = ui.interact(pill, id, Sense::hover());
    let groups = grouped(&message.reactions);
    let lines: Vec<String> = groups
        .iter()
        .map(|(emoji, names)| format!("{emoji}: {}", names.join(", ")))
        .collect();
    response.widget_info(|| {
        let name = format!("Reactions: {}", lines.join(" · "));
        WidgetInfo::labeled(Role::Label, true, name)
    });
    response.on_hover_text(lines.join("\n"));
    Some(pill)
}

fn paint_reactions(ui: &Ui, message: &Message, pill: Rect) {
    let colors = theme::colors(ui.visuals());
    let own = message.reactions.iter().any(|reaction| reaction.outgoing);
    let border = if own { colors.accent } else { colors.content };
    ui.painter().rect(
        pill,
        CornerRadius::same(10),
        colors.selected,
        Stroke::new(1.5, border),
        StrokeKind::Inside,
    );
    let (emoji, count) = pill_content(&message.reactions);
    let mut left = pill.left() + 7.0;
    for emoji in emoji {
        let at = pos2(left, pill.center().y - PILL_EMOJI / 2.0);
        let square = Rect::from_min_size(at, Vec2::splat(PILL_EMOJI));
        fastframe_emoji::paint_cluster(ui, emoji, square);
        left += PILL_EMOJI;
    }
    if let Some(count) = pill_count(ui, count) {
        let at = pos2(left, pill.center().y - count.size().y / 2.0);
        ui.painter().galley(at, count, colors.text);
    }
}

/// Shows the address of the link under the pointer and opens it on a click.
fn follow_link(ui: &Ui, response: Response, galley: &Galley, links: &[Arc<str>], at: Vec2) {
    let Some(pointer) = response.hover_pos().or(response.interact_pointer_pos()) else {
        return;
    };
    let Some(address) = link_at(galley, links, pointer - at) else {
        return;
    };
    ui.set_cursor_icon(CursorIcon::PointingHand);
    if response.clicked() {
        ui.ctx().open_url(OpenUrl::new_tab(&**address));
    }
    response.on_hover_text_at_pointer(&**address);
}

/// The address of the link drawn at `position`, not merely the closest one.
fn link_at<'a>(galley: &Galley, links: &'a [Arc<str>], position: Pos2) -> Option<&'a Arc<str>> {
    let row = galley
        .rows
        .iter()
        .find(|row| row.rect().y_range().contains(position.y))?;
    let x = position.x - row.pos.x;
    let glyph = row
        .glyphs
        .iter()
        .find(|glyph| (glyph.pos.x..glyph.pos.x + glyph.advance_width).contains(&x))?;
    let index = glyph
        .line_height
        .to_bits()
        .checked_sub(link_mark(0).to_bits())?;
    links.get(index as usize)
}

/// The text of a message; its attachments are drawn apart.
fn content(message: &Message) -> Vec<Span> {
    if message.deleted {
        return vec![Span {
            text: DELETED_TEXT.into(),
            style: SpanStyle {
                italic: true,
                ..SpanStyle::default()
            },
            link: None,
        }];
    }
    if message.spans.is_empty() {
        linkified(&message.body)
    } else {
        message.spans.clone()
    }
}

/// Unformatted text with its `http` and `https` addresses as links.
fn linkified(text: &str) -> Vec<Span> {
    let lower = text.to_ascii_lowercase();
    let mut spans = Vec::new();
    let mut done = 0;
    for (start, _) in lower.match_indices("http") {
        let rest = &lower[start..];
        let Some(scheme) = ["http://", "https://"]
            .into_iter()
            .find(|scheme| rest.starts_with(scheme))
        else {
            continue;
        };
        let inside_word = text[..start].ends_with(char::is_alphanumeric);
        if start < done || inside_word {
            continue;
        }
        let end = text[start..]
            .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"'))
            .map_or(text.len(), |length| start + length);
        let address = without_punctuation(&text[start..end]);
        if address.len() <= scheme.len() {
            continue;
        }
        if start > done {
            spans.push(Span {
                text: text[done..start].into(),
                ..Span::default()
            });
        }
        spans.push(Span {
            text: address.into(),
            link: Some(address.into()),
            ..Span::default()
        });
        done = start + address.len();
    }
    if done < text.len() {
        spans.push(Span {
            text: text[done..].into(),
            ..Span::default()
        });
    }
    spans
}

/// Drops what closes the sentence around an address rather than the address.
fn without_punctuation(mut address: &str) -> &str {
    let surplus = |close: char, open: char| {
        let closed = address.matches(close).count();
        closed.saturating_sub(address.matches(open).count())
    };
    let mut parentheses = surplus(')', '(');
    let mut brackets = surplus(']', '[');
    while let Some(last) = address.chars().last() {
        match last {
            '.' | ',' | ';' | ':' | '!' | '?' | '\'' => {}
            ')' if parentheses > 0 => parentheses -= 1,
            ']' if brackets > 0 => brackets -= 1,
            _ => break,
        }
        address = &address[..address.len() - last.len_utf8()];
    }
    address
}

/// The line height that marks the glyphs of a link. Galleys keep no other trace
/// of where a glyph came from, and right-to-left text has more glyphs than
/// characters, so they cannot be counted. The difference is far below a pixel.
fn link_mark(index: usize) -> f32 {
    f32::from_bits(LINE_HEIGHT.to_bits() + 1 + index as u32)
}

/// Whether a link is Matrix's way of mentioning a person.
fn names_someone(address: &str) -> bool {
    address
        .strip_prefix("https://matrix.to/#/")
        .is_some_and(|to| to.starts_with('@') || to.starts_with("%40"))
}

fn layout(spans: &[Span], width: f32, colors: &theme::Palette) -> (LayoutJob, Vec<Arc<str>>) {
    let mut job = LayoutJob::default();
    job.wrap.max_width = width - 2.0 * PADDING.x;
    let mut links = Vec::new();
    for span in spans {
        let style = span.style;
        let font: FontId = if style.code {
            theme::monospace(TEXT_SIZE - 1.0)
        } else if style.bold {
            theme::semibold(TEXT_SIZE)
        } else {
            theme::regular(TEXT_SIZE)
        };
        // Someone named: highlighted, and not an address to open.
        if span.link.as_deref().is_some_and(names_someone) {
            let at = if span.text.starts_with('@') { "" } else { "@" };
            let format = TextFormat {
                line_height: Some(LINE_HEIGHT),
                italics: style.italic,
                background: colors.accent.gamma_multiply(0.18),
                ..TextFormat::simple(theme::semibold(TEXT_SIZE), colors.accent)
            };
            job.append(&format!("{at}{}", span.text), 0.0, format);
            continue;
        }
        let color = if span.link.is_some() {
            colors.accent
        } else {
            colors.text
        };
        let line = |on: bool| {
            if on {
                Stroke::new(1.0, color)
            } else {
                Stroke::NONE
            }
        };
        let mut line_height = LINE_HEIGHT;
        if let Some(address) = &span.link {
            line_height = link_mark(links.len());
            links.push(address.clone());
        }
        let format = TextFormat {
            line_height: Some(line_height),
            italics: style.italic,
            strikethrough: line(style.strikethrough),
            underline: line(span.link.is_some()),
            background: if style.code {
                colors.field
            } else {
                Color32::TRANSPARENT
            },
            ..TextFormat::simple(font, color)
        };
        job.append(&span.text, 0.0, format);
    }
    (job, links)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn links(text: &str) -> Vec<String> {
        let spans = linkified(text);
        let joined: String = spans.iter().map(|span| span.text.as_str()).collect();
        assert_eq!(joined, text);
        spans
            .into_iter()
            .filter_map(|span| span.link.map(|link| link.to_string()))
            .collect()
    }

    #[test]
    fn plain_web_addresses_are_links() {
        assert_eq!(
            links("See https://a.test/x, or (HTTP://b.test/w_(1)). Ok?"),
            ["https://a.test/x", "HTTP://b.test/w_(1)"]
        );
        assert_eq!(
            links("https://a.test/?q=http://c.test"),
            ["https://a.test/?q=http://c.test"]
        );
        for text in [
            "no address",
            "http://",
            "xhttps://a.test",
            "ftp://a.test",
            "javascript:x",
        ] {
            assert!(links(text).is_empty(), "{text}");
        }
    }

    #[test]
    fn hostile_punctuation_takes_linear_time() {
        let started = std::time::Instant::now();
        assert_eq!(
            links(&format!("http://a.test{}", ")".repeat(60_000))),
            ["http://a.test"]
        );
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
    }

    #[test]
    fn links_are_found_exactly_where_they_are_drawn() {
        let ctx = eframe::egui::Context::default();
        theme::install(&ctx);
        for before in ["Plain ", "é 😀 ", "שלום ", "مرحبا ", "नमस्ते "] {
            let text = format!("{before}http://a.test middle http://b.test after");
            let mut hit = [String::new(), String::new()];
            let mut output = ctx.run_ui(Default::default(), |ui| {
                hit = Default::default();
                let (job, links) = layout(&linkified(&text), 200.0, &theme::DARK);
                let galley = ui.painter().layout_job(job);
                assert!(galley.rows.len() > 1);
                for row in &galley.rows {
                    // Glyphs without a width cannot be pointed at.
                    for glyph in row.glyphs.iter().filter(|glyph| glyph.advance_width > 0.0) {
                        let center = pos2(
                            row.pos.x + glyph.pos.x + glyph.advance_width / 2.0,
                            row.rect().center().y,
                        );
                        if let Some(link) = link_at(&galley, &links, center) {
                            hit[usize::from(**link == *"http://b.test")].push(glyph.chr);
                        }
                    }
                }
            });
            output.textures_delta.clear();
            assert_eq!(hit, ["http://a.test", "http://b.test"], "{before}");
        }
    }
}

#[cfg(test)]
mod reaction_tests {
    use super::*;

    fn by(sender: &str, emoji: &str) -> Reaction {
        Reaction {
            ids: Vec::new(),
            sender: unichat_core::ContactId::new(sender),
            sender_name: sender.into(),
            outgoing: false,
            emoji: emoji.into(),
        }
    }

    #[test]
    fn the_count_shows_only_from_two_reactions() {
        assert_eq!(pill_content(&[by("Ada", "🎉")]), (vec!["🎉"], None));
        let two = [by("Ada", "🎉"), by("Bo", "🎉")];
        assert_eq!(pill_content(&two), (vec!["🎉"], Some(2)));
    }

    #[test]
    fn a_mention_is_highlighted_by_name_and_is_not_a_link() {
        let spans = [Span {
            text: "Ana Example".into(),
            link: Some("https://matrix.to/#/@ana:synthetic.test".into()),
            ..Span::default()
        }];
        let (job, links) = layout(&spans, 200.0, &theme::DARK);
        assert_eq!(job.text, "@Ana Example");
        assert_ne!(job.sections[0].format.background, Color32::TRANSPARENT);
        assert!(links.is_empty());
    }
}
