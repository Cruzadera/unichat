//! Against the ffmpeg of this machine, with synthetic videos made by it.

use std::{
    fs, io,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

use tempfile::TempDir;
use unichat_audio::{Output, Stream};
use unichat_video::{Playback, ProbeError, Programs, Source, State, Volume};

/// Keeps what it is given instead of making noise.
#[derive(Clone, Default)]
struct Speaker {
    heard: Arc<Mutex<Vec<i16>>>,
    broken: bool,
}

struct Open(Speaker);

impl Stream for Open {
    fn write(&mut self, samples: &[i16]) -> io::Result<()> {
        self.0.heard.lock().unwrap().extend_from_slice(samples);
        Ok(())
    }

    fn finish(self: Box<Self>) -> io::Result<()> {
        Ok(())
    }
}

impl Output for Speaker {
    fn open(&self, _rate: u32, _channels: u16) -> io::Result<Box<dyn Stream>> {
        match self.broken {
            true => Err(io::ErrorKind::NotFound.into()),
            false => Ok(Box::new(Open(self.clone()))),
        }
    }
}

const SECOND: Duration = Duration::from_secs(1);

/// A `seconds` long test pattern of `size`, with a tone when `sound`.
fn clip(directory: &Path, size: &str, seconds: u32, sound: bool) -> PathBuf {
    let path = directory.join(format!("{size}-{seconds}-{sound}.mp4"));
    let mut command = Command::new("ffmpeg");
    command.args(["-v", "error", "-f", "lavfi", "-i"]);
    command.arg(format!("testsrc=size={size}:rate=10:duration={seconds}"));
    if sound {
        command.args(["-f", "lavfi", "-i"]);
        command.arg(format!("sine=duration={seconds}"));
        command.args(["-c:a", "aac"]);
    }
    command.args(["-c:v", "mpeg4"]).arg(&path);
    assert!(command.status().expect("ffmpeg is needed").success());
    path
}

fn source(path: PathBuf) -> Source {
    let programs = Programs::default();
    let info = programs.probe(&path).unwrap();
    Source {
        programs,
        path,
        info,
    }
}

struct Seen {
    pictures: usize,
    size: (usize, usize),
    took: Duration,
}

/// Takes pictures until it is over or fails.
fn watch(playback: &mut Playback) -> Seen {
    let started = Instant::now();
    let mut seen = Seen {
        pictures: 0,
        size: (0, 0),
        took: Duration::ZERO,
    };
    loop {
        if let Some(frame) = playback.poll() {
            assert_eq!(frame.rgb.len(), frame.width * frame.height * 3);
            seen.pictures += 1;
            seen.size = (frame.width, frame.height);
        }
        if matches!(playback.state(), State::Ended | State::Failed) {
            seen.took = started.elapsed();
            return seen;
        }
        assert!(started.elapsed() < 30 * SECOND);
        thread::sleep(Duration::from_millis(5));
    }
}

fn until(mut done: impl FnMut() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(started.elapsed() < 20 * SECOND);
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn it_says_how_long_a_video_is_and_whether_it_has_sound() {
    let directory = TempDir::new().unwrap();
    let programs = Programs::default();
    let info = programs
        .probe(&clip(directory.path(), "160x120", 2, true))
        .unwrap();
    assert!((info.duration.as_secs_f32() - 2.0).abs() < 0.2, "{info:?}");
    assert!(info.sound);
    let silent = clip(directory.path(), "160x120", 1, false);
    assert!(!programs.probe(&silent).unwrap().sound);
}

#[test]
fn what_is_not_a_video_is_refused_and_so_is_a_playlist_dressed_as_one() {
    let directory = TempDir::new().unwrap();
    let programs = Programs::default();
    let video = clip(directory.path(), "160x120", 1, false);
    // A playlist would have ffmpeg read whatever file it names.
    let playlist = directory.path().join("list.mp4");
    let named = format!(
        "#EXTM3U\n#EXTINF:1,\nfile://{}\n#EXT-X-ENDLIST\n",
        video.display()
    );
    fs::write(&playlist, named).unwrap();
    let text = directory.path().join("text.mp4");
    fs::write(&text, "not a video").unwrap();
    for path in [playlist, text, directory.path().join("gone.mp4")] {
        assert_eq!(
            programs.probe(&path),
            Err(ProbeError::Unreadable),
            "{path:?}"
        );
    }
    let missing = Programs {
        ffprobe: "/nonexistent/ffprobe".into(),
        ..Programs::default()
    };
    assert_eq!(missing.probe(&video), Err(ProbeError::Missing));
}

#[test]
fn it_plays_pictures_and_sound_at_the_pace_of_the_clock() {
    let directory = TempDir::new().unwrap();
    let source = source(clip(directory.path(), "160x120", 2, true));
    let speaker = Speaker::default();
    let mut playback = Playback::play(
        &source,
        Duration::ZERO,
        Volume::default(),
        Arc::new(speaker.clone()),
        || {},
    );
    let seen = watch(&mut playback);
    assert_eq!(playback.state(), State::Ended);
    assert_eq!(seen.size, (160, 120));
    // Thirty a second; a busy machine may skip some.
    assert!((30..=62).contains(&seen.pictures), "{}", seen.pictures);
    assert!(seen.took >= Duration::from_millis(1800), "{:?}", seen.took);
    assert_eq!(playback.position(), source.info.duration);
    assert!(!playback.silent());
    let heard = speaker.heard.lock().unwrap();
    // Two seconds of stereo at 48 kHz.
    assert!(
        (180_000..=200_000).contains(&heard.len()),
        "{}",
        heard.len()
    );
    assert!(heard.iter().any(|&sample| sample != 0));
}

#[test]
fn the_volume_is_applied_to_what_is_heard() {
    let directory = TempDir::new().unwrap();
    let source = source(clip(directory.path(), "160x120", 1, true));
    let speaker = Speaker::default();
    let volume = Volume::default();
    volume.set(0.0);
    let mut playback = Playback::play(
        &source,
        Duration::ZERO,
        volume.clone(),
        Arc::new(speaker.clone()),
        || {},
    );
    watch(&mut playback);
    let heard = speaker.heard.lock().unwrap();
    assert!(!heard.is_empty() && heard.iter().all(|&sample| sample == 0));
    volume.set(7.0);
    assert_eq!(volume.get(), 1.0);
}

#[test]
fn it_plays_from_a_position_and_shows_the_picture_of_one_without_moving() {
    let directory = TempDir::new().unwrap();
    let source = source(clip(directory.path(), "160x120", 3, true));
    let speaker = Speaker::default();
    let mut playback = Playback::play(
        &source,
        2 * SECOND,
        Volume::default(),
        Arc::new(speaker.clone()),
        || {},
    );
    let seen = watch(&mut playback);
    assert!(seen.took < 2 * SECOND + SECOND / 2, "{:?}", seen.took);
    assert!(speaker.heard.lock().unwrap().len() < 110_000);

    let mut still = Playback::still(&source, SECOND, || {});
    let seen = watch(&mut still);
    assert_eq!(seen.pictures, 1);
    assert_eq!(still.position(), SECOND);
    // Past the last picture it is the one shown, and nothing is wrong.
    let mut past = Playback::still(&source, 10 * SECOND, || {});
    assert_eq!(watch(&mut past).pictures, 1);
    assert_eq!(past.state(), State::Ended);
}

#[test]
fn a_large_video_is_scaled_down() {
    let directory = TempDir::new().unwrap();
    let source = source(clip(directory.path(), "2560x1440", 1, false));
    let mut still = Playback::still(&source, Duration::ZERO, || {});
    assert_eq!(watch(&mut still).size, (1280, 720));
}

#[test]
fn without_a_sound_player_the_pictures_still_play_and_it_is_said() {
    let directory = TempDir::new().unwrap();
    let source = source(clip(directory.path(), "160x120", 1, true));
    let speaker = Speaker {
        broken: true,
        ..Speaker::default()
    };
    let mut playback = Playback::play(
        &source,
        Duration::ZERO,
        Volume::default(),
        Arc::new(speaker),
        || {},
    );
    assert!(watch(&mut playback).pictures > 10);
    assert_eq!(playback.state(), State::Ended);
    assert!(playback.silent());
}

#[test]
fn a_video_that_cannot_be_decoded_fails() {
    let directory = TempDir::new().unwrap();
    let mut source = source(clip(directory.path(), "160x120", 1, false));
    fs::write(&source.path, "no longer a video").unwrap();
    let mut still = Playback::still(&source, Duration::ZERO, || {});
    watch(&mut still);
    assert_eq!(still.state(), State::Failed);
    source.programs.ffmpeg = "/nonexistent/ffmpeg".into();
    let mut playback = Playback::play(
        &source,
        Duration::ZERO,
        Volume::default(),
        Arc::new(Speaker::default()),
        || {},
    );
    watch(&mut playback);
    assert_eq!(playback.state(), State::Failed);
}

#[test]
fn dropping_it_ends_the_programs_it_started() {
    let directory = TempDir::new().unwrap();
    let mut source = source(clip(directory.path(), "160x120", 1, true));
    // Says who it is and never answers.
    let program = directory.path().join("ffmpeg");
    let pids = directory.path().join("pids");
    let script = format!("#!/bin/sh\necho $$ >>{}\nexec sleep 60\n", pids.display());
    fs::write(&program, script).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    source.programs.ffmpeg = program;
    let playback = Playback::play(
        &source,
        Duration::ZERO,
        Volume::default(),
        Arc::new(Speaker::default()),
        || {},
    );
    let started = || fs::read_to_string(&pids).unwrap_or_default();
    // One for the pictures and one for the sound.
    until(|| started().lines().count() == 2);
    assert_eq!(playback.state(), State::Loading);
    drop(playback);
    for pid in started().lines() {
        until(|| !Path::new("/proc").join(pid).exists());
    }
}

/// Runs ffmpeg with `arguments`, writing `name` in `directory`.
fn made(directory: &Path, name: &str, arguments: &str) -> PathBuf {
    let path = directory.join(name);
    let mut command = Command::new("ffmpeg");
    command
        .args(["-v", "error"])
        .args(arguments.split_whitespace());
    assert!(command.arg(&path).status().unwrap().success());
    path
}

fn played(source: &Source) -> (Seen, usize) {
    let speaker = Speaker::default();
    let mut playback = Playback::play(
        source,
        Duration::ZERO,
        Volume::default(),
        Arc::new(speaker.clone()),
        || {},
    );
    let seen = watch(&mut playback);
    let heard = speaker.heard.lock().unwrap().len();
    (seen, heard)
}

#[test]
fn a_length_the_header_does_not_say_is_measured() {
    let directory = TempDir::new().unwrap();
    // Written to a pipe, as a recorder does: it cannot go back to say it.
    let webm = Command::new("ffmpeg")
        .args(["-v", "error", "-f", "lavfi", "-i"])
        .arg("testsrc=size=160x120:rate=10:duration=2")
        .args(["-c:v", "libvpx", "-f", "webm", "pipe:1"])
        .output()
        .unwrap()
        .stdout;
    let path = directory.path().join("piped.webm");
    fs::write(&path, webm).unwrap();
    let info = Programs::default().probe(&path).unwrap();
    assert!((info.duration.as_secs_f32() - 2.0).abs() < 0.2, "{info:?}");
}

#[test]
fn sound_or_pictures_that_start_late_are_not_played_early() {
    let directory = TempDir::new().unwrap();
    let pattern = "-f lavfi -i testsrc=size=160x120:rate=10:duration=3";
    let tone = "-f lavfi -i sine=duration=1";
    let codecs = "-c:v mpeg4 -c:a aac";
    let late_sound = format!("{pattern} -itsoffset 2 {tone} {codecs}");
    let (_, heard) = played(&source(made(directory.path(), "s.mp4", &late_sound)));
    // Three seconds: two of silence before the tone.
    assert!((270_000..=300_000).contains(&heard), "{heard}");

    let pattern = "-f lavfi -i testsrc=size=160x120:rate=10:duration=1";
    let tone = "-f lavfi -i sine=duration=3";
    let late_pictures = format!("-itsoffset 2 {pattern} {tone} {codecs}");
    let (seen, _) = played(&source(made(directory.path(), "p.mp4", &late_pictures)));
    assert!((75..=92).contains(&seen.pictures), "{}", seen.pictures);
}

#[test]
fn a_position_past_the_last_picture_shows_the_last_one() {
    let directory = TempDir::new().unwrap();
    let longer_sound = "-f lavfi -i testsrc=size=160x120:rate=10:duration=2 \
                        -f lavfi -i sine=duration=5 -c:v mpeg4 -c:a aac";
    let source = source(made(directory.path(), "a.mp4", longer_sound));
    let mut still = Playback::still(&source, Duration::from_millis(4_900), || {});
    assert_eq!(watch(&mut still).pictures, 1);
    assert_eq!(still.state(), State::Ended);
}

#[test]
fn pictures_nobody_took_in_time_are_left_behind() {
    let directory = TempDir::new().unwrap();
    let source = source(clip(directory.path(), "1280x720", 2, false));
    let mut playback = Playback::play(
        &source,
        Duration::ZERO,
        Volume::default(),
        Arc::new(Speaker::default()),
        || {},
    );
    until(|| playback.poll().is_some());
    // As a window that is not drawn for a while.
    thread::sleep(3 * SECOND);
    let seen = watch(&mut playback);
    // What was waiting and the last one, not all that went by.
    assert!(seen.pictures <= 5, "{}", seen.pictures);
}

#[test]
fn an_odd_shape_is_fitted_without_a_larger_picture_on_the_way() {
    let directory = TempDir::new().unwrap();
    let wide = "-f lavfi -i testsrc=size=640x480:rate=10:duration=1 -vf setsar=30 -c:v mpeg4";
    let source = source(made(directory.path(), "wide.mp4", wide));
    let mut still = Playback::still(&source, Duration::ZERO, || {});
    assert_eq!(watch(&mut still).size, (1280, 32));
}

#[test]
fn without_ffmpeg_it_is_said_to_be_missing() {
    let directory = TempDir::new().unwrap();
    let video = clip(directory.path(), "160x120", 1, false);
    let missing = Programs {
        ffmpeg: "/nonexistent/ffmpeg".into(),
        ..Programs::default()
    };
    assert_eq!(missing.probe(&video), Err(ProbeError::Missing));
}

#[test]
fn a_start_far_away_takes_no_memory_to_wait_for() {
    let directory = TempDir::new().unwrap();
    // A few kilobytes that claim twenty minutes before the sound, or the
    // pictures.
    let pattern = "-f lavfi -i testsrc=size=160x120:rate=10:duration=1";
    let tone = "-f lavfi -i sine=duration=1";
    let codecs = "-c:v mpeg4 -c:a aac";
    let late = [
        format!("{pattern} -itsoffset 1200 {tone} {codecs}"),
        format!("-itsoffset 1200 {pattern} {tone} {codecs}"),
    ];
    // Runs ffmpeg as itself, saying which process it is.
    let program = directory.path().join("ffmpeg");
    let pids = directory.path().join("pids");
    let script = format!(
        "#!/bin/sh\necho $$ >>{}\nexec ffmpeg \"$@\"\n",
        pids.display()
    );
    fs::write(&program, script).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    for (number, arguments) in late.iter().enumerate() {
        let mut source = source(made(directory.path(), &format!("{number}.mkv"), arguments));
        source.programs.ffmpeg.clone_from(&program);
        let _ = fs::remove_file(&pids);
        let mut playback = Playback::play(
            &source,
            Duration::ZERO,
            Volume::default(),
            Arc::new(Speaker::default()),
            || {},
        );
        let mut peak = 0;
        let started = Instant::now();
        while started.elapsed() < 3 * SECOND {
            playback.poll();
            for pid in fs::read_to_string(&pids).unwrap_or_default().lines() {
                let status = fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
                let kilobytes = status
                    .lines()
                    .find_map(|line| line.strip_prefix("VmHWM:"))
                    .and_then(|rest| rest.split_whitespace().next()?.parse::<u64>().ok());
                peak = peak.max(kilobytes.unwrap_or_default());
            }
            thread::sleep(Duration::from_millis(20));
        }
        assert!((1..500_000).contains(&peak), "{number}: {peak} kB");
        assert_ne!(playback.state(), State::Failed);
    }
}
