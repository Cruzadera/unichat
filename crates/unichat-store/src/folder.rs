//! A backend's data folder: copying it whole, and keeping backends off it.

use std::{
    fs::{self, File, TryLockError},
    io::{self, Read},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::Path,
};

/// Deeper than any data folder goes; past it, links are going in circles.
const DEPTH: usize = 16;

/// Copies `from` into `to`, which must not exist, leaving out the entries of
/// `skip` at its top, and compares every byte of the copy with its source.
pub fn copy_folder(from: &Path, to: &Path, skip: &[&str]) -> io::Result<()> {
    let source = from.canonicalize()?;
    let parent = to.parent().ok_or_else(|| refused("it has no parent"))?;
    fs::create_dir_all(parent)?;
    if parent.canonicalize()?.starts_with(&source) {
        return Err(refused("the copy would be inside what is copied"));
    }
    copy_into(&source, to, skip, DEPTH)
}

fn copy_into(from: &Path, to: &Path, skip: &[&str], depth: usize) -> io::Result<()> {
    let depth = depth
        .checked_sub(1)
        .ok_or_else(|| refused("it is nested too deeply"))?;
    // Private while it is filled; fails when something is already there.
    fs::DirBuilder::new().mode(0o700).create(to)?;
    for entry in fs::read_dir(from)? {
        let name = entry?.file_name();
        if skip.iter().any(|skipped| name == *skipped) {
            continue;
        }
        let (source, copy) = (from.join(&name), to.join(&name));
        let kind = fs::metadata(&source)?.file_type();
        if kind.is_dir() {
            copy_into(&source, &copy, &[], depth)?;
        } else if kind.is_file() {
            copy_file(&source, &copy)?;
        }
        // A socket or a pipe holds no data.
    }
    fs::set_permissions(to, fs::metadata(from)?.permissions())?;
    File::open(to)?.sync_all()
}

/// The copy keeps the permissions, is on disk and reads back as the source.
fn copy_file(from: &Path, to: &Path) -> io::Result<()> {
    fs::copy(from, to)?;
    let (mut source, mut copy) = (File::open(from)?, File::open(to)?);
    copy.sync_all()?;
    let (mut expected, mut found) = ([0; 64 * 1024], [0; 64 * 1024]);
    loop {
        let length = source.read(&mut expected)?;
        if length == 0 {
            break;
        }
        copy.read_exact(&mut found[..length])?;
        if found[..length] != expected[..length] {
            return Err(refused("a file was not copied as it is"));
        }
    }
    if copy.read(&mut found)? != 0 {
        return Err(refused("a file was not copied as it is"));
    }
    Ok(())
}

fn refused(reason: &str) -> io::Error {
    io::Error::other(reason.to_owned())
}

/// The lock a backend holds on its data folder while it runs, in `path`; `None`
/// when something else holds it. Held until the file is dropped.
pub fn lock_file(path: &Path) -> io::Result<Option<File>> {
    let file = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(path)?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(error)) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        os::unix::fs::{PermissionsExt, symlink},
        path::PathBuf,
    };

    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("unichat-folder-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn mode(path: &Path) -> u32 {
        fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn a_folder_is_copied_whole_and_private_but_for_what_is_left_out() {
        let root = scratch("copy");
        let from = root.join("from");
        fs::create_dir_all(from.join("whatsapp/tui")).unwrap();
        fs::create_dir_all(from.join("tui")).unwrap();
        fs::create_dir_all(from.join("empty")).unwrap();
        fs::write(from.join("store.db"), vec![7; 200_000]).unwrap();
        fs::write(from.join("whatsapp/tui/kept"), "nested").unwrap();
        fs::write(from.join("tui/client.db"), "of the client").unwrap();
        fs::write(from.join("backend.lock"), "").unwrap();
        fs::write(root.join("elsewhere"), "linked").unwrap();
        symlink(root.join("elsewhere"), from.join("link")).unwrap();
        fs::set_permissions(from.join("store.db"), fs::Permissions::from_mode(0o600)).unwrap();
        fs::set_permissions(&from, fs::Permissions::from_mode(0o700)).unwrap();

        let to = root.join("to");
        copy_folder(&from, &to, &["tui", "backend.lock"]).unwrap();

        assert_eq!(fs::read(to.join("store.db")).unwrap(), vec![7; 200_000]);
        assert_eq!(fs::read(to.join("whatsapp/tui/kept")).unwrap(), b"nested");
        // A link becomes what it points at.
        assert!(!fs::symlink_metadata(to.join("link")).unwrap().is_symlink());
        assert_eq!(fs::read(to.join("link")).unwrap(), b"linked");
        assert!(to.join("empty").is_dir());
        assert!(!to.join("tui").exists() && !to.join("backend.lock").exists());
        assert_eq!((mode(&to), mode(&to.join("store.db"))), (0o700, 0o600));
        assert_eq!(fs::read(from.join("store.db")).unwrap(), vec![7; 200_000]);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_copy_is_never_made_over_something_or_into_itself() {
        let root = scratch("over");
        let from = root.join("from");
        fs::create_dir_all(&from).unwrap();
        fs::write(from.join("store.db"), "data").unwrap();
        let taken = root.join("taken");
        fs::create_dir(&taken).unwrap();
        assert!(copy_folder(&from, &taken, &[]).is_err());
        assert!(!taken.join("store.db").exists());
        assert!(copy_folder(&from, &from.join("inside"), &[]).is_err());
        assert!(copy_folder(&root.join("missing"), &root.join("new"), &[]).is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_lock_is_given_to_one_holder_at_a_time() {
        let root = scratch("lock");
        let path = root.join("backend.lock");
        let first = lock_file(&path).unwrap().expect("nobody holds it");
        assert_eq!(mode(&path), 0o600);
        assert!(lock_file(&path).unwrap().is_none());
        drop(first);
        assert!(lock_file(&path).unwrap().is_some());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_lock_is_the_one_that_flock_takes() {
        let root = scratch("flock");
        let path = root.join("backend.lock");
        let free = || {
            let mut flock = std::process::Command::new("flock");
            flock.args(["-n"]).arg(&path).arg("true");
            flock.status().unwrap().success()
        };
        let held = lock_file(&path).unwrap().unwrap();
        // The backends, written in Go, lock their folder with flock(2).
        assert!(!free());
        drop(held);
        assert!(free());
        fs::remove_dir_all(root).unwrap();
    }
}
