//! Moving a TuiMessenger installation to UniChat's backend.

use std::{
    env,
    fs::{self, File},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use unichat_matrix::Session;
use unichat_store::{copy_folder, lock_file};

use crate::{
    own_backend::{OwnBackend, Trouble},
    systemd,
};

/// TuiMessenger's user unit.
const UNIT: &str = "tuimessenger.service";
/// The file a backend keeps locked while it runs, in its data folder.
const LOCK: &str = "backend.lock";
/// The folder of TuiMessenger's terminal client, with a lock of its own. Its
/// data is of no use to UniChat's backend.
const CLIENT: &str = "tui";
/// What the name of TuiMessenger's backup adds to that of its folder.
const BACKUP: &str = "before-unichat";

/// How TuiMessenger's service was, to leave it so when the move fails.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Was {
    pub(crate) running: bool,
    pub(crate) at_login: bool,
}

/// TuiMessenger's user service. Every call may block.
pub(crate) trait OldService: Send + Sync {
    /// The data folder it runs with, when it names one.
    fn data_dir(&self) -> Option<PathBuf>;
    fn state(&self) -> Result<Was, String>;
    /// Returns once it no longer runs.
    fn stop(&self) -> Result<(), String>;
    /// Keeps it from starting at login.
    fn disable(&self) -> Result<(), String>;
    /// Leaves it as it was.
    fn restore(&self, was: Was) -> Result<(), String>;
}

/// The TuiMessenger of a computer, and where UniChat's backend keeps its data.
pub(crate) struct Migration {
    pub(crate) old: Box<dyn OldService>,
    /// TuiMessenger's data folder, unless its service names another.
    pub(crate) from: PathBuf,
    /// The data folder of UniChat's backend.
    pub(crate) to: PathBuf,
}

/// What a move has done, so that it can be undone.
#[derive(Default)]
struct Done {
    /// The copy, before it is put in place.
    staged: Option<PathBuf>,
    /// Where the data that UniChat's backend had went.
    replaced: Option<PathBuf>,
    /// Where TuiMessenger's data went.
    backup: Option<PathBuf>,
    /// The copy is where UniChat's backend looks.
    placed: bool,
}

