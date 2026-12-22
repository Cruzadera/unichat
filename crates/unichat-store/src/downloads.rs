//! Attachments the owner asked to open, kept while their message and the
//! session last. Only the owner can read them; they are not encrypted.

use std::{
    collections::HashSet,
    fs::{self, DirBuilder, OpenOptions, Permissions},
    io::{self, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::SystemTime,
};

use unichat_core::{ConversationId, MessageId};

use crate::thumbnails::of_message;

/// The most that stays, in bytes; the newest file stays whatever its size.
const LIMIT: u64 = 500 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct Downloads {
    directory: PathBuf,
    limit: u64,
    refused: Arc<Mutex<Refused>>,
}

#[derive(Debug, Default)]
struct Refused {
    everything: bool,
    messages: HashSet<String>,
}

/// Characters that can make a name read as something else.
fn disguises(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}' | '\u{200e}' | '\u{200f}'
                | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{206f}'
                | '\u{feff}' | '\u{fff9}'..='\u{fffb}'
        )
}

/// The name a sender gave, made safe to be a file of its own and to be shown.
pub fn safe_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let shown: String = last.chars().filter(|c| !disguises(*c)).collect();
    let shown = shown
        .trim()
        .trim_start_matches('.')
        .trim_end_matches(['.', ' ']);
    // The end is kept: it says what kind of file it is.
    let mut start = shown.len().saturating_sub(120);
    while !shown.is_char_boundary(start) {
        start += 1;
    }
    match &shown[start..] {
        "" => "file".into(),
        kept => kept.into(),
    }
}

impl Downloads {
    pub fn new(directory: PathBuf) -> Self {
        Self {
            directory,
            limit: LIMIT,
            refused: Arc::default(),
        }
    }

    fn refused(&self) -> MutexGuard<'_, Refused> {
        self.refused.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The file of a message, when it was already kept.
    pub fn find(
        &self,
        conversation: &ConversationId,
        message: &MessageId,
        name: &str,
    ) -> Option<PathBuf> {
        let path = self
            .directory
            .join(of_message(conversation, message))
            .join(safe_name(name));
        path.is_file().then_some(path)
    }

    /// Keeps `bytes` and says where; `None` once it may not be kept.
    pub fn write(
        &self,
        conversation: &ConversationId,
        message: &MessageId,
        name: &str,
        bytes: &[u8],
    ) -> io::Result<Option<PathBuf>> {
        let key = of_message(conversation, message);
        let refused = self.refused();
        if refused.everything || refused.messages.contains(&key) {
            return Ok(None);
        }
        let directory = self.directory.join(&key);
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&directory)?;
        fs::set_permissions(&self.directory, Permissions::from_mode(0o700))?;
        let path = directory.join(safe_name(name));
        // No safe name starts with a dot. Only a whole file takes the name.
        let partial = directory.join(".partial");
        let _ = fs::remove_file(&partial);
        // Never executable, whatever it claims to be.
        let written = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&partial)
            .and_then(|mut file| file.write_all(bytes))
            .and_then(|()| fs::rename(&partial, &path));
        if let Err(error) = written {
            let _ = fs::remove_file(&partial);
            return Err(error);
        }
        self.trim(&directory)?;
        Ok(Some(path))
    }

    /// Removes the oldest until what is left fits, sparing `newest`.
    fn trim(&self, newest: &Path) -> io::Result<()> {
        let mut kept = Vec::new();
        let mut held = 0;
        for entry in fs::read_dir(&self.directory)? {
            let directory = entry?.path();
            let mut size = 0;
            let mut written = SystemTime::UNIX_EPOCH;
            for file in fs::read_dir(&directory)? {
                let data = file?.metadata()?;
                size += data.len();
                written = written.max(data.modified().unwrap_or(written));
            }
            held += size;
            if directory != newest {
                kept.push((written, size, directory));
            }
        }
        kept.sort();
        for (_, size, directory) in kept {
            if held <= self.limit {
                break;
            }
            fs::remove_dir_all(directory)?;
            held -= size;
        }
        Ok(())
    }

    pub fn remove_message(
        &self,
        conversation: &ConversationId,
        message: &MessageId,
    ) -> io::Result<()> {
        let key = of_message(conversation, message);
        let mut refused = self.refused();
        let directory = self.directory.join(&key);
        refused.messages.insert(key);
        gone(fs::remove_dir_all(directory))
    }

    /// Removes everything, for when the session ends.
    pub fn clear(&self) -> io::Result<()> {
        let mut refused = self.refused();
        refused.everything = true;
        gone(fs::remove_dir_all(&self.directory))
    }
}

/// What is not there is as good as removed.
fn gone(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store(name: &str) -> Downloads {
        let directory =
            std::env::temp_dir().join(format!("unichat-files-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&directory);
        Downloads::new(directory)
    }

    fn ids(message: &str) -> (ConversationId, MessageId) {
        (ConversationId::new("1"), MessageId::new(message))
    }

    #[test]
    fn a_sender_cannot_choose_where_or_how_a_file_is_kept() {
        for (given, kept) in [
            ("../../.bashrc", "bashrc"),
            ("/etc/passwd", "passwd"),
            ("a\\b\\c.txt", "c.txt"),
            ("photo\u{202e}fdp.exe", "photofdp.exe"),
            ("..", "file"),
            ("", "file"),
        ] {
            assert_eq!(safe_name(given), kept, "{given:?}");
        }
        assert!(safe_name(&format!("{}.pdf", "ñ".repeat(200))).ends_with(".pdf"));

        let store = store("safe");
        let (conversation, message) = ids("a");
        let path = store
            .write(&conversation, &message, "../x.sh", b"1")
            .unwrap()
            .unwrap();
        assert!(path.starts_with(&store.directory));
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(store.find(&conversation, &message, "../x.sh"), Some(path));
        store.clear().unwrap();
    }

    #[test]
    fn a_write_that_fails_leaves_what_was_there() {
        let store = store("partial");
        let (conversation, message) = ids("a");
        let write = |bytes| store.write(&conversation, &message, "a", bytes);
        let path = write(b"whole").unwrap().unwrap();
        fs::create_dir(path.with_file_name(".partial")).unwrap();
        assert!(write(b"other").is_err());
        assert_eq!(fs::read(&path).unwrap(), b"whole");
        store.clear().unwrap();
    }

    #[test]
    fn deleted_old_and_ended_leave_nothing() {
        let mut store = store("gone");
        store.limit = 10;
        let write = |store: &Downloads, id: &str| {
            let (conversation, message) = ids(id);
            let written = store.write(&conversation, &message, "a", b"123456");
            std::thread::sleep(std::time::Duration::from_millis(20));
            written.unwrap()
        };
        let old = write(&store, "old").unwrap();
        let new = write(&store, "new").unwrap();
        assert!(!old.exists() && new.exists());
        let (conversation, message) = ids("new");
        store.remove_message(&conversation, &message).unwrap();
        assert!(!new.exists() && write(&store, "new").is_none());
        store.clear().unwrap();
        assert!(write(&store, "late").is_none() && !store.directory.exists());
    }
}
