//! The player a message shows in place of a card: play and pause, the progress,
//! which can be dragged, and the speed. The button that downloads is the
//! bubble's.

use std::time::Duration;

use eframe::egui::{
    Align2, CornerRadius, CursorIcon, EventFilter, Key, Rect, Response, Role, Sense, Stroke,
    StrokeKind, Ui, Vec2, WidgetInfo, pos2,
    text::{LayoutJob, TextWrapping},
    vec2,
};
use unichat_audio::Speed;
use unichat_core::{Attachment, AttachmentKind, Message};
use unichat_store::safe_name;

use super::{Ask, Player, Status};
use crate::{icons, save, theme};

/// How far an arrow key moves.
const STEP: Duration = Duration::from_secs(5);

/// The widgets of one player, sensed before they are painted.
pub(crate) struct Sensed {
    play: Response,
    bar: Response,
    speed: Response,
    status: Status,
}

fn clock(time: Duration) -> String {
    let seconds = time.as_secs();
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

const fn speed_name(speed: Speed) -> &'static str {
    match speed {
        Speed::Normal => "1x",
        Speed::Faster => "1.5x",
        Speed::Double => "2x",
    }
}

/// How long it lasts, as the message says before it is read.
fn announced(attachment: &Attachment) -> Option<Duration> {
    match attachment.kind {
        AttachmentKind::Voice(seconds) => Some(Duration::from_secs(seconds.into())),
        _ => None,
    }
}

fn what(attachment: &Attachment) -> String {
    match attachment.kind {
        AttachmentKind::Voice(_) => "voice message".into(),
        _ => format!("audio {}", safe_name(&attachment.file_name)),
    }
}

fn areas(area: Rect) -> (Rect, Rect, Rect) {
    let play = Rect::from_center_size(pos2(area.left() + 22.0, area.center().y), Vec2::splat(32.0));
    let speed =
        Rect::from_center_size(pos2(area.right() - 56.0, area.center().y), vec2(34.0, 22.0));
    let bar = Rect::from_min_max(
        pos2(area.left() + 46.0, area.center().y - 17.0),
        pos2(speed.left() - 8.0, area.center().y + 1.0),
    );
    (play, bar, speed)
}

/// Where the pointer is along the bar, from 0 to 1.
fn part(bar: Rect, response: &Response) -> Option<f32> {
    let at = response.interact_pointer_pos()?;
    Some(((at.x - bar.left()) / bar.width().max(1.0)).clamp(0.0, 1.0))
}

/// Takes the clicks of a player in `area`, and says what they ask for.
pub(crate) fn sense(
    ui: &Ui,
    message: &Message,
    attachment: &Attachment,
    area: Rect,
    detail: &str,
    player: &Player,
    saving: Option<save::Status>,
) -> (Sensed, Option<Ask>) {
    let status = player.status(&attachment.id);
    let id = ui
        .scope_id()
        .with(("audio", message.id.as_str(), attachment.id.as_str()));
    let (play_at, bar_at, speed_at) = areas(area);
    let what = what(attachment);

    // Where it is, and how long it is, as far as either is known.
    let (position, duration) = match status {
        Status::Ready {
            position, duration, ..
        } => (position, Some(duration)),
        _ => (Duration::ZERO, announced(attachment)),
    };

    let play = ui
        .interact(play_at, id.with("play"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    // Only a voice note says how long it is before it is read.
    let length = duration.filter(|_| announced(attachment).is_some());
    let mut name = match status {
        Status::Loading => format!("Loading {what}"),
        Status::Ready { playing: true, .. } => format!("Pause {what}"),
        _ => match length {
            Some(length) => format!("Play {what}, {}", clock(length)),
            None => format!("Play {what}, {detail}"),
        },
    };
    if status == Status::Failed {
        name.push_str(", could not be played");
    }
    name.push_str(match saving {
        None => "",
        Some(save::Status::Downloading) => ", downloading",
        Some(save::Status::Failed) => ", download failed",
    });
    play.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));

    let bar = ui
        .interact(bar_at, id.with("position"), Sense::click_and_drag())
        .on_hover_cursor(CursorIcon::PointingHand);
    let name = match duration {
        Some(duration) => format!(
            "Position in {what}, {} of {}",
            clock(position),
            clock(duration)
        ),
        None => format!("Position in {what}"),
    };
    bar.widget_info(|| WidgetInfo::labeled(Role::Slider, true, &name));

    let speed = ui
        .interact(speed_at, id.with("speed"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("Playback speed");
    let name = format!("Playback speed {}", speed_name(player.speed()));
    speed.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));

    let mut ask = None;
    if play.clicked() {
        ask = Some(Ask::Toggle);
    }
    if (bar.clicked() || bar.drag_stopped())
        && let Some(part) = part(bar_at, &bar)
    {
        ask = Some(Ask::Seek(part));
    }
    if bar.has_focus() {
        // The arrows move the position, not the focus.
        ui.memory_mut(|memory| {
            let arrows = EventFilter {
                horizontal_arrows: true,
                ..Default::default()
            };
            memory.set_focus_lock_filter(bar.id, arrows);
        });
        if let Some(duration) = duration.filter(|d| !d.is_zero()) {
            let (back, on) = ui.input(|input| {
                (
                    input.key_pressed(Key::ArrowLeft),
                    input.key_pressed(Key::ArrowRight),
                )
            });
            let to = if back {
                Some(position.saturating_sub(STEP))
            } else {
                on.then(|| (position + STEP).min(duration))
            };
            if let Some(to) = to {
                ask = Some(Ask::Seek(to.as_secs_f32() / duration.as_secs_f32()));
            }
        }
    }
    if speed.clicked() {
        ask = Some(Ask::Speed);
    }
    let sensed = Sensed {
        play,
        bar,
        speed,
        status,
    };
    (sensed, ask)
}

