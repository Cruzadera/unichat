//! A video played in a viewer over the window. The system's ffmpeg reads it, in
//! processes of their own, from the file kept with its message.

use std::{
    path::PathBuf,
    sync::{
        Arc,
        mpsc::{Receiver, TryRecvError, channel},
    },
    thread,
    time::Duration,
};

use eframe::egui::{
    Align, Button, Color32, ColorImage, Context, Frame, Id, Key, Label, Layout, Modal, Modifiers,
    Pos2, Rect, Response, RichText, Role, Sense, Slider, TextureHandle, TextureOptions, Theme, Ui,
    UiBuilder, Vec2, ViewportCommand, WidgetInfo, pos2, vec2,
};
use unichat_audio::{Output, System};
use unichat_core::{Attachment, AttachmentId, AttachmentKind, ConversationId, Message, MessageId};
use unichat_store::{Downloads, safe_name};
use unichat_video::{FRAME, Playback, ProbeError, Programs, Source, State, Volume};

use crate::{
    files, icons,
    save::{self, Saves},
    theme,
};

/// How far an arrow key moves in the video.
const STEP: Duration = Duration::from_secs(5);
/// How far an arrow key moves the volume.
const LOUDER: f32 = 0.1;
/// Left of the backdrop around the viewer, to click outside it.
const MARGIN: f32 = 32.0;
/// The room of the controls under the picture.
const CONTROLS: f32 = 72.0;

/// Whether an attachment is played here. Only what is really a video: a name can
/// claim one and end otherwise.
pub(crate) fn is_played(attachment: &Attachment) -> bool {
    attachment.kind == AttachmentKind::Video && files::is_video(&attachment.file_name)
}

/// Why there is no video to watch.
#[derive(Clone, Copy)]
enum Problem {
    NotLoaded,
    NoFfmpeg,
    CannotPlay,
}

impl Problem {
    const fn said(self) -> &'static str {
        match self {
            Self::NotLoaded => "This video could not be loaded.",
            Self::NoFfmpeg => "Install ffmpeg to play videos.",
            Self::CannotPlay => "This video can't be played here.",
        }
    }
}

struct Ready {
    source: Source,
    /// Running while it plays, and to read the picture of a position.
    playback: Option<Playback>,
    playing: bool,
    /// Where it is while not playing.
    at: Duration,
    /// Where the position is being dragged to, in seconds.
    held: Option<f32>,
    texture: Option<TextureHandle>,
    silent: bool,
}

impl Ready {
    fn position(&self) -> Duration {
        match &self.playback {
            Some(playback) if self.playing => playback.position(),
            _ => self.at,
        }
    }
}

enum Stage {
    Fetching,
    /// Being kept and probed.
    Preparing(Receiver<Result<Source, Problem>>),
    Ready(Box<Ready>),
    Failed(Problem),
}

struct Shown {
    message: Message,
    attachment: AttachmentId,
    name: String,
    /// What was downloaded, so that saving it does not download it again.
    bytes: Option<Arc<[u8]>>,
    stage: Stage,
    /// The keyboard has yet to be brought to the viewer.
    focus: bool,
}

pub(crate) struct Videos {
    pub(crate) programs: Programs,
    pub(crate) output: Arc<dyn Output>,
    volume: Volume,
    shown: Option<Shown>,
    /// Set while the viewer fills the screen: whether the window already did.
    full: Option<bool>,
}

impl Default for Videos {
    fn default() -> Self {
        Self {
            programs: Programs::default(),
            output: Arc::new(System::default()),
            volume: Volume::default(),
            shown: None,
            full: None,
        }
    }
}

/// Keeps the file if it has to be, and reads what it is, away from the window.
fn prepare(
    ctx: &Context,
    programs: &Programs,
    file: impl FnOnce() -> Option<PathBuf> + Send + 'static,
) -> Stage {
    let (reporter, prepared) = channel();
    let (ctx, programs) = (ctx.clone(), programs.clone());
    thread::spawn(move || {
        let source = file().ok_or(Problem::NotLoaded).and_then(|path| {
            let info = programs.probe(&path).map_err(|error| match error {
                ProbeError::Missing => Problem::NoFfmpeg,
                ProbeError::Unreadable => Problem::CannotPlay,
            })?;
            Ok(Source {
                programs,
                path,
                info,
            })
        });
        if reporter.send(source).is_ok() {
            ctx.request_repaint();
        }
    });
    Stage::Preparing(prepared)
}

