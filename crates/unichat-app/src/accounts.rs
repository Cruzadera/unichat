//! How the window opens and closes the owner's account.

use std::sync::{Mutex, MutexGuard, PoisonError};

use unichat_core::{MessagingBackend, Secret, SecretStore};
use unichat_matrix::{LoginError, MatrixBackend, Session, login, logout};

use crate::{
    migrate::Migration,
    own_backend::{self, OwnBackend, Trouble},
    synthetic::SyntheticBackend,
};

/// Kept instead of a session on a computer with a backend of UniChat's own,
/// once the owner logs out or another backend ends one, so that UniChat does not
/// log in to its own unasked.
const LOGGED_OUT: &str = "logged out";

/// An open account, with its backend not started yet.
pub(crate) struct Account {
    pub(crate) user: String,
    pub(crate) backend: Box<dyn MessagingBackend>,
    /// Whether there is a session to log out of.
    pub(crate) has_session: bool,
    /// Something the owner should know, although the account works.
    pub(crate) notice: Option<String>,
    /// The account is of the backend that UniChat runs.
    pub(crate) own_backend: bool,
    /// TuiMessenger's data can be moved to that backend.
    pub(crate) can_migrate: bool,
    /// Why that backend did not come up, until it is reached.
    pub(crate) down: Option<String>,
}

pub(crate) struct Credentials {
    pub(crate) address: String,
    pub(crate) user: String,
    pub(crate) password: Secret,
}

/// Errors are texts for the owner. Every call may block.
pub(crate) trait Accounts: Send + Sync {
    /// Opens the account kept from an earlier run, if there is one.
    fn restore(&self) -> Result<Option<Account>, String>;

    fn log_in(&self, credentials: &Credentials) -> Result<Account, String>;

    /// Forgets the session and then ends it on the backend, so that it is gone
    /// from here even when the backend does not answer.
    fn log_out(&self) -> Result<(), String>;

    /// Forgets a session that the backend already ended.
    fn forget(&self) -> Result<(), String>;

    /// UniChat has a backend of its own here, which it can log in to.
    fn offers_own_backend(&self) -> bool {
        false
    }

    fn connect_own(&self) -> Result<Account, String> {
        Err("There is no backend of UniChat's here".into())
    }

    /// Restarts UniChat's own backend, which reads its settings only then.
    fn restart_backend(&self) -> Result<(), String> {
        Err("There is no backend of UniChat's here".into())
    }

    /// Moves TuiMessenger's data to UniChat's backend and opens it there.
    fn migrate(&self) -> Result<Account, String> {
        Err("There is nothing to move here".into())
    }
}

/// Accounts of a Matrix backend, kept in the given secret store.
pub(crate) struct MatrixAccounts<S> {
    store: S,
    session: Mutex<Option<Session>>,
    /// The backend of this computer that UniChat runs, if any.
    own: Option<OwnBackend>,
    /// The TuiMessenger of this computer, which can be moved to `own`.
    migration: Option<Migration>,
    /// Held while `own` is stopped or started, so that one call does not undo
    /// another's.
    service: Mutex<()>,
}

impl<S: SecretStore> MatrixAccounts<S> {
    pub(crate) fn new(store: S) -> Self {
        Self {
            store,
            session: Mutex::default(),
            own: None,
            migration: None,
            service: Mutex::default(),
        }
    }

    /// Runs `own` and logs in to it by itself.
    pub(crate) fn managing(mut self, own: OwnBackend) -> Self {
        self.own = Some(own);
        self
    }

    fn open(&self, session: Session, notice: Option<String>) -> Account {
        let account = Account {
            user: session.user_id().into(),
            backend: Box::new(MatrixBackend::new(session.clone())),
            has_session: true,
            notice,
            own_backend: self.own().is_some_and(|own| own.serves(&session)),
            can_migrate: self.own().is_some()
                && self.migration.as_ref().is_some_and(Migration::is_possible),
            down: None,
        };
        self.set_session(Some(session));
        account
    }

    /// Offers moving `migration` to UniChat's backend.
    pub(crate) fn moving_from(mut self, migration: Migration) -> Self {
        self.migration = Some(migration);
        self
    }

    /// The backend of UniChat's own, if this computer has it.
    fn own(&self) -> Option<&OwnBackend> {
        self.own.as_ref().filter(|own| own.is_installed())
    }

    /// Waits for whoever else is stopping or starting the backend.
    fn service(&self) -> MutexGuard<'_, ()> {
        self.service.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Keeps the session for next time and opens it.
    fn keep(&self, session: Session) -> Account {
        let notice = self
            .store
            .save(&session.to_secret())
            .err()
            .map(|error| format!("You will have to log in again next time: {error}"));
        self.open(session, notice)
    }

