//! What the owner chose, kept between runs, and the page that shows it.

use std::{env, fs, io, path::PathBuf};

use eframe::egui::{Checkbox, RichText, Ui};

use crate::{startup::Startup, theme};

const RECEIPTS: &str = "send_read_receipts";
const TYPING: &str = "send_typing";
const NOTIFICATIONS: &str = "desktop_notifications";
const PREVIEW: &str = "notification_preview";

/// What a saved file says about telling others. A file from a version that did
/// not have the setting keeps the default; a damaged one tells nobody.
fn allowed(text: &str, name: &str) -> bool {
    let mut chosen = None;
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let Some((key, value)) = line.split_once('=') else {
            return false;
        };
        let (key, value) = (key.trim(), value.trim());
        if ![RECEIPTS, TYPING, NOTIFICATIONS, PREVIEW].contains(&key)
            || !["true", "false"].contains(&value)
        {
            return false;
        }
        if key == name {
            chosen = Some(value == "true");
        }
    }
    chosen.unwrap_or(!text.trim().is_empty())
}

pub(crate) struct Settings {
    /// `None` keeps them for this run only.
    path: Option<PathBuf>,
    pub(crate) send_read_receipts: bool,
    pub(crate) send_typing: bool,
    pub(crate) notifications: bool,
    /// Whether a notification says what the message says.
    pub(crate) notification_preview: bool,
    /// Starting at login; `None` where it cannot be offered.
    pub(crate) startup: Option<Startup>,
    /// Why the last change could not be saved.
    error: Option<String>,
}

impl Settings {
    /// Where the settings of the current user are kept.
    pub(crate) fn path() -> Option<PathBuf> {
        let config = env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| Some(PathBuf::from(env::var_os("HOME")?).join(".config")))?;
        Some(config.join("unichat").join("settings.conf"))
    }

    /// Where the profiles are kept: beside the settings.
    pub(crate) fn profiles_path(&self) -> Option<PathBuf> {
        self.path
            .as_ref()
            .map(|path| path.with_file_name("profiles.conf"))
    }

    /// Where the profile opened at login is kept: beside the settings.
    pub(crate) fn startup_path(&self) -> Option<PathBuf> {
        self.path
            .as_ref()
            .map(|path| path.with_file_name("startup.conf"))
    }

    /// Where the pinned conversations are kept: beside the settings.
    pub(crate) fn pins_path(&self) -> Option<PathBuf> {
        self.path
            .as_ref()
            .map(|path| path.with_file_name("pins.conf"))
    }

    pub(crate) fn load(path: Option<PathBuf>) -> Self {
        let saved = path.as_ref().map(fs::read_to_string);
        let allows = |name: &str| match &saved {
            Some(Ok(text)) => allowed(text, name),
            // When what was chosen cannot be read, nobody is told anything.
            Some(Err(error)) => error.kind() == io::ErrorKind::NotFound,
            None => true,
        };
        let (send_read_receipts, send_typing) = (allows(RECEIPTS), allows(TYPING));
        let (notifications, notification_preview) = (allows(NOTIFICATIONS), allows(PREVIEW));
        Self {
            path,
            send_read_receipts,
            send_typing,
            notifications,
            notification_preview,
            startup: None,
            error: None,
        }
    }

    fn save(&mut self) {
        let Some(path) = &self.path else {
            return;
        };
        let text = format!(
            "{RECEIPTS}={}\n{TYPING}={}\n{NOTIFICATIONS}={}\n{PREVIEW}={}\n",
            self.send_read_receipts,
            self.send_typing,
            self.notifications,
            self.notification_preview
        );
        let saved = path
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            // Written whole elsewhere first: a cut write must not be read.
            .and_then(|()| {
                let partial = path.with_extension("partial");
                fs::write(&partial, text)?;
                fs::rename(&partial, path)
            });
        self.error = saved
            .err()
            .map(|error| format!("The settings could not be saved: {error}"));
    }

    pub(crate) fn show<'a>(&mut self, ui: &mut Ui, profiles: impl Iterator<Item = &'a str>) {
        ui.heading(
            RichText::new("Settings")
                .font(theme::semibold(18.0))
                .color(theme::TEXT),
        );
        ui.separator();
        ui.add_space(8.0);
        ui.label(
            RichText::new("Privacy")
                .font(theme::semibold(14.0))
                .color(theme::ACCENT),
        );
        let receipts = ui.checkbox(&mut self.send_read_receipts, "Send read receipts");
        ui.label(
            RichText::new("Let people see when you read their messages.")
                .font(theme::regular(12.0))
                .color(theme::MUTED_TEXT),
        );
        if !self.send_read_receipts {
            // The backend tells no one, not even the owner's phone.
            ui.label(
                RichText::new("While off, chats read here stay unread on your phone.")
                    .font(theme::regular(12.0))
                    .color(theme::MUTED_TEXT),
            );
        }
        ui.add_space(8.0);
        let typing = ui.checkbox(&mut self.send_typing, "Show when you are typing");
        ui.add_space(12.0);
        ui.label(
            RichText::new("Notifications")
                .font(theme::semibold(14.0))
                .color(theme::ACCENT),
        );
        let notify = ui.checkbox(&mut self.notifications, "Desktop notifications");
        let preview = ui.add_enabled(
            self.notifications,
            Checkbox::new(&mut self.notification_preview, "Show message text"),
        );
        if receipts.changed() || typing.changed() || notify.changed() || preview.changed() {
            self.save();
        }
        if let Some(startup) = &mut self.startup {
            startup.show(ui, profiles);
        }
        if let Some(error) = &self.error {
            ui.label(RichText::new(error).color(theme::WARNING));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_setting_the_file_does_not_know_yet_keeps_its_default() {
        let directory = env::temp_dir().join(format!("unichat-older-{}", std::process::id()));
        let path = directory.join("settings.conf");
        fs::create_dir_all(&directory).unwrap();
        fs::write(&path, "send_read_receipts=false\n").unwrap();
        let settings = Settings::load(Some(path));
        assert!(!settings.send_read_receipts);
        assert!(settings.send_typing);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn a_damaged_file_tells_nobody_anything() {
        let directory = env::temp_dir().join(format!("unichat-damaged-{}", std::process::id()));
        let path = directory.join("settings.conf");
        fs::create_dir_all(&directory).unwrap();
        for text in ["", "send_read_receipts=fal", "send_read"] {
            fs::write(&path, text).unwrap();
            assert!(
                !Settings::load(Some(path.clone())).send_read_receipts,
                "{text:?}"
            );
        }
        fs::write(&path, "send_read_receipts=true\n").unwrap();
        assert!(Settings::load(Some(path.clone())).send_read_receipts);
        fs::remove_dir_all(directory).unwrap();
    }
}
