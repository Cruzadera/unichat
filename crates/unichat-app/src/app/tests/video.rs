//! Videos, played in a viewer over the window.

use std::{process::Command, thread, time::Instant};

use eframe::egui::Key;

use super::{audio::Speaker, *};

/// `seconds` of a test pattern with a tone, as an MP4 file.
fn clip(seconds: u32) -> Arc<[u8]> {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("clip.mp4");
    let pattern = format!("testsrc=size=160x120:rate=10:duration={seconds}");
    let tone = format!("sine=duration={seconds}");
    let mut command = Command::new("ffmpeg");
    command.args(["-v", "error", "-f", "lavfi", "-i", &pattern]);
    command.args(["-f", "lavfi", "-i", &tone, "-c:v", "mpeg4", "-c:a", "aac"]);
    assert!(command.arg(&path).status().unwrap().success());
    std::fs::read(path).unwrap().into()
}

struct Shown {
    window: Window,
    backend: Scripted,
    speaker: Speaker,
    opened: Opened,
    /// The names a save dialog was opened for.
    asked: Arc<Mutex<Vec<String>>>,
    directory: tempfile::TempDir,
}

/// A conversation with a video that has a still picture, and one without.
fn with_videos() -> Shown {
    let directory = tempfile::tempdir().unwrap();
    let (mut window, backend) = scripted();
    let (speaker, opened) = (Speaker::default(), Opened::default());
    let asked = Arc::new(Mutex::new(Vec::new()));
    let (names, target) = (asked.clone(), directory.path().join("saved.mp4"));
    let app = window.state_mut();
    app.files.store = Some(unichat_store::Downloads::new(
        directory.path().join("files"),
    ));
    app.files.opener = Arc::new(opened.clone());
    app.saves.saver = Arc::new(move |name, _| {
        names.lock().unwrap().push(name.to_owned());
        Some(target.clone())
    });
    app.video.output = Arc::new(speaker.clone());
    app.player.output = Arc::new(speaker.clone());
    open(&mut window, MARIA);
    let mut history = messages("1", 1..4);
    history[0].attachments = vec![file("clip", AttachmentKind::Video, "a.mp4", Some("still"))];
    history[1].attachments = vec![file("bare", AttachmentKind::Video, "b.mp4", None)];
    history[2].attachments = vec![file("song", AttachmentKind::Audio, "song.mp3", None)];
    window.set_size(eframe::egui::vec2(900.0, 900.0));
    window.run();
    backend.answer(&mut window, "1", None, history, None);
    Shown {
        window,
        backend,
        speaker,
        opened,
        asked,
        directory,
    }
}

const STILL: &str = "Play video: a.mp4";
const CARD: &str = "Play video b.mp4, Video · 2 KB";

impl Shown {
    fn click(&mut self, label: &str) {
        self.window.get_by_label(label).click();
        self.window.step();
        self.window.step();
    }

    fn press(&mut self, key: Key) {
        self.window.key_press(key);
        self.window.step();
        self.window.step();
    }

    fn loaded(&mut self, attachment: &str, bytes: Arc<[u8]>) {
        let loaded = DomainEvent::MediaLoaded {
            attachment: AttachmentId::new(attachment),
            bytes,
        };
        self.backend
            .sink
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .emit(loaded);
        self.window.step();
    }

    /// Steps until `label` is in the window.
    fn wait(&mut self, label: &str) {
        let started = Instant::now();
        while self.window.query_by_label(label).is_none() {
            assert!(started.elapsed().as_secs() < 20, "no {label:?}");
            thread::sleep(std::time::Duration::from_millis(5));
            self.window.step();
        }
    }

    fn has(&self, label: &str) -> bool {
        self.window.query_by_label(label).is_some()
    }

    fn asked_for(&self, attachment: &str) -> bool {
        format!("{:?}", self.backend.requests()).contains(attachment)
    }

    /// Opens the video with a still and gives it `seconds` of video.
    fn watching(seconds: u32) -> Self {
        let mut shown = with_videos();
        shown.click(STILL);
        shown.loaded("clip", clip(seconds));
        shown.wait("Video a.mp4");
        shown
    }
}

#[test]
fn a_video_plays_in_the_window_without_the_desktop_or_a_save_dialog() {
    let mut shown = with_videos();
    assert!(!shown.asked_for("clip"));
    shown.click(STILL);
    assert!(shown.asked_for("clip"));
    assert!(shown.has("Loading video…"));
    shown.loaded("clip", clip(30));
    shown.wait("Video a.mp4");
    shown.wait("Position, 0:01 of 0:30");
    assert!(shown.has("Pause video"));
    assert_eq!(shown.speaker.opened(), 1);
    assert!(shown.opened.0.lock().unwrap().is_empty());
    assert!(shown.asked.lock().unwrap().is_empty());

    shown.click("Close");
    assert!(!shown.has("Video a.mp4"));
    let started = Instant::now();
    while !shown.speaker.closed(0) {
        assert!(started.elapsed().as_secs() < 20);
    }
    // Kept with its message: opened again without downloading it.
    let before = shown.backend.requests().len();
    shown.click(STILL);
    shown.wait("Video a.mp4");
    assert_eq!(shown.backend.requests().len(), before);
}

