//! The audio of a message: decoded from its bytes, stretched for speed and
//! handed to the desktop's audio server. Nothing is written to disk.

mod decode;
mod output;
mod playback;
mod stretch;
mod vorbis;

pub use decode::{Audio, DecodeError, decode};
pub use output::{Output, Stream, System};
pub use playback::{Playback, Speed, State};
