//! Logging out: asked for in Settings, and done only once confirmed.

use eframe::egui::{Button, Context, Id, Modal, RichText, Ui};

use crate::theme;

#[derive(Default)]
pub(crate) struct Logout {
    /// The dialog is open.
    asking: bool,
}

impl Logout {
    /// The account group of Settings; `has_session` when there is one to end.
    pub(crate) fn show(&mut self, ui: &mut Ui, user: &str, has_session: bool) {
        ui.add_space(12.0);
        ui.label(
            RichText::new("Account")
                .font(theme::semibold(14.0))
                .color(theme::ACCENT),
        );
        ui.label(RichText::new(user).color(theme::TEXT));
        if has_session && ui.button("Log out…").clicked() {
            self.asking = true;
        }
    }

    /// Drops the question without an answer.
    pub(crate) fn close(&mut self) {
        self.asking = false;
    }

    /// The question; true once the owner answers that the session is to end.
    pub(crate) fn confirm(&mut self, ctx: &Context) -> bool {
        if !self.asking {
            return false;
        }
        let (mut log_out, mut cancel) = (false, false);
        let modal = Modal::new(Id::unique("log out")).show(ctx, |ui| {
            ui.set_width(300.0);
            ui.heading("Log out?");
            ui.label("You will need your password to log in again.");
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                cancel = ui.button("Cancel").clicked();
                let text = RichText::new("Log out").color(theme::ON_ACCENT);
                log_out = ui.add(Button::new(text).fill(theme::WARNING)).clicked();
            });
        });
        if log_out || cancel || modal.should_close() {
            self.asking = false;
        }
        log_out
    }
}
