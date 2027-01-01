//! The login form.

use eframe::egui::{
    Align, Button, CornerRadius, Frame, Id, Image, Key, Label, Layout, Margin, Response, RichText,
    ScrollArea, Sense, Stroke, TextEdit, TextureHandle, TextureOptions, Ui, Vec2,
    text_edit::TextEditState, vec2,
};
use unichat_core::Secret;

use crate::{accounts::Credentials, empty, icons, images, own_backend, search, theme};

/// The width of the card, its margins included.
const WIDTH: f32 = 380.0;
const MARGIN: i8 = 28;
const FIELD_HEIGHT: f32 = 36.0;
const EYE_SIDE: f32 = 28.0;
const ICON_SIDE: f32 = 56.0;

/// What the owner asks for from the form.
pub(crate) enum Asked {
    LogIn(Credentials),
    /// Connecting to the backend that UniChat runs.
    OwnBackend,
}

pub(crate) struct LoginForm {
    pub(crate) address: String,
    pub(crate) user: String,
    pub(crate) password: String,
    /// Why the owner sees the form, or why the last attempt failed.
    pub(crate) notice: Option<String>,
    /// A login is under way.
    pub(crate) busy: bool,
    /// UniChat has a backend of its own here.
    pub(crate) own_backend: bool,
    /// The form just appeared: its first empty field takes the focus.
    focus_first: bool,
    /// The password is shown as written.
    reveal: bool,
    /// The app's icon, once loaded.
    icon: Option<TextureHandle>,
}

impl Default for LoginForm {
    fn default() -> Self {
        Self {
            address: own_backend::ADDRESS.into(),
            user: String::new(),
            password: String::new(),
            notice: None,
            busy: false,
            own_backend: false,
            focus_first: false,
            reveal: false,
            icon: None,
        }
    }
}

impl LoginForm {
    /// The form is about to be shown again.
    pub(crate) fn appear(&mut self) {
        self.focus_first = true;
    }

    /// Draws the form and returns what is asked for when it is. The password
    /// leaves the form with the credentials, including its undo history.
    pub(crate) fn show(&mut self, ui: &mut Ui) -> Option<Asked> {
        let colors = theme::colors(ui.visuals());
        let mut submitted = false;
        let mut own = false;
        let mut password_field = None;
        // Scrolls in a window too low for the card.
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            empty::centred(ui, Id::unique("login"), |ui| {
                let width = ui.available_width().min(WIDTH);
                let column = Layout::top_down(Align::Min);
                ui.allocate_ui_with_layout(vec2(width, 0.0), column, |ui| {
                    let card = Frame::new()
                        .fill(colors.sidebar)
                        .stroke(Stroke::new(1.0, colors.line))
                        .corner_radius(theme::DIALOG_RADIUS)
                        .inner_margin(Margin::same(MARGIN));
                    card.show(ui, |ui| {
                        ui.set_width(width - 2.0 * f32::from(MARGIN) - 2.0);
                        ui.spacing_mut().item_spacing.y = 10.0;
                        self.show_title(ui);
                        ui.add_enabled_ui(!self.busy, |ui| {
                            let (address, user, password) = self.show_fields(ui);
                            let enter = ui.input(|input| input.key_pressed(Key::Enter));
                            submitted |= enter
                                && [&address, &user, &password]
                                    .iter()
                                    .any(|field| field.lost_focus());
                            password_field = Some(password.id);
                        });
                        if let Some(notice) = &self.notice {
                            show_notice(ui, notice);
                        }
                        let label = if self.busy { "Logging in…" } else { "Log in" };
                        submitted |= primary_button(ui, label, self.is_complete());
                        own = self.own_backend && self.show_own_backend(ui);
                    });
                });
            });
        });
        if !(own || submitted && self.is_complete()) {
            return None;
        }
        self.busy = true;
        self.reveal = false;
        self.notice = None;
        // Otherwise Ctrl+Z would bring the password back.
        if let Some(id) = password_field {
            TextEditState::default().store(ui.ctx(), id);
        }
        // What was typed goes with the form, whichever way it is left.
        let password = Secret::new(std::mem::take(&mut self.password));
        Some(if own {
            Asked::OwnBackend
        } else {
            Asked::LogIn(Credentials {
                address: self.address.trim().into(),
                user: self.user.trim().into(),
                password,
            })
        })
    }

    /// The icon, what the form is and what it connects to.
    fn show_title(&mut self, ui: &mut Ui) {
        let colors = theme::colors(ui.visuals());
        if self.icon.is_none() {
            let png = include_bytes!("../../../assets/unichat.png");
            // Twice the size drawn, for high-density screens.
            let picture = images::decode_source(png, 2 * ICON_SIDE as u32);
            self.icon = picture.map(|picture| {
                ui.ctx()
                    .load_texture("app icon", picture, TextureOptions::LINEAR)
            });
        }
        ui.vertical_centered(|ui| {
            if let Some(icon) = &self.icon {
                ui.add(Image::new(icon).fit_to_exact_size(Vec2::splat(ICON_SIDE)));
            }
            ui.label(
                RichText::new("Log in to your backend")
                    .font(theme::semibold(20.0))
                    .color(colors.text),
            );
            let text = "UniChat connects to a messaging backend on this computer.";
            let text = RichText::new(text).font(theme::regular(13.0));
            ui.add(Label::new(text.color(colors.muted_text)).wrap());
        });
    }

    /// The three fields, and the focus for the first empty one.
    fn show_fields(&mut self, ui: &mut Ui) -> (Response, Response, Response) {
        let id = |name| Id::unique(("login", name));
        let address = field(ui, id("Address"), "Address", &mut self.address, None);
        let user = field(ui, id("User"), "User", &mut self.user, None);
        let reveal = Some(&mut self.reveal);
        let password = field(ui, id("Password"), "Password", &mut self.password, reveal);
        if ui.is_enabled() && std::mem::take(&mut self.focus_first) {
            let values = [
                (&self.address, &address),
                (&self.user, &user),
                (&self.password, &password),
            ];
            if let Some((_, empty)) = values.iter().find(|(value, _)| value.is_empty()) {
                empty.request_focus();
            }
        }
        (address, user, password)
    }

    /// The button that needs no field filled in.
    fn show_own_backend(&self, ui: &mut Ui) -> bool {
        let colors = theme::colors(ui.visuals());
        let text = RichText::new("Connect to UniChat's backend")
            .font(theme::semibold(14.0))
            .color(colors.text);
        let button = Button::new(text)
            .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS))
            .min_size(vec2(ui.available_width(), 40.0));
        ui.vertical_centered(|ui| ui.add_enabled(!self.busy, button).clicked())
            .inner
    }

    fn is_complete(&self) -> bool {
        !self.busy
            && !self.address.trim().is_empty()
            && !self.user.trim().is_empty()
            && !self.password.is_empty()
    }
}

