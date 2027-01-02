//! Voice notes and audio, played in their message.

use std::{
    io,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
};

use eframe::egui::{Key, pos2};
use unichat_audio::{Output, Stream};

use super::*;

/// What one opened sound has been given.
#[derive(Default)]
struct Sound {
    samples: AtomicUsize,
    closed: AtomicBool,
}

/// An output that keeps count instead of making noise.
#[derive(Clone, Default)]
pub(super) struct Speaker {
    sounds: Arc<Mutex<Vec<Arc<Sound>>>>,
}

struct Playing(Arc<Sound>);

impl Stream for Playing {
    fn write(&mut self, samples: &[i16]) -> io::Result<()> {
        self.0.samples.fetch_add(samples.len(), Ordering::Relaxed);
        Ok(())
    }

    fn finish(self: Box<Self>) -> io::Result<()> {
        Ok(())
    }
}

impl Drop for Playing {
    fn drop(&mut self) {
        self.0.closed.store(true, Ordering::Relaxed);
    }
}

impl Output for Speaker {
    fn open(&self, _rate: u32, _channels: u16) -> io::Result<Box<dyn Stream>> {
        let sound = Arc::new(Sound::default());
        self.sounds.lock().unwrap().push(sound.clone());
        Ok(Box::new(Playing(sound)))
    }
}

impl Speaker {
    pub(super) fn opened(&self) -> usize {
        self.sounds.lock().unwrap().len()
    }

    pub(super) fn closed(&self, n: usize) -> bool {
        let sound = self.sounds.lock().unwrap()[n].clone();
        sound.closed.load(Ordering::Relaxed)
    }
}