impl Videos {
    /// Opens the viewer; `true` when the bytes have to be downloaded first.
    pub(crate) fn open(
        &mut self,
        ctx: &Context,
        message: &Message,
        attachment: &Attachment,
        store: Option<&Downloads>,
    ) -> bool {
        let name = &attachment.file_name;
        let kept = store.and_then(|store| store.find(&message.conversation_id, &message.id, name));
        let stage = match (store, kept) {
            (None, _) => Stage::Failed(Problem::NotLoaded),
            (_, Some(path)) => prepare(ctx, &self.programs, move || Some(path)),
            (_, None) => Stage::Fetching,
        };
        let fetch = matches!(stage, Stage::Fetching);
        self.shown = Some(Shown {
            message: message.clone(),
            attachment: attachment.id.clone(),
            name: safe_name(name),
            bytes: None,
            stage,
            focus: true,
        });
        fetch
    }

    /// Keeps and reads what was asked for; other bytes are not for here.
    pub(crate) fn loaded(
        &mut self,
        ctx: &Context,
        id: &AttachmentId,
        bytes: &Arc<[u8]>,
        store: Option<&Downloads>,
    ) {
        let programs = &self.programs;
        let Some(shown) = self.shown.as_mut().filter(|s| s.attachment == *id) else {
            return;
        };
        let (Stage::Fetching, Some(store)) = (&shown.stage, store.cloned()) else {
            return;
        };
        shown.bytes = Some(bytes.clone());
        let bytes = bytes.clone();
        let (conversation, message) = (
            shown.message.conversation_id.clone(),
            shown.message.id.clone(),
        );
        let name = shown.name.clone();
        shown.stage = prepare(ctx, programs, move || {
            store
                .write(&conversation, &message, &name, &bytes)
                .ok()
                .flatten()
        });
    }

    /// The bytes could not be brought.
    pub(crate) fn failed(&mut self, id: &AttachmentId) {
        if let Some(shown) = self.shown.as_mut().filter(|s| s.attachment == *id)
            && matches!(shown.stage, Stage::Fetching)
        {
            shown.stage = Stage::Failed(Problem::NotLoaded);
        }
    }

    pub(crate) fn is_open(&self) -> bool {
        self.shown.is_some()
    }

    pub(crate) fn conversation(&self) -> Option<&ConversationId> {
        let shown = self.shown.as_ref()?;
        Some(&shown.message.conversation_id)
    }

    /// Stops it; the next `show` gives the screen back.
    pub(crate) fn close(&mut self) {
        self.shown = None;
    }

    /// Closes the video of a deleted message.
    pub(crate) fn forget(&mut self, conversation: &ConversationId, message: &MessageId) {
        let deleted =
            |s: &Shown| s.message.conversation_id == *conversation && s.message.id == *message;
        if self.shown.as_ref().is_some_and(deleted) {
            self.close();
        }
    }

    #[cfg(test)]
    pub(crate) fn volume(&self) -> f32 {
        self.volume.get()
    }

    #[cfg(test)]
    pub(crate) fn forget_length(&mut self) {
        if let Some(Stage::Ready(ready)) = self.shown.as_mut().map(|shown| &mut shown.stage) {
            ready.source.info.duration = Duration::ZERO;
        }
    }

