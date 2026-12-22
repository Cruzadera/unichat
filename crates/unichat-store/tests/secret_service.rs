//! Runs against a real but disposable Secret Service. Use
//! `scripts/test-secret-store.sh`, which starts one on a private D-Bus
//! session, away from the user's own keyring.

use unichat_core::{Secret, SecretStore};
use unichat_store::SystemSecretStore;

#[test]
#[ignore = "needs the disposable keyring from scripts/test-secret-store.sh"]
fn a_session_is_saved_replaced_and_deleted() {
    assert_eq!(
        std::env::var("UNICHAT_DISPOSABLE_KEYRING").as_deref(),
        Ok("1"),
        "refusing to touch a keyring that is not disposable"
    );
    let store = SystemSecretStore;
    assert_eq!(store.load(), Ok(None));
    store.delete().unwrap();

    store.save(&Secret::new("first")).unwrap();
    store.save(&Secret::new("second")).unwrap();
    assert_eq!(store.load(), Ok(Some(Secret::new("second"))));

    store.delete().unwrap();
    assert_eq!(store.load(), Ok(None));
}
