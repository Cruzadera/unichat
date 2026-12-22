//! The login form.

use eframe::egui::{
    Align, Button, Key, Label, Layout, Margin, Response, RichText, TextEdit, Ui,
    text_edit::TextEditState, vec2,
};
use unichat_core::Secret;

use crate::{accounts::Credentials, theme};

/// Where TuiMessenger listens unless told otherwise.
const DEFAULT_ADDRESS: &str = "http://127.0.0.1:8008";
const WIDTH: f32 = 320.0;

pub(crate) struct LoginForm {
    pub(crate) address: String,
    pub(crate) user: String,
    pub(crate) password: String,
    /// Why the owner sees the form, or why the last attempt failed.
    pub(crate) notice: Option<String>,
    /// A login is under way.
    pub(crate) busy: bool,
}

impl Default for LoginForm {
    fn default() -> Self {
        Self {
            address: DEFAULT_ADDRESS.into(),
            user: String::new(),
            password: String::new(),
            notice: None,
            busy: false,
        }
    }
}

impl LoginForm {
    /// Draws the form and returns the credentials when they are submitted.
    /// The password leaves the form with them, including its undo history.
    pub(crate) fn show(&mut self, ui: &mut Ui) -> Option<Credentials> {
        let mut submitted = false;
        let mut password_field = None;
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() * 0.18).max(12.0));
            ui.allocate_ui_with_layout(vec2(WIDTH, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.label(
                    RichText::new("Log in to your backend")
                        .font(theme::semibold(20.0))
                        .color(theme::TEXT),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new("UniChat connects to a messaging backend on this computer.")
                        .color(theme::MUTED_TEXT),
                );
                ui.add_space(14.0);
                ui.add_enabled_ui(!self.busy, |ui| {
                    let address = field(ui, "Address", &mut self.address, false);
                    let user = field(ui, "User", &mut self.user, false);
                    let password = field(ui, "Password", &mut self.password, true);
                    let enter = ui.input(|input| input.key_pressed(Key::Enter));
                    submitted |= enter
                        && [&address, &user, &password]
                            .iter()
                            .any(|field| field.lost_focus());
                    password_field = Some(password.id);
                });
                if let Some(notice) = &self.notice {
                    ui.add(Label::new(RichText::new(notice).color(theme::WARNING)).wrap());
                    ui.add_space(8.0);
                }
                let label = if self.busy { "Logging in…" } else { "Log in" };
                let button = Button::new(
                    RichText::new(label)
                        .font(theme::semibold(14.0))
                        .color(theme::ON_ACCENT),
                )
                .fill(theme::ACCENT)
                .min_size(vec2(WIDTH, 36.0));
                // Centres the text in the button.
                ui.vertical_centered(|ui| {
                    submitted |= ui.add_enabled(self.is_complete(), button).clicked();
                });
            });
        });
        (submitted && self.is_complete()).then(|| {
            self.busy = true;
            // Otherwise Ctrl+Z would bring the password back.
            if let Some(id) = password_field {
                TextEditState::default().store(ui.ctx(), id);
            }
            self.notice = None;
            Credentials {
                address: self.address.trim().into(),
                user: self.user.trim().into(),
                password: Secret::new(std::mem::take(&mut self.password)),
            }
        })
    }

    fn is_complete(&self) -> bool {
        !self.busy
            && !self.address.trim().is_empty()
            && !self.user.trim().is_empty()
            && !self.password.is_empty()
    }
}

/// A labelled text field.
fn field(ui: &mut Ui, name: &str, value: &mut String, password: bool) -> Response {
    let label = ui.label(
        RichText::new(name)
            .font(theme::regular(13.0))
            .color(theme::MUTED_TEXT),
    );
    let response = ui
        .add(
            TextEdit::singleline(value)
                .password(password)
                .font(theme::regular(14.0))
                .margin(Margin::symmetric(10, 8))
                .desired_width(WIDTH),
        )
        .labelled_by(label.id);
    ui.add_space(8.0);
    response
}