/// The button that submits, lit once it can be pressed.
pub(crate) fn primary_button(ui: &mut Ui, label: &str, enabled: bool) -> bool {
    let colors = theme::colors(ui.visuals());
    let (fill, color) = if enabled {
        (colors.accent, colors.on_accent)
    } else {
        (colors.control_hovered, colors.text)
    };
    let text = RichText::new(label).font(theme::semibold(14.0));
    let button = Button::new(text.color(color))
        .fill(fill)
        .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS))
        .min_size(vec2(ui.available_width(), 40.0));
    // Centres the text in the button.
    ui.vertical_centered(|ui| ui.add_enabled(enabled, button).clicked())
        .inner
}

/// Why the form is shown, or why the last attempt failed.
fn show_notice(ui: &mut Ui, notice: &str) {
    let colors = theme::colors(ui.visuals());
    ui.horizontal(|ui| {
        let (area, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
        icons::paint(ui.painter(), area, icons::ALERT, colors.warning);
        let text = RichText::new(notice).font(theme::regular(13.0));
        ui.add(Label::new(text.color(colors.warning)).wrap());
    });
}

/// A labelled text field; a password comes with `reveal`, and a button that
/// turns it.
pub(crate) fn field(
    ui: &mut Ui,
    id: Id,
    name: &str,
    value: &mut String,
    reveal: Option<&mut bool>,
) -> Response {
    let colors = theme::colors(ui.visuals());
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        let label = ui.label(
            RichText::new(name)
                .font(theme::regular(13.0))
                .color(colors.muted_text),
        );
        let mut drawn = None;
        search::bar(ui, id, theme::CONTROL_RADIUS, FIELD_HEIGHT, |ui| {
            let spacing = ui.spacing().item_spacing.x;
            let trailing = reveal.as_ref().map_or(0.0, |_| EYE_SIDE + spacing);
            let edit = TextEdit::singleline(value)
                .id(id)
                .password(reveal.as_ref().is_some_and(|shown| !**shown))
                .font(theme::regular(14.0))
                .frame(Frame::NONE)
                .desired_width((ui.available_width() - trailing).max(0.0));
            drawn = Some(ui.add(edit).labelled_by(label.id));
            if let Some(shown) = reveal {
                let (icon, action) = if *shown {
                    (icons::EYE_OFF, "Hide password")
                } else {
                    (icons::EYE, "Show password")
                };
                if icons::button(ui, icon, action, EYE_SIDE).clicked() {
                    *shown = !*shown;
                }
            }
        });
        drawn
    })
    .inner
    .expect("the bar draws its contents")
}
