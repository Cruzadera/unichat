//! Starting at login, off unless the owner turns it on, and the profile opened
//! then. The desktop's autostart entry is the only record of the former; it
//! names no profile.

use std::{fs, io, path::PathBuf, sync::Arc};

use eframe::egui::{ComboBox, Label, RichText, Sense, Ui};
use fastframe_autostart::{Autostart, Start};

use crate::{settings, theme};

/// What the autostart entry runs UniChat with.
pub(crate) const ARGUMENT: &str = "--autostart";

/// The desktop's autostart entry.
pub(crate) trait LoginEntry: Send + Sync {
    fn is_on(&self) -> bool;
    fn set(&self, on: bool) -> io::Result<()>;
}

pub(crate) struct Desktop(Autostart);

impl Desktop {
    pub(crate) fn new() -> Self {
        let entry = Autostart::new(crate::instance::APP_ID, "UniChat");
        Self(entry.hidden_argument(ARGUMENT))
    }
}

impl LoginEntry for Desktop {
    fn is_on(&self) -> bool {
        self.0.state().start().is_some()
    }

    fn set(&self, on: bool) -> io::Result<()> {
        // The only way to pass the argument; the window still opens.
        self.0.set(on.then_some(Start::Hidden)).map(drop)
    }
}

/// The profile to show when started at login.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum AtLogin {
    #[default]
    LastUsed,
    All,
    Profile(String),
}

impl AtLogin {
    fn read(text: &str) -> Self {
        let text = text.trim_end_matches('\n');
        match text.strip_prefix("profile=") {
            Some(name) => Self::Profile(name.into()),
            None if text == "all" => Self::All,
            None => Self::LastUsed,
        }
    }

    fn written(&self) -> String {
        match self {
            Self::LastUsed => "last\n".into(),
            Self::All => "all\n".into(),
            Self::Profile(name) => format!("profile={name}\n"),
        }
    }

    fn label(&self) -> &str {
        match self {
            Self::LastUsed => "The one last used",
            Self::All => "All chats",
            Self::Profile(name) => name,
        }
    }
}

pub(crate) struct Startup {
    entry: Arc<dyn LoginEntry>,
    /// Where the choice of profile is kept.
    path: Option<PathBuf>,
    on: bool,
    pub(crate) profile: AtLogin,
    error: Option<String>,
}

impl Startup {
    pub(crate) fn load(entry: Arc<dyn LoginEntry>, path: Option<PathBuf>) -> Self {
        let saved = path.as_ref().and_then(|path| fs::read_to_string(path).ok());
        Self {
            on: entry.is_on(),
            profile: saved.map_or_else(AtLogin::default, |text| AtLogin::read(&text)),
            entry,
            path,
            error: None,
        }
    }

    fn turn(&mut self, on: bool) {
        self.error = self
            .entry
            .set(on)
            .err()
            .map(|error| format!("Starting at login could not be changed: {error}"));
        // What the desktop now says, whether or not it worked.
        self.on = self.entry.is_on();
    }

    fn choose(&mut self, profile: AtLogin) {
        self.profile = profile;
        let Some(path) = &self.path else {
            return;
        };
        let saved = path
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| fs::write(path, self.profile.written()));
        self.error = saved
            .err()
            .map(|error| format!("The profile could not be saved: {error}"));
    }

    /// Follows the chosen profile when it is renamed, and lets go of it when
    /// it is deleted.
    pub(crate) fn renamed(&mut self, old: &str, new: Option<String>) {
        if matches!(&self.profile, AtLogin::Profile(name) if name == old) {
            self.choose(new.map_or(AtLogin::LastUsed, AtLogin::Profile));
        }
    }

    pub(crate) fn show<'a>(&mut self, ui: &mut Ui, profiles: impl Iterator<Item = &'a str>) {
        let colors = theme::colors(ui.visuals());
        settings::card(ui, "Startup", |ui| {
            let mut on = self.on;
            if settings::switch(ui, "Start UniChat when you log in", &[], &mut on).changed() {
                self.turn(on);
            }
            let mut chosen = self.profile.clone();
            ui.add_enabled_ui(self.on, |ui| {
                settings::divider(ui);
                let label = "Profile opened then";
                let title = (label, settings::Titled::ByControl);
                settings::row(ui, title, &[], 200.0, Sense::hover(), |ui| {
                    let list = ComboBox::from_id_salt(label)
                        .selected_text(chosen.label())
                        .show_ui(ui, |ui| {
                            let named = profiles.map(|name| AtLogin::Profile(name.into()));
                            for option in [AtLogin::LastUsed, AtLogin::All].into_iter().chain(named)
                            {
                                let label = option.label().to_owned();
                                ui.selectable_value(&mut chosen, option, label);
                            }
                        });
                    ui.ctx()
                        .accesskit_node_builder(list.response.id, |node| node.set_label(label));
                });
            });
            if chosen != self.profile {
                self.choose(chosen);
            }
        });
        if let Some(error) = &self.error {
            ui.add(Label::new(RichText::new(error).color(colors.warning)).wrap());
            ui.add_space(8.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_reads_back_and_anything_else_keeps_the_last_used() {
        for choice in [
            AtLogin::LastUsed,
            AtLogin::All,
            AtLogin::Profile("all".into()),
            AtLogin::Profile("Work = focus ".into()),
        ] {
            assert_eq!(AtLogin::read(&choice.written()), choice);
        }
        assert_eq!(AtLogin::read("garbage"), AtLogin::LastUsed);
    }

    /// The real entry, in a configuration of its own: the test runs itself
    /// again, as the environment cannot be changed from within.
    #[test]
    fn the_desktop_entry_exists_only_while_turned_on() {
        const CHILD: &str = "UNICHAT_AUTOSTART_CHECK";
        if let Some(config) = std::env::var_os(CHILD) {
            let file = PathBuf::from(config).join("autostart/unichat.desktop");
            let entry = Desktop::new();
            assert!(!entry.is_on() && !file.exists());
            entry.set(true).unwrap();
            let written = fs::read_to_string(&file).unwrap();
            let exec = written.lines().find(|l| l.starts_with("Exec=")).unwrap();
            assert!(exec.contains(ARGUMENT), "{exec}");
            assert!(entry.is_on());
            entry.set(false).unwrap();
            assert!(!entry.is_on() && !file.exists());
            return;
        }
        let config = std::env::temp_dir().join(format!("unichat-login-{}", std::process::id()));
        fs::create_dir_all(&config).unwrap();
        let name = "startup::tests::the_desktop_entry_exists_only_while_turned_on";
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", name])
            .env(CHILD, &config)
            .env("XDG_CONFIG_HOME", &config)
            .status()
            .unwrap();
        assert!(status.success());
        fs::remove_dir_all(config).unwrap();
    }
}