fn focus_ring(ui: &Ui, response: &Response, radius: u8) {
    let colors = theme::colors(ui.visuals());
    if response.has_focus() {
        let stroke = Stroke::new(1.5, colors.accent);
        let radius = CornerRadius::same(radius);
        ui.painter()
            .rect_stroke(response.rect, radius, stroke, StrokeKind::Outside);
    }
}

pub(crate) fn paint(
    ui: &Ui,
    attachment: &Attachment,
    area: Rect,
    sensed: &Sensed,
    player: &Player,
    saving: Option<save::Status>,
) {
    let colors = theme::colors(ui.visuals());
    let painter = ui.painter().with_clip_rect(area.intersect(ui.clip_rect()));
    let radius = CornerRadius::same(theme::CARD_RADIUS);
    painter.rect_filled(area, radius, colors.content);

    // Play or pause.
    let center = sensed.play.rect.center();
    painter.circle_filled(center, sensed.play.rect.width() / 2.0, colors.accent);
    let icon = match sensed.status {
        Status::Ready { playing: true, .. } => icons::PAUSE,
        _ => icons::PLAY,
    };
    let area = Rect::from_center_size(center, Vec2::splat(20.0));
    icons::paint(&painter, area, icon, colors.on_accent);
    focus_ring(ui, &sensed.play, 16);

    // The progress, following the pointer while it is dragged.
    let bar = sensed.bar.rect;
    let held = sensed.bar.is_pointer_button_down_on();
    let done = match part(bar, &sensed.bar).filter(|_| held) {
        Some(part) => part,
        None => match sensed.status {
            Status::Ready {
                position, duration, ..
            } if !duration.is_zero() => position.as_secs_f32() / duration.as_secs_f32(),
            _ => 0.0,
        },
    };
    let knob = pos2(bar.left() + bar.width() * done, bar.center().y);
    let track = [bar.left_center(), bar.right_center()];
    painter.line_segment(track, Stroke::new(3.0, colors.outline));
    painter.line_segment([bar.left_center(), knob], Stroke::new(3.0, colors.accent));
    painter.circle_filled(knob, 5.0, colors.accent);
    focus_ring(ui, &sensed.bar, theme::QUOTE_RADIUS);

    // What is said under it.
    let said = match (saving, sensed.status) {
        (Some(save::Status::Downloading), _) => "Downloading…".into(),
        (Some(save::Status::Failed), _) => "Download failed".into(),
        (None, Status::Failed) => "Can't play this audio".into(),
        (None, Status::Loading) => "Loading…".into(),
        (
            None,
            Status::Ready {
                position, duration, ..
            },
        ) => format!("{} / {}", clock(position), clock(duration)),
        (None, Status::Idle) => {
            announced(attachment).map_or_else(|| safe_name(&attachment.file_name), clock)
        }
    };
    let color = match sensed.status {
        Status::Failed => colors.warning,
        _ => colors.muted_text,
    };
    let mut job = LayoutJob::simple_singleline(said, theme::regular(12.0), color);
    job.wrap = TextWrapping::truncate_at_width(bar.width());
    let said = painter.layout_job(job);
    painter.galley(pos2(bar.left(), bar.bottom() + 2.0), said, color);

    // The speed.
    let chip = sensed.speed.rect;
    let fill = match sensed.speed.hovered() {
        true => colors.control_hovered,
        false => colors.field,
    };
    painter.rect_filled(chip, CornerRadius::same(theme::CHIP_RADIUS), fill);
    painter.text(
        chip.center(),
        Align2::CENTER_CENTER,
        speed_name(player.speed()),
        theme::semibold(12.0),
        colors.text,
    );
    focus_ring(ui, &sensed.speed, theme::CHIP_RADIUS);
}