    fn set_session(&self, session: Option<Session>) -> Option<Session> {
        let mut current = self.session.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::replace(&mut *current, session)
    }
}

impl<S: SecretStore> Accounts for MatrixAccounts<S> {
    fn restore(&self) -> Result<Option<Account>, String> {
        let stored = self
            .store
            .load()
            .map_err(|error| format!("Could not look for a saved session: {error}"))?;
        let Some(stored) = stored else {
            // The first time, there is nothing for the owner to type.
            return self.own().map(|_| self.connect_own()).transpose();
        };
        // One that cannot be read is replaced at the next login.
        let Some(session) = Session::from_secret(&stored) else {
            return Ok(None);
        };
        let own = self.own().filter(|own| own.serves(&session));
        let trouble = own.and_then(|own| own.ensure_running().err());
        let mut account = self.open(session, None);
        match trouble {
            Some(Trouble::Down(text)) => account.down = Some(text),
            Some(Trouble::Unusable(text)) => account.notice = Some(text),
            None => {}
        }
        Ok(Some(account))
    }

    fn log_in(&self, credentials: &Credentials) -> Result<Account, String> {
        let session = login(
            &credentials.address,
            &credentials.user,
            &credentials.password,
        )
        .map_err(|error| match error {
            LoginError::WrongCredentials => "Wrong user or password".to_owned(),
            LoginError::UnsupportedAddress => {
                format!(
                    "The address must be an http address of this computer, such as {}",
                    own_backend::ADDRESS
                )
            }
            LoginError::Unavailable(reason) => format!("Could not reach the backend: {reason}"),
        })?;
        Ok(self.keep(session))
    }

    fn offers_own_backend(&self) -> bool {
        self.own().is_some()
    }

    fn connect_own(&self) -> Result<Account, String> {
        let own = self.own().ok_or("There is no backend of UniChat's here")?;
        let _service = self.service();
        let session = own.log_in().map_err(Trouble::text)?;
        Ok(self.keep(session))
    }

    fn restart_backend(&self) -> Result<(), String> {
        let own = self.own().ok_or("There is no backend of UniChat's here")?;
        let _service = self.service();
        own.restart().map_err(Trouble::text)
    }

    fn migrate(&self) -> Result<Account, String> {
        let (Some(own), Some(migration)) = (self.own(), &self.migration) else {
            return Err("There is nothing to move here".into());
        };
        let _service = self.service();
        let (session, note) = migration.run(own)?;
        let mut account = self.keep(session);
        account.notice = Some(match account.notice {
            Some(notice) => format!("{note} {notice}"),
            None => note,
        });
        Ok(account)
    }

    fn log_out(&self) -> Result<(), String> {
        // A restarting backend would not hear that the session ended.
        let _service = self.service();
        let session = self.set_session(None);
        // Replacing the session forgets it as well as deleting it does.
        let marked = self.own().is_some() && self.store.save(&Secret::new(LOGGED_OUT)).is_ok();
        let forgotten = if marked { Ok(()) } else { self.forget() };
        let ended = session.map_or(Ok(()), |session| logout(&session));
        forgotten?;
        ended.map_err(|error| {
            format!("Logged out here, but the backend may keep the session: {error}")
        })
    }

    fn forget(&self) -> Result<(), String> {
        let ended = self.set_session(None);
        // A session of another backend that ends is not answered by moving to
        // the one of UniChat's own, as deleting it would at the next opening.
        let elsewhere =
            ended.is_some_and(|session| self.own().is_some_and(|own| !own.serves(&session)));
        if elsewhere && self.store.save(&Secret::new(LOGGED_OUT)).is_ok() {
            return Ok(());
        }
        self.store
            .delete()
            .map_err(|error| format!("The saved session could not be deleted: {error}"))
    }
}

/// One account with invented conversations that needs no login.
pub(crate) struct SyntheticAccounts;

impl SyntheticAccounts {
    fn account() -> Account {
        Account {
            user: "Synthetic data".into(),
            backend: Box::new(SyntheticBackend::sample()),
            has_session: false,
            notice: None,
            own_backend: false,
            can_migrate: false,
            down: None,
        }
    }
}

impl Accounts for SyntheticAccounts {
    fn restore(&self) -> Result<Option<Account>, String> {
        Ok(Some(Self::account()))
    }

    fn log_in(&self, _: &Credentials) -> Result<Account, String> {
        Ok(Self::account())
    }

    fn log_out(&self) -> Result<(), String> {
        Ok(())
    }

    fn forget(&self) -> Result<(), String> {
        Ok(())
    }
}
