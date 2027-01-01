//! Whether the desktop prefers a light or a dark theme, as the XDG settings
//! portal tells it. The window system does not say on Linux.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

use eframe::egui::{Context, Theme};
use zbus::{
    blocking::{Connection, Proxy},
    zvariant::{OwnedValue, Value},
};

const NAMESPACE: &str = "org.freedesktop.appearance";
const KEY: &str = "color-scheme";

/// What the desktop prefers: dark until it says otherwise.
#[derive(Clone, Default)]
pub(crate) struct DesktopTheme(Arc<AtomicBool>);

impl DesktopTheme {
    pub(crate) fn get(&self) -> Theme {
        if self.0.load(Ordering::Relaxed) {
            Theme::Light
        } else {
            Theme::Dark
        }
    }

    pub(crate) fn set(&self, theme: Theme) {
        self.0.store(theme == Theme::Light, Ordering::Relaxed);
    }

    /// Follows the desktop from now on, repainting `ctx` on each change.
    pub(crate) fn watch(ctx: &Context) -> Self {
        let desktop = Self::default();
        let (seen, ctx) = (desktop.clone(), ctx.clone());
        thread::spawn(move || {
            // A desktop without the portal prefers nothing: dark it stays.
            let _ = follow(|theme| {
                seen.set(theme);
                ctx.request_repaint();
            });
        });
        desktop
    }
}

/// Tells `changed` what the desktop prefers, now and on every change.
fn follow(changed: impl Fn(Theme)) -> zbus::Result<()> {
    let connection = Connection::session()?;
    let portal = Proxy::new(
        &connection,
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.Settings",
    )?;
    // Listens before asking, so that no change is lost in between.
    let changes = portal.receive_signal_with_args("SettingChanged", &[(0, NAMESPACE), (1, KEY)])?;
    let now: zbus::Result<OwnedValue> = portal.call("Read", &(NAMESPACE, KEY));
    if let Some(theme) = now.ok().and_then(|value| preferred(&value)) {
        changed(theme);
    }
    for change in changes {
        let (_, _, value): (String, String, OwnedValue) = change.body().deserialize()?;
        if let Some(theme) = preferred(&value) {
            changed(theme);
        }
    }
    Ok(())
}

/// What a `color-scheme` value of the portal asks for: 1 is dark, 2 light and
/// 0 no preference, which GNOME says of its light style.
fn preferred(value: &Value<'_>) -> Option<Theme> {
    match value {
        // `Read` wraps the value in one more variant than the signal does.
        Value::Value(inner) => preferred(inner),
        Value::U32(1) => Some(Theme::Dark),
        Value::U32(_) => Some(Theme::Light),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_portal_asks_for_dark_with_one_and_for_light_otherwise() {
        assert_eq!(preferred(&Value::U32(1)), Some(Theme::Dark));
        for light in [0, 2] {
            assert_eq!(preferred(&Value::U32(light)), Some(Theme::Light));
        }
        let wrapped = Value::Value(Box::new(Value::U32(2)));
        assert_eq!(preferred(&wrapped), Some(Theme::Light));
        assert_eq!(preferred(&Value::from("prefer-dark")), None);
    }
}