impl Migration {
    /// The one of this computer.
    pub(crate) fn system() -> Option<Self> {
        let set = |name| env::var_os(name).filter(|value| !value.is_empty());
        let data = set("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| Some(PathBuf::from(set("HOME")?).join(".local/share")))?;
        Some(Self {
            old: Box::new(Unit),
            from: data.join("tuimessenger"),
            to: data.join("unichat-backend"),
        })
    }

    fn source(&self) -> PathBuf {
        self.old.data_dir().unwrap_or_else(|| self.from.clone())
    }

    /// There is data of TuiMessenger to move. Once moved, the backup stands for
    /// it: what TuiMessenger starts over with is not to replace the accounts.
    pub(crate) fn is_possible(&self) -> bool {
        let from = self.source();
        from != self.to && from.join("store.db").is_file() && !has_backup(&from)
    }

    /// Moves it and logs in to UniChat's backend; the text says where the
    /// earlier data is. A move that fails leaves TuiMessenger as it was.
    pub(crate) fn run(&self, own: &OwnBackend) -> Result<(Session, String), String> {
        let failed = |reason: &str| format!("Nothing was moved from TuiMessenger. {reason}");
        if !self.is_possible() {
            return Err(failed("Its data is no longer there."));
        }
        let from = self.source();
        let was = self.old.state().map_err(|error| failed(&error))?;
        let mut done = Done::default();
        match self.move_data(own, &from, &mut done) {
            Ok(session) => {
                let backup = done.backup.unwrap_or_default();
                let note = format!(
                    "Moved from TuiMessenger, whose service is now off. Its data as it was is \
                     kept in {}: never run a backend on it while UniChat uses these accounts.",
                    backup.display()
                );
                Ok((session, note))
            }
            Err(reason) => Err(match self.undo(own, &from, done, was) {
                Ok(None) => failed(&reason),
                Ok(Some(used)) => failed(&format!("{reason} {}", kept(&used))),
                Err(left) => format!("The move from TuiMessenger failed. {reason} {left}"),
            }),
        }
    }

    /// At no moment do both backends find the accounts where they look.
    fn move_data(&self, own: &OwnBackend, from: &Path, done: &mut Done) -> Result<Session, String> {
        self.old
            .stop()
            .map_err(|error| format!("TuiMessenger's service could not be stopped: {error}."))?;
        // Held to the end: whatever opens TuiMessenger meanwhile starts nothing.
        let _held = idle(
            from,
            "TuiMessenger is still running. Close it and try again.",
        )?;

        let staging = beside(&self.to, "incoming");
        if staging.exists() {
            // A copy left by a move that was cut short; the source is in place.
            fs::remove_dir_all(&staging).map_err(|error| not_copied(&error))?;
        }
        done.staged = Some(staging.clone());
        copy_folder(from, &staging, &[CLIENT, LOCK]).map_err(|error| not_copied(&error))?;

        own.stop_for_good().map_err(Trouble::text)?;
        let stamp = stamp();
        if self.to.exists() {
            let busy = "UniChat's backend is running outside its service. Stop it and try again.";
            let _theirs = idle(&self.to, busy)?;
            let replaced = beside(&self.to, &format!("replaced-{stamp}"));
            rename(&self.to, &replaced)?;
            done.replaced = Some(replaced);
        }
        self.old
            .disable()
            .map_err(|error| format!("TuiMessenger's service could not be turned off: {error}."))?;
        let backup = beside(from, &format!("{BACKUP}-{stamp}"));
        rename(from, &backup)?;
        done.backup = Some(backup);
        rename(&staging, &self.to)?;
        done.staged = None;
        done.placed = true;

        own.adopt().map_err(Trouble::text)
    }

    /// Puts everything back, and says where a copy that was in place is kept:
    /// the backend may have received in it what TuiMessenger's data lacks. The
    /// error says what stays changed.
    fn undo(
        &self,
        own: &OwnBackend,
        from: &Path,
        done: Done,
        was: Was,
    ) -> Result<Option<PathBuf>, String> {
        let mut used = None;
        if done.placed {
            // TuiMessenger must not come back while the copy may be in use.
            let aside = beside(&self.to, &format!("failed-{}", stamp()));
            own.stop_for_good()
                .map_err(Trouble::text)
                .and_then(|()| rename(&self.to, &aside))
                .map_err(|error| {
                    let backup = done.backup.clone().unwrap_or_default();
                    format!(
                        "{error} TuiMessenger is left turned off and its data is in {}.",
                        backup.display()
                    )
                })?;
            used = Some(aside);
        }
        if let Some(staging) = done.staged {
            // What stays is private to the owner, and replaced by the next try.
            let _ = fs::remove_dir_all(staging);
        }
        // Each is put back whether or not the other can be.
        let data = done
            .backup
            .map_or(Ok(()), |backup| self.bring_back(&backup, from));
        let replaced = done
            .replaced
            .map_or(Ok(()), |replaced| rename(&replaced, &self.to));
        // The service only comes back over its own data.
        let service = data.and_then(|()| {
            self.old
                .restore(was)
                .map_err(|error| format!("TuiMessenger's service could not be restored: {error}."))
        });
        let mut left: Vec<String> = [service, replaced]
            .into_iter()
            .filter_map(Result::err)
            .collect();
        if left.is_empty() {
            return Ok(used);
        }
        left.extend(used.as_deref().map(kept));
        Err(left.join(" "))
    }

    /// Returns TuiMessenger's data from `backup` to `from`.
    fn bring_back(&self, backup: &Path, from: &Path) -> Result<(), String> {
        // Opened meanwhile, TuiMessenger makes itself an empty folder there.
        if from.exists() {
            self.old.stop().map_err(|error| {
                format!(
                    "TuiMessenger's service could not be stopped: {error}. Its data is in {}.",
                    backup.display()
                )
            })?;
            rename(
                from,
                &beside(from, &format!("made-during-move-{}", stamp())),
            )?;
        }
        rename(backup, from)
    }
}

/// Where the copy that a failed move had put in place went.
fn kept(used: &Path) -> String {
    format!(
        "The copy that UniChat's backend was given is kept in {}: do not run a backend on it.",
        used.display()
    )
}

/// Whether a move already set the data of `folder` aside.
fn has_backup(folder: &Path) -> bool {
    let (Some(parent), Some(name)) = (folder.parent(), folder.file_name()) else {
        return false;
    };
    let prefix = format!("{}.{BACKUP}-", name.to_string_lossy());
    fs::read_dir(parent).is_ok_and(|entries| {
        entries
            .flatten()
            .any(|entry| entry.file_name().to_string_lossy().starts_with(&prefix))
    })
}

/// Takes the locks of the backend and of the terminal client of `folder`.
fn idle(folder: &Path, busy: &str) -> Result<Vec<File>, String> {
    let mut locks = vec![folder.join(LOCK)];
    let client = folder.join(CLIENT);
    if client.is_dir() {
        locks.push(client.join("lock"));
    }
    locks
        .iter()
        .map(|path| match lock_file(path) {
            Ok(Some(lock)) => Ok(lock),
            Ok(None) => Err(busy.to_owned()),
            Err(error) => Err(format!("{} could not be locked: {error}.", path.display())),
        })
        .collect()
}

/// The time, to tell the folders that a move sets aside apart.
fn stamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// `path` with `.suffix` added to its name.
fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".");
    name.push(suffix);
    name.into()
}

