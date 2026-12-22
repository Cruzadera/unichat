//! How the window opens and closes the owner's account.

use std::sync::{Mutex, PoisonError};

use unichat_core::{MessagingBackend, Secret, SecretStore};
use unichat_matrix::{LoginError, MatrixBackend, Session, login, logout};

use crate::synthetic::SyntheticBackend;

/// An open account, with its backend not started yet.
pub(crate) struct Account {
    pub(crate) user: String,
    pub(crate) backend: Box<dyn MessagingBackend>,
    /// Whether there is a session to log out of.
    pub(crate) has_session: bool,
    /// Something the owner should know, although the account works.
    pub(crate) notice: Option<String>,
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
}

/// Accounts of a Matrix backend, kept in the given secret store.
pub(crate) struct MatrixAccounts<S> {
    store: S,
    session: Mutex<Option<Session>>,
}

impl<S: SecretStore> MatrixAccounts<S> {
    pub(crate) fn new(store: S) -> Self {
        Self {
            store,
            session: Mutex::default(),
        }
    }

    fn open(&self, session: Session, notice: Option<String>) -> Account {
        let account = Account {
            user: session.user_id().into(),
            backend: Box::new(MatrixBackend::new(session.clone())),
            has_session: true,
            notice,
        };
        self.set_session(Some(session));
        account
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
        // One that cannot be read is replaced at the next login.
        let session = stored.as_ref().and_then(Session::from_secret);
        Ok(session.map(|session| self.open(session, None)))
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
                "The address must be an http address of this computer, such as http://127.0.0.1:8008"
                    .to_owned()
            }
            LoginError::Unavailable(reason) => format!("Could not reach the backend: {reason}"),
        })?;
        let notice = self
            .store
            .save(&session.to_secret())
            .err()
            .map(|error| format!("You will have to log in again next time: {error}"));
        Ok(self.open(session, notice))
    }

    fn log_out(&self) -> Result<(), String> {
        let session = self.set_session(None);
        let forgotten = self.forget();
        let ended = session.map_or(Ok(()), |session| logout(&session));
        forgotten?;
        ended.map_err(|error| {
            format!("Logged out here, but the backend may keep the session: {error}")
        })
    }

    fn forget(&self) -> Result<(), String> {
        self.set_session(None);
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
