//! The "Connected accounts" of Settings: how each chat network is, and
//! disconnecting its account.

use std::collections::BTreeSet;

use eframe::egui::{Button, Context, Id, Modal, RichText, Role, Sense, Ui};
use unichat_core::{ChatNetwork, DomainEvent, MessagingBackend, NetworkAccount, NetworkSetup};

use super::{BROKEN, reload, title, warning};
use crate::{composer, settings, theme};

#[derive(Default)]
pub(super) struct Connected {
    /// The network and account that may be disconnected once confirmed.
    asking: Option<(String, String)>,
    /// The networks whose account is being disconnected.
    leaving: BTreeSet<String>,
    /// The network whose account was not disconnected, and why.
    refused: Option<(String, String)>,
}

impl Connected {
    pub(super) fn apply(&mut self, backend: &dyn MessagingBackend, event: &DomainEvent) {
        match event {
            DomainEvent::AccountDisconnected { network, .. } => {
                self.leaving.remove(network);
                reload(backend);
            }
            DomainEvent::NetworkFailed { network, error } if self.leaving.remove(network) => {
                self.refused = Some((network.clone(), error.to_string()));
                // The account may no longer be what is shown.
                reload(backend);
            }
            _ => {}
        }
    }

    /// Drops the question about disconnecting without an answer.
    pub(super) fn close(&mut self) {
        self.asking = None;
    }

    /// The card of Settings; true when the screen to connect was asked for.
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        backend: &dyn MessagingBackend,
        networks: &[ChatNetwork],
    ) -> bool {
        let mut open = false;
        settings::card(ui, "Connected accounts", |ui| {
            for network in networks {
                self.show_network(ui, network);
                settings::divider(ui);
            }
            let title = ("Telegram and WhatsApp", settings::Titled::ByItself);
            settings::row(ui, title, &[], 100.0, Sense::hover(), |ui| {
                open = ui.button("Connect…").clicked();
            });
        });
        if let Some((network, reason)) = &self.refused {
            let name = title(network);
            warning(ui, &format!("Could not disconnect {name}: {reason}"));
            ui.add_space(8.0);
        }
        self.confirm(ui.ctx(), backend);
        open
    }

    fn show_network(&mut self, ui: &mut Ui, network: &ChatNetwork) {
        let name = title(&network.id);
        let account = network.accounts.first();
        let leaving = self.leaving.contains(&network.id);
        let status = if leaving {
            "Disconnecting…".to_owned()
        } else {
            status(network.setup, account)
        };
        let heading = (name, settings::Titled::ByItself);
        settings::row(ui, heading, &[&status], 100.0, Sense::hover(), |ui| {
            let Some(account) = account else {
                return;
            };
            let button = ui.add_enabled(!leaving, Button::new("Disconnect"));
            composer::name(ui, &button, Role::Button, &format!("Disconnect {name}"));
            if button.clicked() {
                self.asking = Some((network.id.clone(), account.id.clone()));
            }
        });
    }

    /// The question before disconnecting, and what its answer does.
    fn confirm(&mut self, ctx: &Context, backend: &dyn MessagingBackend) {
        let Some((network, account)) = &self.asking else {
            return;
        };
        let name = title(network);
        let (mut disconnect, mut cancel) = (false, false);
        let modal = Modal::new(Id::unique("disconnect")).show(ctx, |ui| {
            ui.set_width(300.0);
            ui.heading(format!("Disconnect {name}?"));
            ui.label(format!(
                "UniChat logs out of {name}. Its conversations stay here, \
                 but get no new messages until you connect it again."
            ));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                cancel = ui.button("Cancel").clicked();
                let text = RichText::new("Disconnect").color(theme::ON_ACCENT);
                disconnect = ui.add(Button::new(text).fill(theme::WARNING)).clicked();
            });
        });
        if disconnect {
            self.refused = None;
            match backend.disconnect_account(network, account) {
                Ok(()) => {
                    self.leaving.insert(network.clone());
                }
                Err(error) => self.refused = Some((network.clone(), error.to_string())),
            }
        }
        if disconnect || cancel || modal.should_close() {
            self.asking = None;
            ctx.request_repaint();
        }
    }
}

/// How a network and its account are, for the owner.
fn status(setup: NetworkSetup, account: Option<&NetworkAccount>) -> String {
    let Some(account) = account else {
        return match setup {
            NetworkSetup::NeedsTelegramKeys => "Not connected. It needs your Telegram keys.",
            NetworkSetup::Unavailable => "Cannot run on this backend",
            NetworkSetup::Running | NetworkSetup::Off => "Not connected",
        }
        .into();
    };
    match account.state.as_str() {
        "CONNECTED" | "BACKFILLING" if account.name.is_empty() => "Connected".into(),
        "CONNECTED" | "BACKFILLING" => format!("Connected as {}", account.name),
        "TRANSIENT_DISCONNECT" => "Reconnecting…".into(),
        state if BROKEN.contains(&state) && account.message.is_empty() => {
            "Session ended. Connect it again.".into()
        }
        state if BROKEN.contains(&state) => format!("Session ended: {}", account.message),
        _ => "Connecting…".into(),
    }
}
