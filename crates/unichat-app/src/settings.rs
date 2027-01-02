//! What the owner chose, kept between runs, and the page that shows it.

use std::{env, fs, io, path::PathBuf};

use eframe::egui::{
    Align, Button, ComboBox, CornerRadius, Frame, Label, Layout, Rect, Response, RichText, Role,
    Sense, Stroke, StrokeKind, Ui, UiBuilder, Visuals, WidgetInfo, pos2, vec2,
};
use unichat_core::{Cue, RepeatLimit};

use crate::{composer, notify::Sound, startup::Startup, theme};

const RECEIPTS: &str = "send_read_receipts";
const TYPING: &str = "send_typing";
const NOTIFICATIONS: &str = "desktop_notifications";
const PREVIEW: &str = "notification_preview";
const GROUP_SOUNDS: &str = "group_sounds";
const MESSAGE_SOUND: &str = "message_sound";
const MENTION_SOUND: &str = "mention_sound";
const LIMIT_REPEATS: &str = "limit_repeats";
const THEME: &str = "theme";

const THEMES: [(ThemeChoice, &str, &str); 3] = [
    (ThemeChoice::System, "system", "System"),
    (ThemeChoice::Light, "light", "Light"),
    (ThemeChoice::Dark, "dark", "Dark"),
];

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

/// Light, dark, or as the desktop prefers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ThemeChoice {
    #[default]
    System,
    Light,
    Dark,
}

/// Whether `value` is one that `key` can have.
fn understood(key: &str, value: &str) -> bool {
    match key {
        RECEIPTS | TYPING | NOTIFICATIONS | PREVIEW | GROUP_SOUNDS => {
            ["true", "false"].contains(&value)
        }
        MESSAGE_SOUND | MENTION_SOUND => SOUNDS.iter().any(|(_, saved, _)| *saved == value),
        LIMIT_REPEATS => LIMITS.iter().any(|(_, saved, _)| *saved == value),
        THEME => THEMES.iter().any(|(_, saved, _)| *saved == value),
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

/// Between the edges of a card and what is in it.
const PADDING: f32 = 14.0;
/// The least height of a row of a card.
const ROW_HEIGHT: f32 = 40.0;
const SWITCH: eframe::egui::Vec2 = vec2(34.0, 20.0);

/// The buttons and lists of a card or a dialog, told apart from what is behind.
pub(crate) fn control_visuals(visuals: &mut Visuals) {
    let colors = theme::colors(visuals);
    let widgets = &mut visuals.widgets;
    let radius = CornerRadius::same(theme::BUTTON_RADIUS);
    let edge = Stroke::new(1.0, colors.key_edge);
    for (widget, stroke) in [
        (&mut widgets.inactive, Stroke::NONE),
        (&mut widgets.hovered, edge),
        (&mut widgets.active, edge),
        (&mut widgets.open, edge),
    ] {
        widget.bg_fill = colors.control_hovered;
        widget.weak_bg_fill = colors.control_hovered;
        widget.bg_stroke = stroke;
        widget.corner_radius = radius;
    }
}

/// A group of settings: its title and, under it, a card of rows.
pub(crate) fn card(ui: &mut Ui, title: &str, rows: impl FnOnce(&mut Ui)) {
    let colors = theme::colors(ui.visuals());
    ui.horizontal(|ui| {
        ui.add_space(4.0);
        ui.label(
            RichText::new(title)
                .font(theme::bold(12.0))
                .color(colors.accent),
        );
    });
    ui.add_space(4.0);
    Frame::new()
        .fill(colors.field)
        .corner_radius(theme::GROUP_RADIUS)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.spacing_mut().button_padding = vec2(12.0, 5.0);
            ui.spacing_mut().interact_size.y = 28.0;
            control_visuals(ui.visuals_mut());
            rows(ui);
        });
    ui.add_space(10.0);
}

/// The line between two rows of a card.
pub(crate) fn divider(ui: &mut Ui) {
    let colors = theme::colors(ui.visuals());
    let size = vec2(ui.available_width(), 1.0);
    let (line, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter()
        .hline(line.x_range(), line.center().y, (1.0, colors.outline));
}

/// Who tells a screen reader the title of a row.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Titled {
    /// A label of its own.
    ByItself,
    /// The control, which has it as its name: it is only painted.
    ByControl,
}

