//! Desktop notifications, through the freedesktop service.

use std::sync::OnceLock;

use fastframe_notifications::{App, Client, Notification as Native};
use unichat_core::Notification;

pub(crate) trait Notifier: Send + Sync {
    fn notify(&self, notification: &Notification);
}

/// Notifies nobody: for tests, and until the window is given another.
pub(crate) struct Silent;

impl Notifier for Silent {
    fn notify(&self, _: &Notification) {}
}

#[derive(Default)]
pub(crate) struct Desktop {
    /// Started with the first notification; `None` without a service.
    client: OnceLock<Option<Client>>,
}

impl Notifier for Desktop {
    fn notify(&self, notification: &Notification) {
        let client = self
            .client
            .get_or_init(|| Client::new(App::new("unichat", "UniChat")).ok());
        if let Some(client) = client {
            let native = Native::new(&notification.title)
                .body(&notification.body)
                // One per conversation: the newest replaces the last.
                .key(notification.conversation_id.as_str());
            // One that cannot be shown is not worth interrupting for.
            let _ = client.show(native);
        }
    }
}
