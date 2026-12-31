//! The backend the Fedora package installs as a user service: starting it,
//! restarting it after an update, and the password UniChat logs in to it with.

use std::{
    fmt::Write as _,
    fs::File,
    io::{self, Read, Write},
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use unichat_core::{Secret, SecretStore};
use unichat_matrix::{LoginError, ServerInfo, Session, login, server_info};
use unichat_store::SystemPasswordStore;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

/// Where `unichat-backend` listens unless told otherwise.
pub(crate) const ADDRESS: &str = "http://127.0.0.1:28008";
/// Its one user.
const USER: &str = "me";
/// The name it gives in `/versions`.
const NAME: &str = "unichat-backend";
const UNIT: &str = "unichat-backend.service";
/// The program the package installs, which its unit runs.
const PROGRAM: &str = "/usr/bin/unichat-backend";
/// How long it may take to answer once started, or to stop.
const PATIENCE: Duration = Duration::from_secs(20);
const PAUSE: Duration = Duration::from_millis(100);
const LOG_HINT: &str = "See: journalctl --user -u unichat-backend";

/// The user service and its program. Every call may block.
pub(crate) trait Service: Send + Sync {
    /// There is a packaged backend to run.
    fn is_installed(&self) -> bool;
    /// Starts it, unless it already runs.
    fn start(&self) -> Result<(), String>;
    /// Returns once it no longer runs.
    fn stop(&self) -> Result<(), String>;
    /// The version of the installed program, when it says.
    fn installed_version(&self) -> Option<String>;
    /// Sets the password clients log in with; the backend must not be running.
    fn set_password(&self, password: &Secret) -> Result<(), String>;
}

/// Why the backend cannot be used, as a text for the owner.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Trouble {
    /// It does not run or does not answer; it may still come up.
    Down(String),
    /// Something answers, or nothing can be done, until the owner acts.
    Unusable(String),
}

impl Trouble {
    pub(crate) fn text(self) -> String {
        match self {
            Self::Down(text) | Self::Unusable(text) => text,
        }
    }
}

pub(crate) struct OwnBackend {
    pub(crate) service: Box<dyn Service>,
    /// Where the password is kept.
    pub(crate) passwords: Box<dyn SecretStore>,
    pub(crate) address: String,
    pub(crate) patience: Duration,
}

impl OwnBackend {
    /// The one of this computer.
    pub(crate) fn system() -> Self {
        Self {
            service: Box::new(Systemd),
            passwords: Box::new(SystemPasswordStore),
            address: ADDRESS.into(),
            patience: PATIENCE,
        }
    }

    pub(crate) fn is_installed(&self) -> bool {
        self.service.is_installed()
    }

    /// Whether `session` is of this backend.
    pub(crate) fn serves(&self, session: &Session) -> bool {
        session.is_at(&self.address)
    }

    /// Starts the backend, or restarts one older than what is installed, and
    /// waits until it answers as one that UniChat can use.
    pub(crate) fn ensure_running(&self) -> Result<(), Trouble> {
        self.start()?;
        let mut info = self.answer()?;
        let installed = self.service.installed_version();
        if is_ours(&info) && installed.is_some() && info.version != installed {
            self.stop()?;
            self.start()?;
            info = self.answer()?;
        }
        if is_ours(&info) && info.pinned_messages {
            return Ok(());
        }
        Err(Trouble::Unusable(format!(
            "The backend at {} is not compatible with this UniChat. Update both and open it again.",
            self.address
        )))
    }

    /// Logs in with the kept password, setting a new one when there is none or
    /// it is refused.
    pub(crate) fn log_in(&self) -> Result<Session, Trouble> {
        let kept = self
            .passwords
            .load()
            .map_err(|error| unusable("Could not reach the keyring", error))?;
        if let Some(password) = kept {
            self.ensure_running()?;
            match login(&self.address, USER, &password) {
                Ok(session) => return Ok(session),
                Err(LoginError::WrongCredentials) => {}
                Err(error) => return Err(unusable("Could not log in to the backend", error)),
            }
        }
        let password = self.set_new_password()?;
        login(&self.address, USER, &password)
            .map_err(|error| unusable("Could not log in to the backend", error))
    }