/// A row of a card: `title`, with the lines of `help` under it, and at the
/// right `control`, for which `room` points are kept.
pub(crate) fn row(
    ui: &mut Ui,
    (title, titled): (&str, Titled),
    help: &[&str],
    room: f32,
    sense: Sense,
    control: impl FnOnce(&mut Ui),
) -> Response {
    let colors = theme::colors(ui.visuals());
    let width = ui.available_width();
    let text_width = (width - 3.0 * PADDING - room).max(60.0);
    let layout = |text: &str, size, color| {
        ui.painter()
            .layout(text.into(), theme::regular(size), color, text_width)
    };
    let title = layout(title, 14.0, colors.text);
    let help: Vec<_> = help
        .iter()
        .map(|line| layout(line, 12.0, colors.muted_text))
        .collect();
    let text_height = title.size().y + help.iter().map(|line| line.size().y).sum::<f32>();
    let height = (text_height + 8.0).max(ROW_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), sense);

    let left = rect.left() + PADDING;
    let mut top = rect.center().y - text_height / 2.0;
    if titled == Titled::ByControl {
        ui.painter()
            .galley(pos2(left, top), title.clone(), colors.text);
        top += title.size().y;
    }
    let text = Rect::from_min_size(pos2(left, top), vec2(text_width, text_height));
    let mut lines = ui.new_child(UiBuilder::new().max_rect(text));
    let labelled = (titled == Titled::ByItself).then_some(title);
    for galley in labelled.into_iter().chain(help) {
        let area = Rect::from_min_size(pos2(left, top), galley.size());
        top = area.bottom();
        lines.put(area, Label::new(galley).selectable(false));
    }

    let right = rect.right() - PADDING;
    let area = Rect::from_min_max(pos2(right - room, rect.top()), pos2(right, rect.bottom()));
    let layout = Layout::right_to_left(Align::Center);
    control(&mut ui.new_child(UiBuilder::new().max_rect(area).layout(layout)));
    response
}

/// A row that turns `on` on and off; the whole of it is the switch.
pub(crate) fn switch(ui: &mut Ui, title: &str, help: &[&str], on: &mut bool) -> Response {
    let colors = theme::colors(ui.visuals());
    let enabled = ui.is_enabled();
    let title_of = (title, Titled::ByControl);
    let mut response = row(ui, title_of, help, SWITCH.x, Sense::click(), |_| {});
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, enabled, *on, title));
    let right = response.rect.right() - PADDING;
    let track = Rect::from_min_size(
        pos2(right - SWITCH.x, response.rect.center().y - SWITCH.y / 2.0),
        SWITCH,
    );
    let (fill, knob, at) = if *on {
        (colors.accent, colors.on_accent, track.right() - 10.0)
    } else {
        (
            colors.control_hovered,
            colors.muted_text,
            track.left() + 10.0,
        )
    };
    let painter = ui.painter();
    painter.rect_filled(track, CornerRadius::same(10), fill);
    painter.circle_filled(pos2(at, track.center().y), 7.0, knob);
    if response.has_focus() {
        let stroke = Stroke::new(1.5, colors.accent);
        let around = track.expand(3.0);
        painter.rect_stroke(around, CornerRadius::same(13), stroke, StrokeKind::Inside);
    }
    response
}

