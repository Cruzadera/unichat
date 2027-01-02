//! What a video is, before it is played.

use std::{
    io::{self, Read},
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use crate::{Programs, input, reading};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Info {
    /// Zero when the file does not say.
    pub duration: Duration,
    pub sound: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProbeError {
    /// ffprobe is not installed.
    Missing,
    /// It is not a video that can be read.
    Unreadable,
}

/// The longest ffprobe is waited for.
const PATIENCE: Duration = Duration::from_secs(10);

/// The most of what it says that is kept.
const SAID: u64 = 64 * 1024;

impl Programs {
    /// Reads what the video at `path` is; it may block.
    pub fn probe(&self, path: &Path) -> Result<Info, ProbeError> {
        // Both are needed, and one missing is not a file that cannot be read.
        let mut found = Command::new(&self.ffmpeg);
        found.arg("-version").stdin(Stdio::null());
        found.stdout(Stdio::null()).stderr(Stdio::null());
        if matches!(found.status(), Err(error) if error.kind() == io::ErrorKind::NotFound) {
            return Err(ProbeError::Missing);
        }
        let mut command = reading(&self.ffprobe);
        command.args(["-show_entries", "stream=codec_type:format=duration"]);
        command.args(["-of", "default=noprint_wrappers=1"]);
        command.arg(input(path));
        let mut info = parse(&answer(command)?).ok_or(ProbeError::Unreadable)?;
        if info.duration.is_zero() {
            info.duration = self.measure(path).unwrap_or_default();
        }
        Ok(info)
    }

    /// The length of a file whose header does not say it, as a recording can
    /// be: its packets are gone through without decoding them.
    fn measure(&self, path: &Path) -> Option<Duration> {
        let mut command = reading(&self.ffmpeg);
        command.arg("-nostdin").arg("-i").arg(input(path));
        command.args(["-map", "0:V:0", "-map", "0:a:0?", "-c", "copy"]);
        command.args(["-progress", "pipe:1", "-f", "null", "-"]);
        let said = answer(command).ok()?;
        let reached = said
            .lines()
            .rev()
            .find_map(|line| line.strip_prefix("out_time_us="))?;
        reached.parse().ok().map(Duration::from_micros)
    }
}

/// What `command` says, waited for no longer than `PATIENCE`.
fn answer(mut command: Command) -> Result<String, ProbeError> {
    command.stdin(Stdio::null()).stdout(Stdio::piped());
    command.stderr(Stdio::null());
    let mut child = command.spawn().map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => ProbeError::Missing,
        _ => ProbeError::Unreadable,
    })?;
    let output = child.stdout.take();
    let reader = thread::spawn(move || {
        let mut said = Vec::new();
        if let Some(mut output) = output {
            let _ = output.by_ref().take(SAID).read_to_end(&mut said);
            // The rest, so that it is not left waiting to say it.
            let _ = io::copy(&mut output, &mut io::sink());
        }
        said
    });
    let started = Instant::now();
    let succeeded = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) if started.elapsed() < PATIENCE => {
                thread::sleep(Duration::from_millis(5));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
        }
    };
    let said = reader.join().unwrap_or_default();
    match succeeded {
        true => Ok(String::from_utf8_lossy(&said).into_owned()),
        false => Err(ProbeError::Unreadable),
    }
}

/// `None` when there is no picture in it.
fn parse(said: &str) -> Option<Info> {
    let has = |kind: &str| said.lines().any(|line| line == kind);
    let seconds = said
        .lines()
        .find_map(|line| line.strip_prefix("duration="))
        .and_then(|seconds| seconds.parse::<f64>().ok())
        .and_then(|seconds| Duration::try_from_secs_f64(seconds).ok());
    has("codec_type=video").then(|| Info {
        duration: seconds.unwrap_or_default(),
        sound: has("codec_type=audio"),
    })
}