    /// Draws the viewer over everything else; call it after the rest.
    pub(crate) fn show(&mut self, ctx: &Context, saves: &mut Saves) {
        if self.shown.is_none() {
            self.leave_full_screen(ctx);
            return;
        }
        self.advance(ctx);
        let asked = self.keys(ctx);
        let Some(shown) = &mut self.shown else {
            return;
        };
        let full = self.full.is_some();
        let margin = if full { 0.0 } else { MARGIN };
        let room = ctx.content_rect().size() - Vec2::splat(2.0 * margin);
        let volume = &self.volume;
        let mut pressed = asked;
        let backdrop = if full { 255 } else { 230 };
        let modal = Modal::new(Id::unique("video"))
            .frame(Frame::new())
            .backdrop_color(Color32::from_black_alpha(backdrop))
            .show(ctx, |ui| {
                // The video is on black in either theme.
                ui.set_style(ctx.style_of(Theme::Dark));
                // Takes the clicks that nothing inside does.
                ui.scope_builder(UiBuilder::new().sense(Sense::CLICK), |ui| {
                    ui.set_min_size(room);
                    ui.set_max_size(room);
                    let whole = ui.max_rect();
                    shown.bar(ui, saves, &mut pressed);
                    let mut middle = ui.available_rect_before_wrap();
                    middle.max.y = (whole.bottom() - CONTROLS).max(middle.top());
                    shown.picture(ui, middle, &mut pressed);
                    let under = Rect::from_min_max(pos2(whole.left(), middle.bottom()), whole.max);
                    ui.scope_builder(UiBuilder::new().max_rect(under), |ui| {
                        shown.controls(ui, volume, full, &mut pressed);
                    });
                });
            });
        let mut close = modal.should_close();
        for ask in pressed {
            match ask {
                Ask::Close => close = true,
                Ask::FullScreen => self.toggle_full_screen(ctx),
                Ask::Louder(by) => self.volume.set(self.volume.get() + by),
                Ask::Save => {
                    if let Some(s) = &self.shown {
                        let bytes = s.bytes.clone();
                        saves.ask(ctx, &s.message, &s.attachment, &s.name, bytes);
                    }
                }
                Ask::Toggle => self.toggle(ctx),
                Ask::Seek(to) => self.seek(ctx, to),
            }
        }
        if close {
            self.close();
            self.leave_full_screen(ctx);
            ctx.request_repaint();
        }
    }