/// `seconds` of silence as a WAV file.
fn wav(seconds: u32) -> Arc<[u8]> {
    const RATE: u32 = 8_000;
    let data = seconds * RATE * 2;
    let mut bytes = Vec::new();
    bytes.extend(b"RIFF");
    bytes.extend((36 + data).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16_u32.to_le_bytes());
    bytes.extend(1_u16.to_le_bytes());
    bytes.extend(1_u16.to_le_bytes());
    bytes.extend(RATE.to_le_bytes());
    bytes.extend((RATE * 2).to_le_bytes());
    bytes.extend(2_u16.to_le_bytes());
    bytes.extend(16_u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend(data.to_le_bytes());
    bytes.resize(bytes.len() + data as usize, 0);
    bytes.into()
}

const VOICE: &str = "Play voice message, 0:30";
const SONG: &str = "Play audio song.mp3, Audio · 2 KB";

/// A conversation with a voice note and an audio file, heard by a `Speaker`.
fn with_audio() -> (Window, Scripted, Speaker) {
    let (mut window, backend) = scripted();
    let speaker = Speaker::default();
    window.state_mut().player.output = Arc::new(speaker.clone());
    open(&mut window, MARIA);
    let mut history = messages("1", 1..3);
    history[0].attachments = vec![file("voice", AttachmentKind::Voice(30), "voice.ogg", None)];
    history[1].attachments = vec![file("audio", AttachmentKind::Audio, "song.mp3", None)];
    backend.answer(&mut window, "1", None, history, None);
    (window, backend, speaker)
}

/// Plays the voice note and waits until it sounds.
fn playing_voice() -> (Window, Scripted, Speaker) {
    let (mut window, backend, speaker) = with_audio();
    launch(&mut window, VOICE);
    media(&mut window, &backend, "voice", wav(30));
    wait_for(&mut window, "Pause voice message");
    until(&mut window, "sounding", |_| speaker.opened() == 1);
    (window, backend, speaker)
}

#[test]
fn a_voice_note_plays_and_pauses_in_its_message() {
    let (mut window, backend, speaker) = with_audio();
    let opened = Opened::default();
    window.state_mut().files.opener = Arc::new(opened.clone());
    let dialogs = choosing(&mut window, None);
    launch(&mut window, VOICE);
    assert_eq!(asked_for(&backend, "voice"), 1);
    window.run();
    window.get_by_label("Loading voice message");
    media(&mut window, &backend, "voice", wav(30));
    wait_for(&mut window, "Pause voice message");
    until(&mut window, "sounding", |_| speaker.opened() == 1);

    launch(&mut window, "Pause voice message");
    wait_for(&mut window, VOICE);
    until(&mut window, "silent", |_| speaker.closed(0));
    launch(&mut window, VOICE);
    until(&mut window, "resumed", |_| speaker.opened() == 2);
    assert_eq!(asked_for(&backend, "voice"), 1);
    // No other application, and nowhere to save it.
    assert!(opened.0.lock().unwrap().is_empty());
    assert!(dialogs.lock().unwrap().is_empty());
}

#[test]
fn only_one_audio_plays_at_a_time() {
    let (mut window, backend, speaker) = playing_voice();
    launch(&mut window, SONG);
    until(&mut window, "silent", |_| speaker.closed(0));
    wait_for(&mut window, VOICE);
    media(&mut window, &backend, "audio", wav(20));
    wait_for(&mut window, "Pause audio song.mp3");
    until(&mut window, "sounding", |_| speaker.opened() == 2);
    window.get_by_label(VOICE);
}

#[test]
fn the_position_is_shown_and_can_be_changed() {
    let (mut window, _, speaker) = playing_voice();
    launch(&mut window, "Pause voice message");
    let bar = window
        .get_by_label_contains("Position in voice message")
        .rect();
    let middle = pos2(bar.center().x, bar.center().y);
    window.drag_at(middle);
    window.step();
    window.drop_at(middle);
    window.run();
    window.get_by_label("Position in voice message, 0:15 of 0:30");
    // Paused stays paused.
    window.get_by_label(VOICE);
    assert_eq!(speaker.opened(), 1);

    window
        .get_by_label_contains("Position in voice message")
        .focus();
    window.run();
    press_key(&mut window, Key::ArrowLeft);
    window.get_by_label("Position in voice message, 0:10 of 0:30");
}

#[test]
fn a_position_chosen_before_it_is_downloaded_is_where_it_starts() {
    let (mut window, backend, _) = with_audio();
    let bar = window
        .get_by_label_contains("Position in voice message")
        .rect();
    window.drag_at(bar.center());
    window.step();
    window.drop_at(bar.center());
    window.step();
    assert_eq!(asked_for(&backend, "voice"), 1);
    media(&mut window, &backend, "voice", wav(30));
    wait_for(&mut window, "Pause voice message");
    window.get_by_label_contains("Position in voice message, 0:1");
}

#[test]
fn playing_from_the_very_end_starts_over() {
    let (mut window, _, speaker) = playing_voice();
    launch(&mut window, "Pause voice message");
    let bar = window
        .get_by_label_contains("Position in voice message")
        .rect();
    window.drag_at(bar.center());
    window.step();
    window.drop_at(pos2(bar.right() + 20.0, bar.center().y));
    window.run();
    window.get_by_label("Position in voice message, 0:30 of 0:30");
    launch(&mut window, VOICE);
    window.run();
    window.get_by_label("Pause voice message");
    window.get_by_label_contains("Position in voice message, 0:00 of");
    until(&mut window, "sounding", |_| speaker.opened() == 2);
}

#[test]
fn it_stops_in_settings_where_nothing_could_pause_it() {
    let (mut window, _, speaker) = playing_voice();
    window.get_by_label("Settings").click();
    window.run();
    until(&mut window, "silent", |_| speaker.closed(0));
}

#[test]
fn the_speed_goes_round_and_applies_to_what_is_playing() {
    let (mut window, _, speaker) = playing_voice();
    let speed = |window: &mut Window, from: &str| {
        let name = format!("Playback speed {from}");
        let first = window.get_all_by_label(&name).next().unwrap();
        first.click();
        window.run();
    };
    speed(&mut window, "1x");
    until(&mut window, "restarted", |_| speaker.opened() == 2);
    until(&mut window, "the first one silent", |_| speaker.closed(0));
    speed(&mut window, "1.5x");
    speed(&mut window, "2x");
    assert_eq!(window.get_all_by_label("Playback speed 1x").count(), 2);
}

#[test]
fn an_audio_that_ends_can_be_played_again_from_the_start() {
    let (mut window, backend, speaker) = with_audio();
    launch(&mut window, VOICE);
    media(&mut window, &backend, "voice", wav(1));
    until(&mut window, "sounding", |_| speaker.opened() == 1);
    until(&mut window, "ended", |window| {
        speaker.closed(0) && window.query_by_label("Play voice message, 0:01").is_some()
    });
    window.get_by_label("Position in voice message, 0:00 of 0:01");
    launch(&mut window, "Play voice message, 0:01");
    until(&mut window, "again", |_| speaker.opened() == 2);
}

#[test]
fn an_audio_that_cannot_be_fetched_or_read_says_so_and_can_still_be_downloaded() {
    let (mut window, backend, speaker) = with_audio();
    launch(&mut window, VOICE);
    let failed = DomainEvent::MediaFailed {
        attachment: AttachmentId::new("voice"),
        error: BackendError::Unavailable("gone".into()),
    };
    backend.emit(&mut window, failed);
    let voice = "Play voice message, 0:30, could not be played";
    window.get_by_label(voice);

    launch(&mut window, SONG);
    media(&mut window, &backend, "audio", (*b"not audio").into());
    wait_for(&mut window, &format!("{SONG}, could not be played"));
    assert_eq!(speaker.opened(), 0);

    let dialogs = choosing(&mut window, None);
    launch(&mut window, "Download song.mp3");
    until(&mut window, "asked", |_| dialogs.lock().unwrap().len() == 1);

    // Asked again, it is fetched again.
    launch(&mut window, voice);
    assert_eq!(asked_for(&backend, "voice"), 2);
}

#[test]
fn it_stops_with_its_message_and_with_its_conversation() {
    let (mut window, backend, speaker) = playing_voice();
    backend.emit(&mut window, changed(1, "r", ChangeKind::Removal));
    until(&mut window, "silent", |_| speaker.closed(0));

    let (mut window, _, speaker) = playing_voice();
    open(&mut window, RUST);
    until(&mut window, "silent", |_| speaker.closed(0));
}
