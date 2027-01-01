//! The profiles in the sidebar: chips to switch between them, as ZapFast's
//! filters, and the dialog that edits one.

use std::{io, path::PathBuf};

use eframe::egui::{
    Align, Button, Color32, Context, CornerRadius, Frame, Id, Layout, Margin, Modal, Rect,
    Response, RichText, Role, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, TextFormat, Ui,
    WidgetInfo, pos2,
    text::{LayoutJob, TextWrapping},
    vec2,
};
use unichat_core::{Conversation, ConversationId, ConversationList, Network, Profile, Profiles};
use unichat_store::{load_profiles, save_profiles};

use crate::startup::AtLogin;
use crate::{composer, icons, images::Images, search, settings, sidebar, theme};

/// The chip that shows every conversation, so no profile can be called it.
const ALL: &str = "All";
const CHIP_HEIGHT: f32 = 28.0;
const DIALOG_WIDTH: f32 = 420.0;
/// The height of a chat in the dialog.
const CHAT_ROW: f32 = 38.0;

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
    /// What the list of chats is searched for.
    search: String,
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
        let colors = theme::colors(ui.visuals());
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
            ui.label(RichText::new(error).color(colors.warning));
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
        let (mut edit, mut add) = (None, false);
        settings::card(ui, "Profiles", |ui| {
            ui.add_enabled_ui(!self.damaged, |ui| {
                for (at, profile) in self.profiles.list.iter().enumerate() {
                    let title = (profile.name.as_str(), settings::Titled::ByItself);
                    settings::row(ui, title, &[], 30.0, Sense::hover(), |ui| {
                        let name = format!("Edit {}", profile.name);
                        if icons::button(ui, icons::PENCIL, &name, 30.0).clicked() {
                            edit = Some(at);
                        }
                    });
                    settings::divider(ui);
                }
                let margin = Margin::symmetric(14, 6);
                Frame::new().inner_margin(margin).show(ui, |ui| {
                    add = ui.button("New profile").clicked();
                });
            });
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
                search: String::new(),
            });
        }
    }

    /// Opens the dialog on a new profile.
    fn start_new(&mut self) {
        self.editor = Some(Editor {
            at: None,
            draft: Profile::default(),
            confirming_delete: false,
            search: String::new(),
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
    pub(crate) fn show_editor(
        &mut self,
        ctx: &Context,
        conversations: &ConversationList,
        images: &mut Images,
    ) {
        let colors = theme::colors(&ctx.global_style().visuals);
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
        let chat_search = Id::unique("profile chats");
        // Before the dialog, which would close on the same Esc.
        search::escape(ctx, chat_search, &mut editor.search);
        let frame = Frame::new()
            .fill(colors.sidebar)
            .stroke(Stroke::new(1.0, colors.outline))
            .corner_radius(theme::DIALOG_RADIUS)
            .inner_margin(Margin::same(22));
        let screen = ctx.content_rect().size();
        let modal = Modal::new(Id::unique("profile"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width((screen.x - 32.0).min(DIALOG_WIDTH) - 44.0);
                ui.spacing_mut().item_spacing.y = 10.0;
                ui.spacing_mut().button_padding = vec2(14.0, 6.0);
                settings::control_visuals(ui.visuals_mut());
                let title = if editor.at.is_some() {
                    "Edit profile"
                } else {
                    "New profile"
                };
                let title = RichText::new(title).font(theme::semibold(18.0));
                ui.label(title.color(colors.text));
                // In a low window the fields scroll, and the buttons stay.
                ScrollArea::vertical()
                    .id_salt("profile fields")
                    .max_height((screen.y - 150.0).max(80.0))
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        name_field(ui, &mut editor.draft.name);
                        if taken {
                            ui.label(RichText::new("That name is taken.").color(colors.warning));
                        }
                        hint(ui, "Every chat of these networks");
                        ui.horizontal(|ui| {
                            for (network, label) in [
                                (Network::WhatsApp, "WhatsApp"),
                                (Network::Telegram, "Telegram"),
                            ] {
                                network_chip(ui, &mut editor.draft.networks, network, label);
                            }
                        });
                        let chosen = editor.draft.conversations.len();
                        hint(ui, &format!("And these chats · {chosen} chosen"));
                        if chosen == 0 && editor.draft.networks.is_empty() {
                            hint(ui, "With nothing chosen, every chat.");
                        }
                        search::field(
                            ui,
                            chat_search,
                            &mut editor.search,
                            "Search chats",
                            "Search chats",
                            None,
                        );
                        // Shorter in a low window, so that the buttons stay on it.
                        let height = (screen.y - 420.0).clamp(2.0 * CHAT_ROW, 5.0 * CHAT_ROW);
                        let found = conversations.search(&editor.search);
                        chat_list(ui, &found, &mut editor.draft.conversations, images, height);
                    });
                let size = vec2(ui.available_width(), 1.0);
                let (line, _) = ui.allocate_exact_size(size, Sense::hover());
                ui.painter()
                    .hline(line.x_range(), line.center().y, (1.0, colors.line));
                ui.horizontal(|ui| {
                    if editor.at.is_some() {
                        let warned = |text| RichText::new(text).color(colors.warning);
                        if editor.confirming_delete {
                            delete = ui.button(warned("Confirm delete")).clicked();
                        } else if ui.button(warned("Delete profile")).clicked() {
                            editor.confirming_delete = true;
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let text = RichText::new("Save").color(colors.on_accent);
                        let button = Button::new(text).fill(colors.accent);
                        save = ui.add_enabled(valid, button).clicked();
                        cancel = ui.button("Cancel").clicked();
                    });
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
    let count = (unread > 0).then(|| unread.to_string());
    let response = pill(ui, name, count.as_deref(), selected);
    response.widget_info(|| {
        let label = if unread > 0 {
            format!("Profile {name}, {unread} unread")
        } else {
            format!("Profile {name}")
        };
        WidgetInfo::selected(Role::Button, true, selected, label)
    });
    response
}

/// A pill that takes a whole network into the profile.
fn network_chip(ui: &mut Ui, chosen: &mut Vec<Network>, network: Network, label: &str) {
    let mut on = chosen.contains(&network);
    let response = pill(ui, label, None, on);
    if response.clicked() {
        on = !on;
        set(chosen, &network, on);
    }
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, on, label));
}

/// Draws an outlined pill, its accent edge and faint fill telling it is chosen.
fn pill(ui: &mut Ui, text: &str, count: Option<&str>, selected: bool) -> Response {
    let colors = theme::colors(ui.visuals());
    let color = if selected { colors.accent } else { colors.text };
    let mut job = LayoutJob::default();
    let format = |font| TextFormat::simple(font, color);
    job.append(text, 0.0, format(theme::regular(13.0)));
    if let Some(count) = count {
        job.append(count, 6.0, format(theme::bold(13.0)));
    }
    let galley = ui.painter().layout_job(job);
    let size = vec2(galley.size().x + 24.0, CHIP_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if selected {
            colors.chip_selected
        } else if response.hovered() {
            colors.hovered
        } else {
            Color32::TRANSPARENT
        };
        let stroke = if response.has_focus() {
            Stroke::new(2.0, colors.accent)
        } else if selected {
            Stroke::new(1.0, colors.accent)
        } else {
            Stroke::new(1.0, colors.outline)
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
    let colors = theme::colors(ui.visuals());
    ui.label(
        RichText::new(text)
            .font(theme::regular(12.0))
            .color(colors.muted_text),
    );
}

/// The labelled field for the name of the profile.
fn name_field(ui: &mut Ui, value: &mut String) {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        hint(ui, "Name");
        let id = Id::unique("profile name");
        search::bar(ui, id, theme::CONTROL_RADIUS, 34.0, |ui| {
            let field = TextEdit::singleline(value)
                .id(id)
                .hint_text("For example, Work")
                .font(theme::regular(14.0))
                .frame(Frame::NONE)
                .desired_width(f32::INFINITY);
            let response = ui.add(field);
            composer::name(ui, &response, Role::TextInput, "Profile name");
        });
    });
}

/// The conversations that match the search, each with its checkbox. Only those
/// on screen are drawn.
fn chat_list(
    ui: &mut Ui,
    found: &[&Conversation],
    chosen: &mut Vec<ConversationId>,
    images: &mut Images,
    height: f32,
) {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        if found.is_empty() {
            hint(ui, "No chats match");
        }
        ScrollArea::vertical()
            .max_height(height)
            .min_scrolled_height(height)
            .auto_shrink([false, true])
            .show_rows(ui, CHAT_ROW, found.len(), |ui, visible| {
                for conversation in &found[visible] {
                    chat_row(ui, conversation, chosen, images);
                }
            });
    });
}

/// One chat of the list: avatar, name and checkbox, the whole of it clickable.
fn chat_row(
    ui: &mut Ui,
    conversation: &Conversation,
    chosen: &mut Vec<ConversationId>,
    images: &mut Images,
) {
    let colors = theme::colors(ui.visuals());
    let size = vec2(ui.available_width(), CHAT_ROW);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let mut on = chosen.contains(&conversation.id);
    if response.clicked() {
        on = !on;
        set(chosen, &conversation.id, on);
    }
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, on, &conversation.name));
    if !ui.is_rect_visible(rect) {
        return;
    }
    let face = sidebar::face(images, conversation);
    let painter = ui.painter();
    let radius = CornerRadius::same(theme::BUTTON_RADIUS);
    let lit = response.hovered() || response.has_focus();
    if lit {
        painter.rect_filled(rect, radius, colors.hovered);
    }
    let behind = if lit { colors.hovered } else { colors.sidebar };
    let avatar = pos2(rect.left() + 14.0, rect.center().y);
    sidebar::paint_avatar(painter, avatar, 14.0, conversation, face.as_ref(), behind);
    let tick = Rect::from_center_size(pos2(rect.right() - 11.0, rect.center().y), vec2(18.0, 18.0));
    let corner = CornerRadius::same(5);
    if on {
        painter.rect_filled(tick, corner, colors.accent);
        icons::paint(painter, tick.shrink(2.0), icons::CHECK, colors.on_accent);
    } else {
        let stroke = Stroke::new(1.0, colors.key_edge);
        painter.rect_stroke(tick, corner, stroke, StrokeKind::Inside);
    }
    let name = conversation.name.replace('\n', " ");
    let font = theme::regular(14.0);
    let mut job = LayoutJob::simple_singleline(name, font, colors.text);
    let left = rect.left() + 42.0;
    job.wrap = TextWrapping::truncate_at_width((tick.left() - 8.0 - left).max(0.0));
    let galley = painter.layout_job(job);
    painter.galley(
        pos2(left, rect.center().y - galley.size().y / 2.0),
        galley,
        colors.text,
    );
}

/// Keeps `value` in `chosen`, or out of it.
fn set<T: PartialEq + Clone>(chosen: &mut Vec<T>, value: &T, on: bool) {
    if !on {
        chosen.retain(|other| other != value);
    } else if !chosen.contains(value) {
        chosen.push(value.clone());
    }
}