    /// Keeps a new password, gives it to the backend and leaves it running.
    fn set_new_password(&self) -> Result<Secret, Trouble> {
        let password =
            new_password().map_err(|error| unusable("Could not make up a password", error))?;
        // Kept first: one that the backend never got is refused, and replaced.
        self.passwords
            .save(&password)
            .map_err(|error| unusable("Could not keep the password in the keyring", error))?;
        self.stop()?;
        // Its databases are not to be touched under a running backend.
        if server_info(&self.address).is_ok() {
            return Err(Trouble::Unusable(format!(
                "Something runs at {} outside the backend's service. Stop it and try again.",
                self.address
            )));
        }
        let set = self.service.set_password(&password);
        let running = self.ensure_running();
        set.map_err(|error| unusable("Could not set the backend's password", error))?;
        running.map(|()| password)
    }

    fn start(&self) -> Result<(), Trouble> {
        self.service.start().map_err(|error| {
            // systemd ends some of its messages with a period.
            let error = error.trim_end_matches('.');
            Trouble::Down(format!(
                "UniChat's backend could not be started: {error}. {LOG_HINT}"
            ))
        })
    }

    fn stop(&self) -> Result<(), Trouble> {
        self.service
            .stop()
            .map_err(|error| unusable("UniChat's backend could not be stopped", error))
    }

    /// What it says of itself, once it answers.
    fn answer(&self) -> Result<ServerInfo, Trouble> {
        let started = Instant::now();
        loop {
            match server_info(&self.address) {
                Ok(info) => return Ok(info),
                Err(_) if started.elapsed() < self.patience => thread::sleep(PAUSE),
                Err(_) => {
                    return Err(Trouble::Down(format!(
                        "UniChat's backend did not start. {LOG_HINT}"
                    )));
                }
            }
        }
    }
}

fn is_ours(info: &ServerInfo) -> bool {
    info.name.as_deref() == Some(NAME)
}

fn unusable(what: &str, error: impl std::fmt::Display) -> Trouble {
    Trouble::Unusable(format!("{what}: {error}"))
}

/// The service as systemd's user manager runs it.
struct Systemd;

impl Systemd {
    fn call<B>(method: &str, body: &B) -> zbus::Result<zbus::Message>
    where
        B: serde::Serialize + zbus::zvariant::DynamicType,
    {
        zbus::blocking::Connection::session()?.call_method(
            Some("org.freedesktop.systemd1"),
            "/org/freedesktop/systemd1",
            Some("org.freedesktop.systemd1.Manager"),
            method,
            body,
        )
    }

    /// `active`, `inactive`, `failed` and so on.
    fn state() -> zbus::Result<String> {
        let unit: OwnedObjectPath = Self::call("LoadUnit", &(UNIT,))?.body().deserialize()?;
        let reply = zbus::blocking::Connection::session()?.call_method(
            Some("org.freedesktop.systemd1"),
            unit.as_str(),
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &("org.freedesktop.systemd1.Unit", "ActiveState"),
        )?;
        let value: OwnedValue = reply.body().deserialize()?;
        Ok(String::try_from(value)?)
    }
}

impl Service for Systemd {
    fn is_installed(&self) -> bool {
        Path::new(PROGRAM).exists() && Self::call("GetUnitFileState", &(UNIT,)).is_ok()
    }

    fn start(&self) -> Result<(), String> {
        // One that failed too often is refused until forgiven.
        let _ = Self::call("ResetFailedUnit", &(UNIT,));
        Self::call("StartUnit", &(UNIT, "replace"))
            .map(drop)
            .map_err(|error| error.to_string())
    }

