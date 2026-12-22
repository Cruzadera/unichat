//! UniChat-owned storage: the profiles, in a file, and the backend session, in
//! the desktop's Secret Service (KWallet or GNOME Keyring).

mod downloads;
mod pins;
mod profiles;
mod thumbnails;
mod tuimessenger;

use std::collections::HashMap;

use secret_service::{
    EncryptionType, Error,
    blocking::{Collection, Item, SecretService},
};
use unichat_core::{Secret, SecretStore, SecretStoreError};

pub use downloads::{Downloads, safe_name};
pub use pins::{load_pins, save_pins};
pub use profiles::{load_profiles, save_profiles};
pub use thumbnails::{Thumbnail, Thumbnails};
pub use tuimessenger::{Imported, read_profiles};

const LABEL: &str = "UniChat session";

/// Stores the session in the default collection of the Secret Service.
#[derive(Debug, Default)]
pub struct SystemSecretStore;

impl SystemSecretStore {
    /// Runs `action` on the unlocked default collection and UniChat's items in it.
    fn with_items<T>(
        &self,
        action: impl FnOnce(&Collection<'_>, &[Item<'_>]) -> Result<T, Error>,
    ) -> Result<T, SecretStoreError> {
        let run = || {
            // Encrypted, so that the secret does not cross the bus in the clear.
            let service = SecretService::connect(EncryptionType::Dh)?;
            let collection = service.get_default_collection()?;
            if collection.is_locked()? {
                collection.unlock()?;
            }
            let items = collection.search_items(attributes())?;
            action(&collection, &items)
        };
        run().map_err(|error| SecretStoreError(error.to_string()))
    }
}

fn attributes() -> HashMap<&'static str, &'static str> {
    HashMap::from([("application", "unichat"), ("type", "session")])
}

impl SecretStore for SystemSecretStore {
    fn load(&self) -> Result<Option<Secret>, SecretStoreError> {
        let bytes =
            self.with_items(|_, items| items.first().map(|item| item.get_secret()).transpose())?;
        bytes
            .map(|bytes| {
                String::from_utf8(bytes)
                    .map(Secret::new)
                    .map_err(|_| SecretStoreError("the stored session is not text".into()))
            })
            .transpose()
    }

    fn save(&self, secret: &Secret) -> Result<(), SecretStoreError> {
        self.with_items(|collection, _| {
            let replace = true;
            collection
                .create_item(
                    LABEL,
                    attributes(),
                    secret.expose().as_bytes(),
                    replace,
                    "text/plain",
                )
                .map(drop)
        })
    }

    fn delete(&self) -> Result<(), SecretStoreError> {
        self.with_items(|_, items| items.iter().try_for_each(Item::delete))
    }
}
