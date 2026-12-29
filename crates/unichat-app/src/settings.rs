//! What the owner chose, kept between runs, and the page that shows it.

use std::{env, fs, io, path::PathBuf};

use eframe::egui::{Checkbox, ComboBox, RichText, Ui};
use unichat_core::{Cue, RepeatLimit};

use crate::{notify::Sound, startup::Startup, theme};

const RECEIPTS: &str = "send_read_receipts";
const TYPING: &str = "send_typing";
const NOTIFICATIONS: &str = "desktop_notifications";
const PREVIEW: &str = "notification_preview";
const GROUP_SOUNDS: &str = "group_sounds";
const MESSAGE_SOUND: &str = "message_sound";
const MENTION_SOUND: &str = "mention_sound";
const LIMIT_REPEATS: &str = "limit_repeats";

const SOUNDS: [(SoundChoice, &str, &str); 3] = [
    (SoundChoice::Bundled, "bundled", "UniChat"),
    (SoundChoice::System, "system", "System default"),
    (SoundChoice::Off, "none", "None"),
];

const LIMITS: [(RepeatLimit, &str, &str); 4] = [
    (RepeatLimit::Off, "off", "Off"),
    (RepeatLimit::Direct, "direct", "Direct messages"),
    (RepeatLimit::Groups, "groups", "Groups"),
    (RepeatLimit::All, "all", "Direct messages and groups"),
];

/// Which sound a kind of message makes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SoundChoice {
    #[default]
    Bundled,
    System,
    Off,
}

/// Whether `value` is one that `key` can have.
fn understood(key: &str, value: &str) -> bool {
    match key {
        RECEIPTS | TYPING | NOTIFICATIONS | PREVIEW | GROUP_SOUNDS => {
            ["true", "false"].contains(&value)
        }
        MESSAGE_SOUND | MENTION_SOUND => SOUNDS.iter().any(|(_, saved, _)| *saved == value),
        LIMIT_REPEATS => LIMITS.iter().any(|(_, saved, _)| *saved == value),
        _ => false,
    }
}

/// What a saved file says of each setting; `None` when it is damaged.
fn parsed(text: &str) -> Option<Vec<(&str, &str)>> {
    let lines = text.lines().filter(|line| !line.trim().is_empty());
    lines
        .map(|line| {
            let (key, value) = line.split_once('=')?;
            let (key, value) = (key.trim(), value.trim());
            understood(key, value).then_some((key, value))
        })
        .collect()
}

/// What a saved file says about telling others. A file from a version that did
/// not have the setting keeps the default; a damaged one tells nobody.
fn allowed(text: &str, name: &str) -> bool {
    let Some(lines) = parsed(text) else {
        return false;
    };
    let chosen = lines.iter().rev().find(|(key, _)| *key == name);
    chosen.map_or(!text.trim().is_empty(), |(_, value)| *value == "true")
}

/// The value of `name` among `choices`, or the default one.
fn choice<T: Copy + Default>(text: &str, name: &str, choices: &[(T, &str, &str)]) -> T {
    let lines = parsed(text).unwrap_or_default();
    let chosen = lines.iter().rev().find(|(key, _)| *key == name);
    let found = chosen.and_then(|(_, value)| choices.iter().find(|(_, saved, _)| saved == value));
    found.map_or_else(T::default, |(value, _, _)| *value)
}