/// A list of `choices` named `label`; says whether another was chosen.
fn pick<T: Copy + PartialEq>(
    ui: &mut Ui,
    label: &str,
    value: &mut T,
    choices: &[(T, &str, &str)],
) -> bool {
    let before = *value;
    let shown = choices.iter().find(|(choice, _, _)| choice == value);
    let list = ComboBox::from_id_salt(label)
        .selected_text(shown.map_or("", |(_, _, shown)| shown))
        .show_ui(ui, |ui| {
            for (choice, _, name) in choices {
                ui.selectable_value(value, *choice, *name);
            }
        });
    ui.ctx()
        .accesskit_node_builder(list.response.id, |node| node.set_label(label));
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
    pub(crate) theme: ThemeChoice,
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
            theme: choice(text, THEME, &THEMES),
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
        if self.theme != ThemeChoice::default() {
            text += &format!("{THEME}={}\n", saved_as(&self.theme, &THEMES));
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

    /// Draws its groups of the page; returns a sound asked to be heard.
    pub(crate) fn show<'a>(
        &mut self,
        ui: &mut Ui,
        profiles: impl Iterator<Item = &'a str>,
    ) -> Option<Sound> {
        let colors = theme::colors(ui.visuals());
        let mut changed = false;
        card(ui, "Privacy", |ui| {
            // As seen on real chats: WhatsApp groups show the read even with
            // receipts off in the account; Telegram has no such setting.
            let mut help = vec![
                "With this on, chats read here are also marked as read on your phone.",
                "Your privacy settings in WhatsApp and Telegram still apply.",
                "With it on, people in groups and in Telegram chats can see that you \
                 read their messages.",
            ];
            if !self.send_read_receipts {
                // The backend tells no one, not even the owner's phone.
                help.push(
                    "While off, chats read here stay unread on your phone and no one is told.",
                );
            }
            let receipts = &mut self.send_read_receipts;
            changed |= switch(ui, "Send read receipts", &help, receipts).changed();
            divider(ui);
            let typing = &mut self.send_typing;
            changed |= switch(ui, "Show when you are typing", &[], typing).changed();
        });
        let mut heard = None;
        card(ui, "Notifications", |ui| {
            let notifications = &mut self.notifications;
            changed |= switch(ui, "Desktop notifications", &[], notifications).changed();
            ui.add_enabled_ui(self.notifications, |ui| {
                divider(ui);
                let preview = &mut self.notification_preview;
                changed |= switch(ui, "Show message text", &[], preview).changed();
                for (label, cue) in [
                    ("Message sound", Cue::Message),
                    ("Mention sound", Cue::Mention),
                ] {
                    divider(ui);
                    let title = (label, Titled::ByControl);
                    row(ui, title, &[], 210.0, Sense::hover(), |ui| {
                        // From the right: the button, then the list.
                        let sound = self.sound(cue);
                        let play = ui.add_enabled(sound.is_some(), Button::new("Play"));
                        let name = format!("Play {}", label.to_lowercase());
                        composer::name(ui, &play, Role::Button, &name);
                        if play.clicked() {
                            heard = sound;
                        }
                        let value = match cue {
                            Cue::Message => &mut self.message_sound,
                            Cue::Mention => &mut self.mention_sound,
                        };
                        changed |= pick(ui, label, value, &SOUNDS);
                    });
                }
                divider(ui);
                changed |= switch(
                    ui,
                    "Play sounds for group messages",
                    &["When off, only mentions and replies to you make a sound."],
                    &mut self.group_sounds,
                )
                .changed();
                divider(ui);
                let label = "Limit repeat notifications";
                row(
                    ui,
                    (label, Titled::ByControl),
                    &[
                        "After one notification, a chat stays quiet for 10 minutes. \
                       Reading it resets this. Mentions and replies to you still notify.",
                    ],
                    210.0,
                    Sense::hover(),
                    |ui| changed |= pick(ui, label, &mut self.limit_repeats, &LIMITS),
                );
            });
        });
        if changed {
            self.save();
        }
        if let Some(error) = &self.error {
            ui.add(Label::new(RichText::new(error).color(colors.warning)).wrap());
            ui.add_space(8.0);
        }
        if let Some(startup) = &mut self.startup {
            startup.show(ui, profiles);
        }
        let mut chosen = false;
        card(ui, "Appearance", |ui| {
            row(
                ui,
                ("Theme", Titled::ByControl),
                &[],
                140.0,
                Sense::hover(),
                |ui| {
                    chosen = pick(ui, "Theme", &mut self.theme, &THEMES);
                },
            );
        });
        if chosen {
            self.save();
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
    fn the_theme_is_kept_and_the_default_left_out() {
        let directory = env::temp_dir().join(format!("unichat-theme-{}", std::process::id()));
        let path = directory.join("settings.conf");
        let mut settings = Settings::load(Some(path.clone()));
        assert_eq!(settings.theme, ThemeChoice::System);
        settings.save();
        assert!(!fs::read_to_string(&path).unwrap().contains("theme"));
        for chosen in [ThemeChoice::Light, ThemeChoice::Dark] {
            settings.theme = chosen;
            settings.save();
            let kept = Settings::load(Some(path.clone()));
            assert_eq!(kept.theme, chosen);
            assert!(kept.send_read_receipts && kept.notifications);
        }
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