#[test]
fn it_is_paused_sought_and_heard_as_asked() {
    let mut shown = Shown::watching(30);
    shown.press(Key::Space);
    assert!(shown.has("Play video"));
    shown.press(Key::ArrowRight);
    shown.press(Key::ArrowRight);
    shown.wait("Position, 0:10 of 0:30");
    shown.press(Key::ArrowLeft);
    shown.wait("Position, 0:05 of 0:30");
    assert!(shown.has("Play video"), "seeking does not start it");
    shown.click("Play video");
    shown.wait("Position, 0:06 of 0:30");
    assert!(shown.has("Pause video"));
    shown.click("Pause video");
    assert!(shown.has("Play video"));

    assert_eq!(shown.window.state().video.volume(), 1.0);
    shown.press(Key::ArrowDown);
    assert!((shown.window.state().video.volume() - 0.9).abs() < 0.001);
    shown.press(Key::ArrowUp);
    shown.press(Key::ArrowUp);
    assert_eq!(shown.window.state().video.volume(), 1.0);
    let slider = eframe::egui::accesskit::Role::Slider;
    shown.window.get_by_role_and_label(slider, "Volume");
}

#[test]
fn it_fills_the_screen_and_escape_leaves_that_before_the_video() {
    let mut shown = Shown::watching(30);
    shown.click("Full screen");
    assert!(shown.has("Leave full screen"));
    shown.press(Key::Escape);
    assert!(shown.has("Full screen") && shown.has("Video a.mp4"));
    shown.press(Key::F);
    assert!(shown.has("Leave full screen"));
    shown.press(Key::F);
    assert!(shown.has("Full screen"));
    shown.press(Key::Escape);
    assert!(!shown.has("Video a.mp4"));
}

#[test]
fn at_the_end_it_stops_and_can_be_played_again() {
    let mut shown = Shown::watching(1);
    shown.wait("Play video");
    assert!(shown.has("Position, 0:01 of 0:01"));
    shown.click("Play video");
    assert!(shown.has("Pause video"));
}

#[test]
fn a_video_that_cannot_be_played_is_said_and_can_still_be_downloaded() {
    let mut shown = with_videos();
    shown.click(CARD);
    let junk: Arc<[u8]> = Arc::from(&b"not a video"[..]);
    shown.loaded("bare", junk.clone());
    shown.wait("This video can't be played here.");
    shown.click("Download");
    let saved = shown.directory.path().join("saved.mp4");
    let started = Instant::now();
    while std::fs::read(&saved).ok().as_deref() != Some(&junk[..]) {
        assert!(started.elapsed().as_secs() < 20);
        shown.window.step();
    }
    assert_eq!(*shown.asked.lock().unwrap(), ["b.mp4"]);
    shown.click("Close");

    shown.click(STILL);
    let failed = DomainEvent::MediaFailed {
        attachment: AttachmentId::new("clip"),
        error: BackendError::Unavailable("gone".into()),
    };
    shown.backend.emit(&mut shown.window, failed);
    assert!(shown.has("This video could not be loaded."));
    assert!(shown.has("Download"));
    assert!(shown.opened.0.lock().unwrap().is_empty());
}

#[test]
fn without_ffmpeg_it_says_what_is_needed() {
    let mut shown = with_videos();
    shown.window.state_mut().video.programs.ffprobe = "/nonexistent/ffprobe".into();
    shown.click(STILL);
    shown.loaded("clip", clip(1));
    shown.wait("Install ffmpeg to play videos.");
}

#[test]
fn it_takes_the_place_of_a_voice_note_and_goes_with_its_message() {
    let mut shown = with_videos();
    shown.click("Play audio song.mp3, Audio · 2 KB");
    shown.click(STILL);
    assert_eq!(shown.window.state().player.conversation(), None);
    shown.loaded("clip", clip(30));
    shown.wait("Video a.mp4");
    let removed = changed(1, "r", ChangeKind::Removal);
    shown
        .backend
        .sink
        .lock()
        .unwrap()
        .as_ref()
        .unwrap()
        .emit(removed);
    shown.window.step();
    shown.window.step();
    assert!(!shown.has("Video a.mp4") && !shown.has("Close"));
}

#[test]
fn a_video_of_unknown_length_can_be_played_again() {
    let mut shown = with_videos();
    shown.click(STILL);
    shown.loaded("clip", clip(3));
    shown.wait("Video a.mp4");
    // As a file whose length neither its header nor its packets say.
    shown.window.state_mut().video.forget_length();
    shown.wait("Play video");
    shown.click("Play video");
    for _ in 0..150 {
        thread::sleep(std::time::Duration::from_millis(10));
        shown.window.step();
    }
    assert!(shown.has("Pause video"));
}

#[test]
fn pausing_before_the_first_picture_still_shows_it() {
    let mut shown = with_videos();
    shown.click(STILL);
    shown.loaded("clip", clip(30));
    // Paused as soon as there is a player, before any picture.
    shown.wait("Pause video");
    assert!(!shown.has("Video a.mp4"), "the picture came first");
    shown.press(Key::Space);
    shown.wait("Video a.mp4");
    assert!(shown.has("Play video"));
}