fn saved_as<T: PartialEq>(value: &T, choices: &[(T, &'static str, &str)]) -> &'static str {
    let found = choices.iter().find(|(choice, _, _)| choice == value);
    found.map_or("", |(_, saved, _)| saved)
}

/// A labelled list of `choices`; says whether another was chosen.
fn pick<T: Copy + PartialEq>(
    ui: &mut Ui,
    label: &str,
    value: &mut T,
    choices: &[(T, &str, &str)],
) -> bool {
    let before = *value;
    let shown = choices.iter().find(|(choice, _, _)| choice == value);
    ComboBox::from_label(label)
        .selected_text(shown.map_or("", |(_, _, shown)| shown))
        .show_ui(ui, |ui| {
            for (choice, _, name) in choices {
                ui.selectable_value(value, *choice, *name);
            }
        });
    *value != before
}

pub(crate) struct Settings {
    /// `None` keeps them for this run only.
    path: Option<PathBuf>,
    pub(crate) send_read_receipts: bool,
    pub(crate) send_typing: bool,
    pub(crate) notifications: bool,
    /// Whether a notification says what the message says.
    pub(crate) notification_preview: bool,
    /// Whether group messages that do not address the owner make a sound.
    pub(crate) group_sounds: bool,
    pub(crate) message_sound: SoundChoice,
    pub(crate) mention_sound: SoundChoice,
    pub(crate) limit_repeats: RepeatLimit,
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

    /// Where the last folder saved to is kept: beside the settings.
    pub(crate) fn save_folder_path(&self) -> Option<PathBuf> {
        self.path
            .as_ref()
            .map(|path| path.with_file_name("save-folder"))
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
        let group_sounds = allows(GROUP_SOUNDS);
        let text = saved.as_ref().and_then(|saved| saved.as_ref().ok());
        let text = text.map_or("", String::as_str);
        Self {
            group_sounds,
            message_sound: choice(text, MESSAGE_SOUND, &SOUNDS),
            mention_sound: choice(text, MENTION_SOUND, &SOUNDS),
            limit_repeats: choice(text, LIMIT_REPEATS, &LIMITS),
            path,
            send_read_receipts,
            send_typing,
            notifications,
            notification_preview,
            startup: None,
            error: None,
        }
    }

    /// The sound chosen for `cue`, if any.
    pub(crate) fn sound(&self, cue: Cue) -> Option<Sound> {
        let choice = match cue {
            Cue::Message => self.message_sound,
            Cue::Mention => self.mention_sound,
        };
        match choice {
            SoundChoice::Bundled => Some(Sound::Bundled(cue)),
            SoundChoice::System => Some(Sound::System),
            SoundChoice::Off => None,
        }
    }

    fn save(&mut self) {
        let Some(path) = &self.path else {
            return;
        };
        let mut text = format!(
            "{RECEIPTS}={}\n{TYPING}={}\n{NOTIFICATIONS}={}\n{PREVIEW}={}\n",
            self.send_read_receipts,
            self.send_typing,
            self.notifications,
            self.notification_preview
        );
        // The newer ones only once changed: an older UniChat takes a file it
        // does not understand for a damaged one.
        if !self.group_sounds {
            text += &format!("{GROUP_SOUNDS}=false\n");
        }
        for (name, sound) in [
            (MESSAGE_SOUND, self.message_sound),
            (MENTION_SOUND, self.mention_sound),
        ] {
            if sound != SoundChoice::default() {
                text += &format!("{name}={}\n", saved_as(&sound, &SOUNDS));
            }
        }
        if self.limit_repeats != RepeatLimit::default() {
            let limit = saved_as(&self.limit_repeats, &LIMITS);
            text += &format!("{LIMIT_REPEATS}={limit}\n");
        }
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

    /// Draws the page; returns a sound asked to be heard.
    pub(crate) fn show<'a>(
        &mut self,
        ui: &mut Ui,
        profiles: impl Iterator<Item = &'a str>,
    ) -> Option<Sound> {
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
        let mut heard = None;
        let mut changed = false;
        ui.add_enabled_ui(self.notifications, |ui| {
            for (label, cue) in [
                ("Message sound", Cue::Message),
                ("Mention sound", Cue::Mention),
            ] {
                ui.horizontal(|ui| {
                    let value = match cue {
                        Cue::Message => &mut self.message_sound,
                        Cue::Mention => &mut self.mention_sound,
                    };
                    changed |= pick(ui, label, value, &SOUNDS);
                    let sound = self.sound(cue);
                    let play = ui.add_enabled_ui(sound.is_some(), |ui| {
                        ui.button(format!("Play {}", label.to_lowercase()))
                    });
                    if play.inner.clicked() {
                        heard = sound;
                    }
                });
            }
            changed |= ui
                .checkbox(&mut self.group_sounds, "Play sounds for group messages")
                .changed();
            ui.label(
                RichText::new("When off, only mentions and replies to you make a sound.")
                    .font(theme::regular(12.0))
                    .color(theme::MUTED_TEXT),
            );
            changed |= pick(
                ui,
                "Limit repeat notifications",
                &mut self.limit_repeats,
                &LIMITS,
            );
            ui.label(
                RichText::new(
                    "After one notification, a chat stays quiet for 10 minutes. \
                     Reading it resets this. Mentions and replies to you still notify.",
                )
                .font(theme::regular(12.0))
                .color(theme::MUTED_TEXT),
            );
        });
        if changed
            || receipts.changed()
            || typing.changed()
            || notify.changed()
            || preview.changed()
        {
            self.save();
        }
        if let Some(startup) = &mut self.startup {
            startup.show(ui, profiles);
        }
        if let Some(error) = &self.error {
            ui.label(RichText::new(error).color(theme::WARNING));
        }
        heard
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
    fn sound_choices_are_kept_and_defaults_are_left_out() {
        let directory = env::temp_dir().join(format!("unichat-sounds-{}", std::process::id()));
        let path = directory.join("settings.conf");
        let mut settings = Settings::load(Some(path.clone()));
        settings.save();
        assert!(!fs::read_to_string(&path).unwrap().contains("sound"));
        settings.group_sounds = false;
        settings.message_sound = SoundChoice::System;
        settings.mention_sound = SoundChoice::Off;
        settings.limit_repeats = RepeatLimit::Groups;
        settings.save();
        let kept = Settings::load(Some(path));
        assert!(!kept.group_sounds && kept.notifications);
        assert_eq!(kept.message_sound, SoundChoice::System);
        assert_eq!(kept.mention_sound, SoundChoice::Off);
        assert_eq!(kept.limit_repeats, RepeatLimit::Groups);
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
