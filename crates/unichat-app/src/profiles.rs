//! The profiles in the sidebar: chips to switch between them, as ZapFast's
//! filters, and the dialog that edits one.

use std::{io, path::PathBuf};

use eframe::egui::{
    Button, Color32, Context, CornerRadius, Id, Modal, Response, RichText, Role, ScrollArea, Sense,
    Stroke, StrokeKind, TextEdit, TextFormat, Ui, WidgetInfo, text::LayoutJob, vec2,
};
use unichat_core::{Conversation, ConversationId, Network, Profile, Profiles};
use unichat_store::{load_profiles, save_profiles};

use crate::startup::AtLogin;
use crate::{icons, settings, theme};

/// The chip that shows every conversation, so no profile can be called it.
const ALL: &str = "All";
const CHIP_HEIGHT: f32 = 28.0;

pub(crate) struct ProfileBar {
    /// `None` keeps them for this run only.
    path: Option<PathBuf>,
    pub(crate) profiles: Profiles,
    editor: Option<Editor>,
    /// The last used one, while another stands in for it since login: that is
    /// what gets saved until the owner chooses.
    kept: Option<Option<String>>,
    /// A profile that was renamed, or deleted, and not yet told.
    renamed: Option<(String, Option<String>)>,
    error: Option<String>,
    /// The file could not be read: nothing is saved over it.
    damaged: bool,
}

struct Editor {
    /// The place of the profile being edited; `None` for a new one.
    at: Option<usize>,
    draft: Profile,
    confirming_delete: bool,
}

impl ProfileBar {
    pub(crate) fn load(path: Option<PathBuf>) -> Self {
        let loaded = path
            .as_deref()
            .map_or_else(|| Ok(Profiles::default()), load_profiles);
        let (profiles, error) = match loaded {
            Ok(profiles) => (profiles, None),
            Err(error) => (Profiles::default(), Some(error)),
        };
        Self {
            path,
            profiles,
            editor: None,
            kept: None,
            renamed: None,
            damaged: error.is_some(),
            error: error.map(|error| format!("The profiles could not be read: {error}")),
        }
    }

    pub(crate) fn names(&self) -> impl Iterator<Item = &str> {
        self.profiles
            .list
            .iter()
            .map(|profile| profile.name.as_str())
    }

    /// Changes what is shown, without remembering it as the owner's choice. A
    /// profile that is gone leaves the last used one.
    pub(crate) fn open_at_login(&mut self, choice: &AtLogin) {
        let last_used = self.profiles.active.clone();
        match choice {
            AtLogin::LastUsed => {}
            AtLogin::All => self.profiles.active = None,
            AtLogin::Profile(name) => {
                if self.profiles.list.iter().any(|p| p.name == *name) {
                    self.profiles.active = Some(name.clone());
                }
            }
        }
        if self.profiles.active != last_used {
            self.kept = Some(last_used);
        }
    }

    pub(crate) fn shows(&self, conversation: &Conversation) -> bool {
        self.profiles.shows(conversation)
    }

    pub(crate) fn is_filtering(&self) -> bool {
        self.profiles.active_profile().is_some()
    }

    pub(crate) fn is_editing(&self) -> bool {
        self.editor.is_some()
    }

    /// The row of chips.
    pub(crate) fn show(&mut self, ui: &mut Ui, conversations: &[Conversation]) {
        let mut switch = None;
        let mut edit = None;
        ScrollArea::horizontal().id_salt("profiles").show(ui, |ui| {
            ui.horizontal(|ui| {
                let active = self.profiles.active_profile().map(|p| p.name.as_str());
                if chip(ui, ALL, 0, active.is_none()).clicked() {
                    switch = Some(None);
                }
                for (at, profile) in self.profiles.list.iter().enumerate() {
                    let unread = conversations
                        .iter()
                        .filter(|c| c.unread_count > 0 && profile.shows(c))
                        .count();
                    let selected = active == Some(profile.name.as_str());
                    let response = chip(ui, &profile.name, unread, selected);
                    if response.clicked() {
                        // Choosing the chosen one returns to every chat.
                        switch = Some((!selected).then(|| profile.name.clone()));
                    }
                    response.context_menu(|ui| {
                        if ui.button("Edit profile").clicked() {
                            edit = Some(at);
                            ui.close();
                        }
                    });
                }
                let add = ui.add_enabled_ui(!self.damaged, |ui| {
                    icons::button(ui, icons::PLUS, "New profile", CHIP_HEIGHT)
                });
                if add.inner.clicked() {
                    self.start_new();
                }
            });
        });
        if let Some(error) = &self.error {
            ui.label(RichText::new(error).color(theme::WARNING));
        }
        if let Some(active) = switch {
            let mut profiles = self.profiles.clone();
            profiles.active = active;
            self.kept = None;
            // The view changes even when it cannot be remembered.
            self.save(&profiles);
            self.profiles = profiles;
        }
        if let Some(at) = edit {
            self.start_edit(at);
        }
    }

