//! systemd's user manager, over D-Bus. Every call may block.

use std::{
    thread,
    time::{Duration, Instant},
};

use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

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
pub(crate) fn is_running(unit: &str) -> Result<bool, String> {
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

/// Has it start at login, or no longer.
pub(crate) fn set_enabled(unit: &str, enabled: bool) -> Result<(), String> {
    let change = || -> zbus::Result<()> {
        if enabled {
            call("EnableUnitFiles", &(&[unit][..], false, false))?;
        } else {
            call("DisableUnitFiles", &(&[unit][..], false))?;
        }
        call("Reload", &())?;
        Ok(())
    };
    change().map_err(|error| error.to_string())
}

/// The program it runs and its arguments.
pub(crate) fn command(unit: &str) -> Option<Vec<String>> {
    let value = property(unit, "org.freedesktop.systemd1.Service", "ExecStart").ok()?;
    let Value::Array(commands) = &*value else {
        return None;
    };
    let Value::Structure(first) = commands.iter().next()? else {
        return None;
    };
    let Value::Array(arguments) = first.fields().get(1)? else {
        return None;
    };
    let arguments = arguments.iter().map(|argument| match argument {
        Value::Str(text) => Some(text.to_string()),
        _ => None,
    });
    arguments.collect()
}
