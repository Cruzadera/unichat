//! What a video is, before it is played.

use std::{
    io::{self, Read},
    path::Path,
    process::Stdio,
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
    /// Reads the header of the video at `path`; it may block.
    pub fn probe(&self, path: &Path) -> Result<Info, ProbeError> {
        let mut command = reading(&self.ffprobe);
        command.args(["-show_entries", "stream=codec_type:format=duration"]);
        command.args(["-of", "default=noprint_wrappers=1"]);
        command.arg(input(path));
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
        if !succeeded {
            return Err(ProbeError::Unreadable);
        }
        parse(&String::from_utf8_lossy(&said)).ok_or(ProbeError::Unreadable)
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