fn rename(from: &Path, to: &Path) -> Result<(), String> {
    fs::rename(from, to).map_err(|error| {
        format!(
            "{} could not be moved to {}: {error}.",
            from.display(),
            to.display()
        )
    })
}

fn not_copied(error: &std::io::Error) -> String {
    format!("The data could not be copied: {error}.")
}

/// TuiMessenger's service as systemd's user manager runs it.
struct Unit;

impl OldService for Unit {
    fn data_dir(&self) -> Option<PathBuf> {
        data_argument(&systemd::command(UNIT)?)
    }

    fn state(&self) -> Result<Was, String> {
        let file = systemd::file_state(UNIT);
        Ok(Was {
            running: systemd::is_running(UNIT)?,
            at_login: file.is_some_and(|state| state.starts_with("enabled")),
        })
    }

    fn stop(&self) -> Result<(), String> {
        systemd::stop(UNIT)
    }

    fn disable(&self) -> Result<(), String> {
        match systemd::file_state(UNIT) {
            Some(_) => systemd::set_enabled(UNIT, false),
            None => Ok(()),
        }
    }

    fn restore(&self, was: Was) -> Result<(), String> {
        if was.at_login {
            systemd::set_enabled(UNIT, true)?;
        }
        if was.running {
            systemd::start(UNIT)?;
        }
        Ok(())
    }
}

/// The value of `-data` in a command, written as Go's flags accept it.
fn data_argument(command: &[String]) -> Option<PathBuf> {
    let mut arguments = command.iter().skip(1);
    while let Some(argument) = arguments.next() {
        let Some(flag) = argument.strip_prefix('-') else {
            continue;
        };
        let flag = flag.strip_prefix('-').unwrap_or(flag);
        if flag == "data" {
            return arguments.next().map(PathBuf::from);
        }
        if let Some(value) = flag.strip_prefix("data=") {
            return Some(value.into());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_data_folder_is_read_from_the_command_of_the_service() {
        let command = |arguments: &[&str]| -> Vec<String> {
            arguments.iter().map(|text| (*text).to_owned()).collect()
        };
        for arguments in [
            &["tuimessenger", "-data", "/data"][..],
            &["tuimessenger", "--data", "/data"],
            &["tuimessenger", "-debug", "-data=/data"],
        ] {
            let found = data_argument(&command(arguments));
            assert_eq!(found, Some("/data".into()), "{arguments:?}");
        }
        for arguments in [&["-data"][..], &["tuimessenger", "-database", "/x"], &[]] {
            assert_eq!(data_argument(&command(arguments)), None, "{arguments:?}");
        }
    }
}