    /// Takes in what was read: the file, then its pictures.
    fn advance(&mut self, ctx: &Context) {
        let Some(shown) = &mut self.shown else {
            return;
        };
        if let Stage::Preparing(prepared) = &shown.stage {
            match prepared.try_recv() {
                Ok(Ok(source)) => {
                    let playback = play(ctx, &source, Duration::ZERO, &self.volume, &self.output);
                    shown.stage = Stage::Ready(Box::new(Ready {
                        source,
                        playback: Some(playback),
                        playing: true,
                        at: Duration::ZERO,
                        held: None,
                        texture: None,
                        silent: false,
                    }));
                    shown.focus = true;
                }
                Ok(Err(problem)) => shown.stage = Stage::Failed(problem),
                Err(TryRecvError::Disconnected) => {
                    shown.stage = Stage::Failed(Problem::CannotPlay);
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        let Stage::Ready(ready) = &mut shown.stage else {
            return;
        };
        let Some(playback) = &mut ready.playback else {
            return;
        };
        if let Some(frame) = playback.poll() {
            let size = [frame.width, frame.height];
            let picture = ColorImage::from_rgb(size, &frame.rgb);
            match &mut ready.texture {
                Some(texture) => texture.set(picture, TextureOptions::LINEAR),
                None => {
                    let texture = ctx.load_texture("video", picture, TextureOptions::LINEAR);
                    ready.texture = Some(texture);
                }
            }
        }
        ready.silent |= playback.silent();
        match playback.state() {
            State::Failed => shown.stage = Stage::Failed(Problem::CannotPlay),
            State::Ended => {
                if ready.playing {
                    // Zero for a length nobody knows: played again from the start.
                    ready.at = ready.source.info.duration;
                    ready.playing = false;
                }
                ready.playback = None;
                ctx.request_repaint();
            }
            State::Loading | State::Playing => ctx.request_repaint_after(FRAME),
        }
    }

    /// What the keyboard asks, taken before any widget sees it.
    fn keys(&self, ctx: &Context) -> Vec<Ask> {
        let pressed = |key| ctx.input_mut(|input| input.consume_key(Modifiers::NONE, key));
        let mut asked = Vec::new();
        // Escape first gives the screen back, then closes.
        if self.full.is_some() && pressed(Key::Escape) {
            asked.push(Ask::FullScreen);
        }
        let Some(Stage::Ready(ready)) = self.shown.as_ref().map(|shown| &shown.stage) else {
            return asked;
        };
        if pressed(Key::Space) {
            asked.push(Ask::Toggle);
        }
        if pressed(Key::ArrowLeft) {
            asked.push(Ask::Seek(ready.position().saturating_sub(STEP)));
        }
        if pressed(Key::ArrowRight) {
            asked.push(Ask::Seek(ready.position() + STEP));
        }
        if pressed(Key::ArrowUp) {
            asked.push(Ask::Louder(LOUDER));
        }
        if pressed(Key::ArrowDown) {
            asked.push(Ask::Louder(-LOUDER));
        }
        if pressed(Key::F) {
            asked.push(Ask::FullScreen);
        }
        asked
    }

    fn toggle(&mut self, ctx: &Context) {
        let Some(Stage::Ready(ready)) = self.shown.as_mut().map(|shown| &mut shown.stage) else {
            return;
        };
        if ready.playing {
            ready.at = ready.position();
            ready.playing = false;
            // Without a picture yet, one is read to have something to show.
            ready.playback = ready
                .texture
                .is_none()
                .then(|| still(ctx, &ready.source, ready.at));
        } else {
            // At the end: from the start, not nothing.
            let duration = ready.source.info.duration;
            if !duration.is_zero() && ready.at + FRAME >= duration {
                ready.at = Duration::ZERO;
            }
            let playback = play(ctx, &ready.source, ready.at, &self.volume, &self.output);
            ready.playback = Some(playback);
            ready.playing = true;
        }
        ctx.request_repaint();
    }

    fn seek(&mut self, ctx: &Context, to: Duration) {
        let Some(Stage::Ready(ready)) = self.shown.as_mut().map(|shown| &mut shown.stage) else {
            return;
        };
        let duration = ready.source.info.duration;
        if duration.is_zero() {
            return;
        }
        ready.at = to.min(duration);
        ready.playback = Some(if ready.playing {
            play(ctx, &ready.source, ready.at, &self.volume, &self.output)
        } else {
            still(ctx, &ready.source, ready.at)
        });
        ctx.request_repaint();
    }

    fn toggle_full_screen(&mut self, ctx: &Context) {
        if self.full.is_some() {
            self.leave_full_screen(ctx);
        } else {
            let was = ctx.input(|input| input.viewport().fullscreen == Some(true));
            self.full = Some(was);
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(true));
        }
        ctx.request_repaint();
    }

    fn leave_full_screen(&mut self, ctx: &Context) {
        if let Some(was) = self.full.take() {
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(was));
        }
    }
}

fn play(
    ctx: &Context,
    source: &Source,
    from: Duration,
    volume: &Volume,
    output: &Arc<dyn Output>,
) -> Playback {
    let ctx = ctx.clone();
    Playback::play(source, from, volume.clone(), output.clone(), move || {
        ctx.request_repaint();
    })
}

/// Reads the picture of a position, to show it while paused.
fn still(ctx: &Context, source: &Source, at: Duration) -> Playback {
    let ctx = ctx.clone();
    Playback::still(source, at, move || ctx.request_repaint())
}

/// What is asked of the viewer.
enum Ask {
    Close,
    Save,
    Toggle,
    Seek(Duration),
    Louder(f32),
    FullScreen,
}

fn clock(time: Duration) -> String {
    let seconds = time.as_secs();
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// Gives a slider the name it is known by.
fn named(slider: &Response, value: f32, name: &str) {
    slider.widget_info(|| WidgetInfo::slider(true, f64::from(value), name));
}

impl Shown {
    fn bar(&mut self, ui: &mut Ui, saves: &Saves, pressed: &mut Vec<Ask>) {
        let colors = theme::colors(ui.visuals());
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            let button = ui.button("Close");
            if self.focus && !matches!(self.stage, Stage::Ready(_)) {
                self.focus = false;
                button.request_focus();
            }
            if button.clicked() {
                pressed.push(Ask::Close);
            }
            let free = !saves.busy(&self.attachment);
            if ui.add_enabled(free, Button::new("Download")).clicked() {
                pressed.push(Ask::Save);
            }
            if saves.status(&self.attachment) == Some(save::Status::Failed) {
                let text = RichText::new("Could not save the file.").color(colors.warning);
                ui.label(text);
            }
            ui.add(Label::new(RichText::new(&self.name).color(colors.text)).truncate());
        });
    }