    /// The profiles group of Settings, which opens the same dialog.
    pub(crate) fn show_list(&mut self, ui: &mut Ui) {
        settings::section(ui, "Profiles");
        let (mut edit, mut add) = (None, false);
        ui.add_enabled_ui(!self.damaged, |ui| {
            for (at, profile) in self.profiles.list.iter().enumerate() {
                ui.horizontal(|ui| {
                    // The name in line with the button after it.
                    ui.set_min_height(30.0);
                    ui.label(RichText::new(&profile.name).color(theme::TEXT));
                    let name = format!("Edit {}", profile.name);
                    if icons::button(ui, icons::PENCIL, &name, 30.0).clicked() {
                        edit = Some(at);
                    }
                });
            }
            add = ui.button("New profile").clicked();
        });
        if let Some(at) = edit {
            self.start_edit(at);
        }
        if add {
            self.start_new();
        }
    }

    /// Opens the dialog on the profile at `at`.
    fn start_edit(&mut self, at: usize) {
        if !self.damaged {
            self.editor = Some(Editor {
                at: Some(at),
                draft: self.profiles.list[at].clone(),
                confirming_delete: false,
            });
        }
    }

    /// Opens the dialog on a new profile.
    fn start_new(&mut self) {
        self.editor = Some(Editor {
            at: None,
            draft: Profile::default(),
            confirming_delete: false,
        });
    }

    fn save(&mut self, profiles: &Profiles) -> bool {
        if self.damaged {
            return false;
        }
        let saved: io::Result<()> = self
            .path
            .as_deref()
            .map_or(Ok(()), |path| match &self.kept {
                None => save_profiles(path, profiles),
                Some(active) => {
                    let mut kept = profiles.clone();
                    kept.active.clone_from(active);
                    save_profiles(path, &kept)
                }
            });
        self.error = saved
            .as_ref()
            .err()
            .map(|error| format!("The profiles could not be saved: {error}"));
        saved.is_ok()
    }

    /// Adds the profiles whose name is not taken, and says how many. What is
    /// there is never replaced, nor the one in use changed.
    pub(crate) fn add(&mut self, new: Vec<Profile>) -> Result<usize, String> {
        if self.damaged {
            return Err("the profiles file cannot be read".into());
        }
        let mut profiles = self.profiles.clone();
        for profile in new {
            let taken = profile.name == ALL || profiles.list.iter().any(|p| p.name == profile.name);
            if !taken {
                profiles.list.push(profile);
            }
        }
        let added = profiles.list.len() - self.profiles.list.len();
        if added > 0 {
            if !self.save(&profiles) {
                return Err("the profiles could not be saved".into());
            }
            self.profiles = profiles;
        }
        Ok(added)
    }

    /// A rename or a deletion since the last call.
    pub(crate) fn take_renamed(&mut self) -> Option<(String, Option<String>)> {
        self.renamed.take()
    }

