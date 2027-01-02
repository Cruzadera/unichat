//! systemd's user manager, over D-Bus. Every call may block.

use std::{
    thread,
    time::{Duration, Instant},
};

use zbus::zvariant::{OwnedObjectPath, OwnedValue};

/// How long a unit may take to stop.
const PATIENCE: Duration = Duration::from_secs(20);
const PAUSE: Duration = Duration::from_millis(100);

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

fn property(unit: &str, interface: &str, name: &str) -> zbus::Result<OwnedValue> {
    let path: OwnedObjectPath = call("LoadUnit", &(unit,))?.body().deserialize()?;
    let reply = zbus::blocking::Connection::session()?.call_method(
        Some("org.freedesktop.systemd1"),
        path.as_str(),
        Some("org.freedesktop.DBus.Properties"),
        "Get",
        &(interface, name),
    )?;
    reply.body().deserialize()
}

/// `enabled`, `disabled` and so on; `None` when there is no such unit.
pub(crate) fn file_state(unit: &str) -> Option<String> {
    call("GetUnitFileState", &(unit,))
        .ok()?
        .body()
        .deserialize()
        .ok()
}

/// Whether it runs, or is about to again.
fn is_running(unit: &str) -> Result<bool, String> {
    state(unit)
        .map(|state| !matches!(state.as_str(), "inactive" | "failed"))
        .map_err(|error| error.to_string())
}

/// `active`, `inactive`, `failed` and so on.
fn state(unit: &str) -> zbus::Result<String> {
    let value = property(unit, "org.freedesktop.systemd1.Unit", "ActiveState")?;
    Ok(String::try_from(value)?)
}

/// Starts it, unless it already runs.
pub(crate) fn start(unit: &str) -> Result<(), String> {
    // One that failed too often is refused until forgiven.
    let _ = call("ResetFailedUnit", &(unit,));
    call("StartUnit", &(unit, "replace"))
        .map(drop)
        .map_err(|error| error.to_string())
}

/// Returns once it no longer runs.
pub(crate) fn stop(unit: &str) -> Result<(), String> {
    if !is_running(unit)? {
        return Ok(());
    }
    call("StopUnit", &(unit, "replace")).map_err(|error| error.to_string())?;
    let started = Instant::now();
    while is_running(unit)? {
        if started.elapsed() > PATIENCE {
            return Err("it did not stop".into());
        }
        thread::sleep(PAUSE);
    }
    Ok(())
}
