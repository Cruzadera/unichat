//! Scaled pictures of attachments, so that they are not downloaded again. Only
//! the owner can read them; they are not encrypted.

use std::{
    fs::{self, DirBuilder, OpenOptions},
    io::{self, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError},
    time::SystemTime,
};

use sha2::{Digest, Sha256};
use unichat_core::AttachmentId;

/// The most the cache holds, in bytes.
const LIMIT: u64 = 200 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct Thumbnails {
    directory: PathBuf,
    limit: u64,
    /// Cleared: nothing more is written, even by work already under way.
    closed: Arc<Mutex<bool>>,
}

impl Thumbnails {
    pub fn new(directory: PathBuf) -> Self {
        Self {
            directory,
            limit: LIMIT,
            closed: Arc::default(),
        }
    }

    /// Named by a digest: the id is neither a safe file name nor for showing.
    fn path(&self, id: &AttachmentId) -> PathBuf {
        let digest = Sha256::digest(id.as_str().as_bytes());
        let name: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        self.directory.join(name)
    }

    pub fn has(&self, id: &AttachmentId) -> bool {
        self.path(id).is_file()
    }

    pub fn read(&self, id: &AttachmentId) -> Option<Vec<u8>> {
        fs::read(self.path(id)).ok()
    }

    pub fn remove(&self, id: &AttachmentId) {
        // One that is not there is as good as removed.
        let _ = fs::remove_file(self.path(id));
    }

    pub fn write(&self, id: &AttachmentId, bytes: &[u8]) -> io::Result<()> {
        let closed = self.closed.lock().unwrap_or_else(PoisonError::into_inner);
        if *closed {
            return Ok(());
        }
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&self.directory)?;
        let path = self.path(id);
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
        let mut closed = self.closed.lock().unwrap_or_else(PoisonError::into_inner);
        *closed = true;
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

    fn id(name: &str) -> AttachmentId {
        AttachmentId::new(format!("mxc://synthetic.test/{name}"))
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
}