    /// The dialog, while a profile is being edited.
    pub(crate) fn show_editor(&mut self, ctx: &Context, conversations: &[Conversation]) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        let name = editor.draft.name.trim();
        let taken = name == ALL
            || self
                .profiles
                .list
                .iter()
                .enumerate()
                .any(|(at, p)| Some(at) != editor.at && p.name == name);
        let valid = !name.is_empty() && !taken;
        let mut save = false;
        let mut delete = false;
        let mut cancel = false;
        let modal = Modal::new(Id::unique("profile")).show(ctx, |ui| {
            ui.set_width(320.0);
            let title = if editor.at.is_some() {
                "Edit profile"
            } else {
                "New profile"
            };
            ui.heading(title);
            let field = TextEdit::singleline(&mut editor.draft.name)
                .hint_text("Name")
                .desired_width(f32::INFINITY);
            let response = ui.add(field);
            response.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, "Profile name"));
            ui.ctx()
                .accesskit_node_builder(response.id, |node| node.set_label("Profile name"));
            if taken {
                ui.label(RichText::new("That name is taken.").color(theme::WARNING));
            }
            ui.add_space(8.0);
            hint(ui, "Every chat of these networks.");
            ui.horizontal(|ui| {
                for (network, label) in [
                    (Network::WhatsApp, "WhatsApp"),
                    (Network::Telegram, "Telegram"),
                ] {
                    toggle(ui, &mut editor.draft.networks, &network, label);
                }
            });
            ui.add_space(8.0);
            hint(ui, "And these chats. With nothing chosen, every chat.");
            ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                for conversation in conversations {
                    let chosen: &mut Vec<ConversationId> = &mut editor.draft.conversations;
                    toggle(ui, chosen, &conversation.id, &conversation.name);
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                save = ui.add_enabled(valid, Button::new("Save")).clicked();
                cancel = ui.button("Cancel").clicked();
                if editor.at.is_some() {
                    if editor.confirming_delete {
                        delete = ui.button("Confirm delete").clicked();
                    } else if ui.button("Delete profile").clicked() {
                        editor.confirming_delete = true;
                    }
                }
            });
        });
        if save || delete {
            let mut profiles = self.profiles.clone();
            let mut draft = editor.draft.clone();
            draft.name = name_of(&draft);
            let was_active = editor
                .at
                .is_some_and(|at| profiles.active.as_ref() == Some(&profiles.list[at].name));
            // The name it had, and the one it has now.
            let old = editor.at.map(|at| profiles.list[at].name.clone());
            let new = (!delete).then(|| draft.name.clone());
            let kept = self.kept.clone();
            match &old {
                Some(old) if self.kept == Some(Some(old.clone())) => {
                    self.kept = Some(new.clone());
                }
                // A new profile is the owner's choice.
                None => self.kept = None,
                _ => {}
            }
            match editor.at {
                Some(at) if delete => {
                    profiles.list.remove(at);
                    if was_active {
                        profiles.active = None;
                    }
                }
                Some(at) => {
                    if was_active {
                        profiles.active = Some(draft.name.clone());
                    }
                    profiles.list[at] = draft;
                }
                // A new profile is shown at once.
                None => {
                    profiles.active = Some(draft.name.clone());
                    profiles.list.push(draft);
                }
            }
            if self.save(&profiles) {
                self.profiles = profiles;
                self.editor = None;
                self.renamed = old
                    .filter(|old| Some(old) != new.as_ref())
                    .map(|old| (old, new));
            } else {
                self.kept = kept;
            }
        } else if cancel || modal.should_close() {
            self.editor = None;
        }
    }
}

fn name_of(profile: &Profile) -> String {
    profile.name.trim().to_owned()
}

/// An outlined pill that chooses a profile, with its count of unread chats.
fn chip(ui: &mut Ui, name: &str, unread: usize, selected: bool) -> Response {
    let color = if selected { theme::ACCENT } else { theme::TEXT };
    let mut job = LayoutJob::default();
    let format = |font| TextFormat::simple(font, color);
    job.append(name, 0.0, format(theme::regular(13.0)));
    if unread > 0 {
        job.append(&unread.to_string(), 6.0, format(theme::bold(13.0)));
    }
    let galley = ui.painter().layout_job(job);
    let size = vec2(galley.size().x + 24.0, CHIP_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| {
        let label = if unread > 0 {
            format!("Profile {name}, {unread} unread")
        } else {
            format!("Profile {name}")
        };
        WidgetInfo::selected(Role::Button, true, selected, label)
    });
    if ui.is_rect_visible(rect) {
        let fill = if selected {
            theme::CHIP_SELECTED
        } else if response.hovered() {
            theme::HOVERED
        } else {
            Color32::TRANSPARENT
        };
        let stroke = if response.has_focus() {
            Stroke::new(2.0, theme::ACCENT)
        } else if selected {
            Stroke::new(1.0, theme::ACCENT)
        } else {
            Stroke::new(1.0, theme::OUTLINE)
        };
        let radius = CornerRadius::same(theme::CHIP_RADIUS);
        ui.painter()
            .rect(rect, radius, fill, stroke, StrokeKind::Inside);
        ui.painter()
            .galley(rect.center() - galley.size() / 2.0, galley, color);
    }
    response
}

fn hint(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .font(theme::regular(12.0))
            .color(theme::MUTED_TEXT),
    );
}

/// A checkbox that keeps `value` in `chosen`.
fn toggle<T: PartialEq + Clone>(ui: &mut Ui, chosen: &mut Vec<T>, value: &T, label: &str) {
    let mut on = chosen.contains(value);
    if ui.checkbox(&mut on, label).changed() {
        if on {
            chosen.push(value.clone());
        } else {
            chosen.retain(|other| other != value);
        }
    }
}
