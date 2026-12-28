//! Scaled pictures of attachments, so that they are not downloaded again. Only
//! the owner can read them; they are not encrypted.

use std::{
    collections::HashSet,
    fs::{self, DirBuilder, OpenOptions, Permissions},
    io::{self, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::SystemTime,
};

use sha2::{Digest, Sha256};
use unichat_core::{AttachmentId, ConversationId, MessageId};

/// The most the cache holds, in bytes.
const LIMIT: u64 = 200 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct Thumbnails {
    directory: PathBuf,
    limit: u64,
    /// What may no longer be written, even by work already under way.
    refused: Arc<Mutex<Refused>>,
}

#[derive(Debug, Default)]
struct Refused {
    /// Cleared: nothing more at all.
    everything: bool,
    /// The messages that were deleted.
    messages: HashSet<String>,
}

/// One attachment of one message: a deletion names only the message.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct Thumbnail {
    message: String,
    attachment: String,
}

impl Thumbnail {
    pub fn new(
        conversation: &ConversationId,
        message: &MessageId,
        attachment: &AttachmentId,
    ) -> Self {
        Self {
            message: of_message(conversation, message),
            attachment: digest(attachment.as_str()),
        }
    }

    /// Digests: ids are neither safe file names nor for showing.
    fn name(&self) -> String {
        format!("{}-{}", self.message, self.attachment)
    }
}

pub(crate) fn of_message(conversation: &ConversationId, message: &MessageId) -> String {
    digest(&format!("{}\0{}", conversation.as_str(), message.as_str()))
}

fn digest(text: &str) -> String {
    let digest = Sha256::digest(text.as_bytes());
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

impl Thumbnails {
    pub fn new(directory: PathBuf) -> Self {
        Self {
            directory,
            limit: LIMIT,
            refused: Arc::default(),
        }
    }

    fn path(&self, thumbnail: &Thumbnail) -> PathBuf {
        self.directory.join(thumbnail.name())
    }

    fn refused(&self) -> MutexGuard<'_, Refused> {
        self.refused.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn has(&self, thumbnail: &Thumbnail) -> bool {
        self.path(thumbnail).is_file()
    }

    /// Where it is, when it was kept.
    pub fn file(&self, thumbnail: &Thumbnail) -> Option<PathBuf> {
        Some(self.path(thumbnail)).filter(|path| path.is_file())
    }

    pub fn read(&self, thumbnail: &Thumbnail) -> Option<Vec<u8>> {
        fs::read(self.path(thumbnail)).ok()
    }

    /// Removes one that cannot be used.
    pub fn remove(&self, thumbnail: &Thumbnail) {
        // One that is not there is as good as removed.
        let _ = fs::remove_file(self.path(thumbnail));
    }

    /// Removes what was kept of a deleted message, for good.
    pub fn remove_message(
        &self,
        conversation: &ConversationId,
        message: &MessageId,
    ) -> io::Result<()> {
        let message = of_message(conversation, message);
        let mut refused = self.refused();
        refused.messages.insert(message.clone());
        let entries = match fs::read_dir(&self.directory) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            entries => entries?,
        };
        for entry in entries {
            let entry = entry?;
            if entry.file_name().to_string_lossy().starts_with(&message) {
                fs::remove_file(entry.path())?;
            }
        }
        Ok(())
    }

    pub fn write(&self, thumbnail: &Thumbnail, bytes: &[u8]) -> io::Result<()> {
        let refused = self.refused();
        if refused.everything || refused.messages.contains(&thumbnail.message) {
            return Ok(());
        }
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&self.directory)?;
        fs::set_permissions(&self.directory, Permissions::from_mode(0o700))?;
        let path = self.path(thumbnail);
        let partial = path.with_extension("partial");
        let _ = fs::remove_file(&partial);
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&partial)?;
        file.write_all(bytes)?;
        fs::rename(partial, path)?;
        self.trim()
    }

    /// Removes the oldest until what is left fits.
    fn trim(&self) -> io::Result<()> {
        let mut files = Vec::new();
        for entry in fs::read_dir(&self.directory)? {
            let entry = entry?;
            let data = entry.metadata()?;
            let written = data.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            files.push((written, data.len(), entry.path()));
        }
        let mut held: u64 = files.iter().map(|(_, size, _)| size).sum();
        files.sort();
        for (_, size, path) in files {
            if held <= self.limit {
                break;
            }
            fs::remove_file(path)?;
            held -= size;
        }
        Ok(())
    }

    /// Removes everything, for when the session ends.
    pub fn clear(&self) -> io::Result<()> {
        let mut refused = self.refused();
        refused.everything = true;
        match fs::remove_dir_all(&self.directory) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn cache(name: &str) -> Thumbnails {
        let directory =
            std::env::temp_dir().join(format!("unichat-thumbs-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&directory);
        Thumbnails::new(directory)
    }

    fn id(name: &str) -> Thumbnail {
        Thumbnail::new(
            &ConversationId::new("1"),
            &MessageId::new(name),
            &AttachmentId::new(format!("mxc://synthetic.test/{name}")),
        )
    }

    #[test]
    fn a_thumbnail_is_kept_for_the_owner_alone() {
        let cache = cache("private");
        assert!(!cache.has(&id("../a")));
        cache.write(&id("../a"), b"picture").unwrap();
        assert_eq!(cache.read(&id("../a")).unwrap(), b"picture");
        let mode = |path: PathBuf| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(cache.directory.clone()), 0o700);
        assert_eq!(mode(cache.path(&id("../a"))), 0o600);
        cache.remove(&id("../a"));
        assert!(!cache.has(&id("../a")));
        cache.clear().unwrap();
    }

    #[test]
    fn the_oldest_go_first_and_nothing_is_written_once_cleared() {
        let mut cache = cache("limit");
        cache.limit = 10;
        for name in ["old", "new"] {
            cache.write(&id(name), b"123456").unwrap();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(!cache.has(&id("old")) && cache.has(&id("new")));
        let working = cache.clone();
        cache.clear().unwrap();
        working.write(&id("late"), b"1").unwrap();
        assert!(!cache.directory.exists());
    }

    #[test]
    fn a_deleted_message_leaves_nothing_even_if_still_being_decoded() {
        let cache = cache("deleted");
        cache.write(&id("kept"), b"1").unwrap();
        cache.write(&id("gone"), b"1").unwrap();
        let remove = |name| cache.remove_message(&ConversationId::new("1"), &MessageId::new(name));
        remove("gone").unwrap();
        cache.clone().write(&id("gone"), b"1").unwrap();
        assert!(cache.has(&id("kept")) && !cache.has(&id("gone")));
        cache.clear().unwrap();
        remove("kept").unwrap();
    }
}