    fn stop(&self) -> Result<(), String> {
        let stopped = || -> zbus::Result<bool> {
            Ok(matches!(Self::state()?.as_str(), "inactive" | "failed"))
        };
        let run = || -> zbus::Result<()> {
            if stopped()? {
                return Ok(());
            }
            Self::call("StopUnit", &(UNIT, "replace")).map(drop)
        };
        run().map_err(|error| error.to_string())?;
        let started = Instant::now();
        while !stopped().map_err(|error| error.to_string())? {
            if started.elapsed() > PATIENCE {
                return Err("it did not stop".into());
            }
            thread::sleep(PAUSE);
        }
        Ok(())
    }

    fn installed_version(&self) -> Option<String> {
        let output = Command::new(PROGRAM).arg("version").output().ok()?;
        version_in(&String::from_utf8_lossy(&output.stdout)).map(str::to_owned)
    }

    fn set_password(&self, password: &Secret) -> Result<(), String> {
        set_password_with(Command::new(PROGRAM).arg("-password-stdin"), password)
    }
}

/// The version in `unichat-backend a0b659a, go1.27.0, linux/amd64`, where the
/// version itself may hold a comma.
fn version_in(output: &str) -> Option<&str> {
    let rest = output.trim().strip_prefix("unichat-backend ")?;
    rest.rsplitn(3, ", ").nth(2)
}

/// Gives the password to `command` on its standard input, never as an argument,
/// which every process could read.
fn set_password_with(command: &mut Command, password: &Secret) -> Result<(), String> {
    let mut run = || -> io::Result<_> {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()?;
        if let Some(mut input) = child.stdin.take() {
            writeln!(input, "{}", password.expose())?;
        }
        child.wait_with_output()
    };
    let output = run().map_err(|error| error.to_string())?;
    if output.status.success() {
        return Ok(());
    }
    let log = String::from_utf8_lossy(&output.stderr);
    let last = log.lines().rfind(|line| !line.trim().is_empty());
    Err(last.map_or_else(|| output.status.to_string(), str::to_owned))
}

/// 192 random bits, in hexadecimal.
fn new_password() -> io::Result<Secret> {
    let mut bytes = [0; 24];
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    let mut password = String::with_capacity(2 * bytes.len());
    for byte in bytes {
        // Writing to a string cannot fail.
        let _ = write!(password, "{byte:02x}");
    }
    Ok(Secret::new(password))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_installed_version_is_read_as_the_backend_announces_it() {
        for (output, version) in [
            (
                "unichat-backend a0b659a, go1.27.0, linux/amd64\n",
                "a0b659a",
            ),
            (
                "unichat-backend dev (76d9a89, 2026-11-08), go1.27.0, linux/amd64",
                "dev (76d9a89, 2026-11-08)",
            ),
        ] {
            assert_eq!(version_in(output), Some(version), "{output}");
        }
        assert_eq!(version_in("something else, go1.27.0, linux/amd64"), None);
    }

    #[test]
    fn the_password_goes_in_on_standard_input_and_a_failure_says_why() {
        let password = Secret::new("synthetic-password");
        let mut reads = Command::new("sh");
        reads.args(["-c", "read line && [ \"$line\" = synthetic-password ]"]);
        assert_eq!(set_password_with(&mut reads, &password), Ok(()));
        let mut fails = Command::new("sh");
        fails.args([
            "-c",
            "cat >/dev/null; echo starting >&2; echo 'no room' >&2; exit 1",
        ]);
        let error = set_password_with(&mut fails, &password).unwrap_err();
        assert_eq!(error, "no room");
    }

    #[test]
    fn each_new_password_is_long_and_different() {
        let (one, other) = (new_password().unwrap(), new_password().unwrap());
        assert_eq!(one.expose().len(), 48);
        assert_ne!(one.expose(), other.expose());
    }
}
