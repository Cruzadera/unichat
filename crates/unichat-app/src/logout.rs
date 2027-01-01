//! Logging out: asked for in Settings, and done only once confirmed.

use eframe::egui::{Button, Context, Id, Modal, RichText, Sense, Ui};

use crate::{settings, theme};

#[derive(Default)]
pub(crate) struct Logout {
    /// The dialog is open.
    asking: bool,
}

impl Logout {
    /// The account group of Settings; `has_session` when there is one to end.
    pub(crate) fn show(&mut self, ui: &mut Ui, user: &str, has_session: bool) {
        let colors = theme::colors(ui.visuals());
        let help: &[&str] = if has_session {
            &["Asks for confirmation first."]
        } else {
            &[]
        };
        settings::card(ui, "Account", |ui| {
            let title = (user, settings::Titled::ByItself);
            settings::row(ui, title, help, 100.0, Sense::hover(), |ui| {
                let text = RichText::new("Log out…").color(colors.warning);
                if has_session && ui.button(text).clicked() {
                    self.asking = true;
                }
            });
        });
    }

    /// Drops the question without an answer.
    pub(crate) fn close(&mut self) {
        self.asking = false;
    }

    /// The question; true once the owner answers that the session is to end.
    pub(crate) fn confirm(&mut self, ctx: &Context, own_backend: bool) -> bool {
        let colors = theme::colors(&ctx.global_style().visuals);
        if !self.asking {
            return false;
        }
        let (mut log_out, mut cancel) = (false, false);
        let modal = Modal::new(Id::unique("log out")).show(ctx, |ui| {
            ui.set_width(300.0);
            ui.heading("Log out?");
            // UniChat keeps the password of its own backend.
            ui.label(if own_backend {
                "You can connect again from the login screen."
            } else {
                "You will need your password to log in again."
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                cancel = ui.button("Cancel").clicked();
                let text = RichText::new("Log out").color(colors.on_accent);
                log_out = ui.add(Button::new(text).fill(colors.warning)).clicked();
            });
        });
        if log_out || cancel || modal.should_close() {
            self.asking = false;
        }
        log_out
    }
}
