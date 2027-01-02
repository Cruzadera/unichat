//! The video of a message, read by the system's ffmpeg in processes of their
//! own: what a stranger sent is never decoded inside UniChat.

mod playback;
mod probe;

use std::{ffi::OsString, path::Path, path::PathBuf, process::Command};

pub use playback::{FRAME, Frame, Playback, Source, State, Volume};
pub use probe::{Info, ProbeError};

/// Where ffmpeg and ffprobe are.
#[derive(Clone, Debug)]
pub struct Programs {
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
}

impl Default for Programs {
    fn default() -> Self {
        Self {
            ffmpeg: "ffmpeg".into(),
            ffprobe: "ffprobe".into(),
        }
    }
}

/// `program`, set to read the video at `path` and nothing else. The options of
/// an input go before it.
fn reading(program: &Path) -> Command {
    let mut command = Command::new(program);
    command.args(["-v", "error"]);
    // What is read is decided by its bytes, not by its name. Some formats, such
    // as playlists, name other files or addresses to read: only these three,
    // from files.
    command.args(["-protocol_whitelist", "file"]);
    command.args(["-format_whitelist", "mov,matroska,avi"]);
    // No picture larger than 8K, which is all a few bytes have to claim.
    command.args(["-max_pixels", "35389440"]);
    command
}

/// A path that is never taken for an address.
fn input(path: &Path) -> OsString {
    let mut input = OsString::from("file:");
    input.push(path);
    input
}