    /// The picture as large as it fits, or what there is instead of it.
    fn picture(&self, ui: &mut Ui, area: Rect, pressed: &mut Vec<Ask>) {
        let colors = theme::colors(ui.visuals());
        let note = match &self.stage {
            Stage::Fetching | Stage::Preparing(_) => "Loading video…",
            Stage::Failed(problem) => problem.said(),
            Stage::Ready(ready) => match &ready.texture {
                None => "Loading video…",
                Some(texture) => {
                    let size = texture.resolution_vec2();
                    let scale = (area.width() / size.x).min(area.height() / size.y);
                    let fitted = Rect::from_center_size(area.center(), size * scale);
                    // A click on it plays or pauses.
                    let response = ui.allocate_rect(fitted, Sense::CLICK);
                    let name = format!("Video {}", self.name);
                    response.widget_info(|| WidgetInfo::labeled(Role::Image, true, &name));
                    if response.clicked() {
                        pressed.push(Ask::Toggle);
                    }
                    let whole = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
                    ui.painter()
                        .image(texture.id(), fitted, whole, Color32::WHITE);
                    return;
                }
            },
        };
        let line = Rect::from_center_size(area.center(), vec2(area.width(), 20.0));
        ui.put(line, Label::new(RichText::new(note).color(colors.text)));
    }

    /// The progress, and under it play, the time, the volume and full screen.
    fn controls(&mut self, ui: &mut Ui, volume: &Volume, full: bool, pressed: &mut Vec<Ask>) {
        let colors = theme::colors(ui.visuals());
        let Stage::Ready(ready) = &mut self.stage else {
            return;
        };
        let (position, duration) = (ready.position(), ready.source.info.duration);
        let mut seconds = ready.held.unwrap_or(position.as_secs_f32());
        ui.add_space(8.0);
        ui.spacing_mut().slider_width = ui.available_width() - 16.0;
        let known = !duration.is_zero();
        let slider = Slider::new(&mut seconds, 0.0..=duration.as_secs_f32().max(0.001))
            .show_value(false)
            .trailing_fill(true);
        let slider = ui.add_enabled(known, slider);
        let name = format!("Position, {} of {}", clock(position), clock(duration));
        named(&slider, seconds, &name);
        if slider.dragged() {
            ready.held = Some(seconds);
        } else if slider.drag_stopped() || slider.changed() {
            ready.held = None;
            pressed.push(Ask::Seek(Duration::from_secs_f32(seconds.max(0.0))));
        }
        ui.horizontal(|ui| {
            let (icon, name) = match ready.playing {
                true => (icons::PAUSE, "Pause video"),
                false => (icons::PLAY, "Play video"),
            };
            let button = icons::button(ui, icon, name, 34.0);
            if std::mem::take(&mut self.focus) {
                button.request_focus();
            }
            if button.clicked() {
                pressed.push(Ask::Toggle);
            }
            let time = format!("{} / {}", clock(position), clock(duration));
            ui.label(RichText::new(time).color(colors.text));
            if ready.silent {
                let text = "No sound: it could not be played.";
                ui.label(RichText::new(text).color(colors.warning));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (icon, name) = match full {
                    true => (icons::LEAVE_FULL_SCREEN, "Leave full screen"),
                    false => (icons::FULL_SCREEN, "Full screen"),
                };
                if icons::button(ui, icon, name, 34.0).clicked() {
                    pressed.push(Ask::FullScreen);
                }
                if ready.source.info.sound {
                    ui.spacing_mut().slider_width = 100.0;
                    let mut loud = volume.get();
                    let slider = Slider::new(&mut loud, 0.0..=1.0)
                        .show_value(false)
                        .trailing_fill(true);
                    let slider = ui.add(slider);
                    named(&slider, loud, "Volume");
                    if slider.changed() {
                        volume.set(loud);
                    }
                    ui.label(RichText::new("Volume").color(colors.muted_text));
                }
            });
        });
    }
}
