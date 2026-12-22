//! The pinned conversations, one id per line, the latest pinned first. They are
//! UniChat's own: no network is told about them.

use std::{fs, io, path::Path};

use unichat_core::ConversationId;

/// A missing file is no pins.
pub fn load_pins(path: &Path) -> io::Result<Vec<ConversationId>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(text
            .lines()
            .filter(|line| !line.is_empty())
            .map(ConversationId::new)
            .collect()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

/// Replaces the file as a whole: a cut write is never read.
pub fn save_pins(path: &Path, pins: &[ConversationId]) -> io::Result<()> {
    let mut text = String::new();
    for id in pins {
        if id.as_str().is_empty() || id.as_str().contains(['\n', '\r']) {
            let reason = "a conversation cannot be saved";
            return Err(io::Error::new(io::ErrorKind::InvalidData, reason));
        }
        text.push_str(id.as_str());
        text.push('\n');
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let partial = path.with_extension("partial");
    fs::write(&partial, text)?;
    fs::rename(partial, path)
}
