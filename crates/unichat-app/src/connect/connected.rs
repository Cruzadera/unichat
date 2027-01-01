//! The "Connected accounts" of Settings: how each chat network is,
//! disconnecting its account, and the owner's own Telegram keys.

use std::{
    collections::BTreeSet,
    sync::mpsc::{self, Receiver, Sender},
};

use eframe::egui::{
    Align, Button, Context, Frame, Id, Key, Layout, Margin, Modal, RichText, Role, Sense, Ui,
    text_edit::TextEditState, vec2,
};
use unichat_core::{
    ChatNetwork, DomainEvent, MessagingBackend, NetworkAccount, NetworkSetup, Secret,
};

use super::{BROKEN, muted, reload, small, title, warning};
use crate::{composer, login, settings, theme};

/// The length of a Telegram `api_hash`.
const HASH_LENGTH: usize = 32;

#[derive(Default)]
struct Keys {
    /// The advanced options are shown.
    open: bool,
    id: String,
    hash: String,
    reveal: bool,
    saving: Saving,
}

/// What became of the keys that were sent.
#[derive(Default)]
enum Saving {
    #[default]
    Nothing,
    Sent,
    /// Saved, and the own backend is restarting to read them.
    Restarting(Receiver<Result<(), String>>),
    InUse,
    /// Saved in a backend that only its owner can restart.
    Saved,
    Failed(String),
}

#[derive(Default)]
pub(super) struct Connected {
    /// The network and account that may be disconnected once confirmed.
    asking: Option<(String, String)>,
    /// The networks whose account is being disconnected.
    leaving: BTreeSet<String>,
    /// The network whose account was not disconnected, and why.
    refused: Option<(String, String)>,
    keys: Keys,
    /// UniChat runs the backend, and so restarts it.
    own_backend: bool,
    /// A restart to be carried out, and where its outcome goes.
    restart: Option<Sender<Result<(), String>>>,
    /// The card was shown since Settings was last left.
    shown: bool,
}

impl Connected {
    pub(super) fn new(own_backend: bool) -> Self {
        Self {
            own_backend,
            ..Self::default()
        }
    }

    pub(super) fn take_restart_request(&mut self) -> Option<Sender<Result<(), String>>> {
        self.restart.take()
    }

    /// Takes the outcome of a restart, once it is in.
    pub(super) fn poll(&mut self, backend: &dyn MessagingBackend) {
        let Saving::Restarting(outcome) = &self.keys.saving else {
            return;
        };
        let Ok(outcome) = outcome.try_recv() else {
            return;
        };
        self.keys.saving = match outcome {
            Ok(()) => Saving::InUse,
            Err(reason) => Saving::Failed(format!(
                "Your keys are saved, but not in use yet. Open UniChat again to retry. {reason}"
            )),
        };
        reload(backend);
    }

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
            DomainEvent::TelegramKeysSaved => {
                self.keys.saving = if self.own_backend {
                    let (done, outcome) = mpsc::channel();
                    self.restart = Some(done);
                    Saving::Restarting(outcome)
                } else {
                    Saving::Saved
                };
            }
            DomainEvent::TelegramKeysFailed(error) => {
                self.keys.saving = Saving::Failed(format!("Could not save your keys: {error}"));
            }
            _ => {}
        }
    }

    /// On leaving Settings, drops the question about disconnecting without an
    /// answer, what was typed of the keys and the messages that were read.
    /// What is on its way is still followed, and told the next time.
    pub(super) fn close(&mut self, ctx: &Context) {
        if !std::mem::take(&mut self.shown) {
            return;
        }
        self.asking = None;
        self.refused = None;
        let keys = &mut self.keys;
        if std::mem::take(&mut keys.open) {
            keys.id.clear();
            keys.reveal = false;
            forget_hash(ctx, &mut keys.hash);
        }
        if matches!(
            keys.saving,
            Saving::InUse | Saving::Saved | Saving::Failed(_)
        ) {
            keys.saving = Saving::Nothing;
        }
    }

    /// The card of Settings; true when the screen to connect was asked for.
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        backend: &dyn MessagingBackend,
        networks: &[ChatNetwork],
    ) -> bool {
        self.shown = true;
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
            if networks.iter().any(|network| network.id == "telegram") {
                settings::divider(ui);
                self.show_advanced(ui, backend);
            }
        });
        if let Some((network, reason)) = &self.refused {
            let name = title(network);
            warning(ui, &format!("Could not disconnect {name}: {reason}"));
            ui.add_space(8.0);
        }
        // Also while the advanced options, which say it otherwise, are folded.
        if let Saving::Failed(reason) = &self.keys.saving
            && !self.keys.open
        {
            warning(ui, reason);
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

    fn show_advanced(&mut self, ui: &mut Ui, backend: &dyn MessagingBackend) {
        let colors = theme::colors(ui.visuals());
        let keys = &mut self.keys;
        let heading = ("Advanced options", settings::Titled::ByItself);
        settings::row(ui, heading, &[], 100.0, Sense::hover(), |ui| {
            let (label, name) = if keys.open {
                ("Hide", "Hide advanced options")
            } else {
                ("Show", "Show advanced options")
            };
            let button = ui.button(label);
            composer::name(ui, &button, Role::Button, name);
            if button.clicked() {
                keys.open = !keys.open;
                forget_hash(ui.ctx(), &mut keys.hash);
            }
        });
        if !keys.open {
            return;
        }
        let margin = Margin {
            left: 14,
            right: 14,
            top: 0,
            bottom: 14,
        };
        // Darker than the card, or the fields could not be told apart from it.
        let panel = Frame::new()
            .fill(colors.sidebar)
            .corner_radius(theme::CONTROL_RADIUS)
            .outer_margin(margin)
            .inner_margin(Margin::same(12));
        panel.show(ui, |ui| {
            let column = Layout::top_down(Align::Min);
            ui.allocate_ui_with_layout(vec2(ui.available_width(), 0.0), column, |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                // The taller controls of a card would set the text of a field
                // off its centre.
                let usual = ui.ctx().global_style().spacing.interact_size;
                ui.spacing_mut().interact_size = usual;
                self.show_keys(ui, backend);
            });
        });
    }

    fn show_keys(&mut self, ui: &mut Ui, backend: &dyn MessagingBackend) {
        let keys = &mut self.keys;
        small(
            ui,
            "Your own Telegram app keys, from my.telegram.org. They are used instead of \
             UniChat's.",
        );
        let busy = matches!(keys.saving, Saving::Sent | Saving::Restarting(_));
        let enter = ui.input(|input| input.key_pressed(Key::Enter));
        let mut entered = false;
        ui.add_enabled_ui(!busy, |ui| {
            let id = Id::unique(("connected", "api id"));
            let drawn = login::field(ui, id, "API ID", &mut keys.id, None);
            entered |= enter && drawn.lost_focus();
            let reveal = Some(&mut keys.reveal);
            let drawn = login::field(ui, hash_id(), "API hash", &mut keys.hash, reveal);
            entered |= enter && drawn.lost_focus();
        });
        match &keys.saving {
            Saving::Nothing => {}
            Saving::Sent => muted(ui, "Saving your keys…"),
            Saving::Restarting(_) => muted(ui, "Restarting the backend to use your keys…"),
            Saving::InUse => muted(ui, "Your keys are saved and in use."),
            Saving::Saved => muted(ui, "Your keys are saved. Restart your backend to use them."),
            Saving::Failed(reason) => warning(ui, reason),
        }
        let api_id = keys.id.trim().parse::<u32>().ok().filter(|id| *id > 0);
        let complete = !busy && keys.hash.trim().len() == HASH_LENGTH;
        let pressed = login::primary_button(ui, "Save keys", complete && api_id.is_some());
        if let Some(api_id) = api_id
            && complete
            && (pressed || entered)
        {
            let hash = Secret::new(keys.hash.trim());
            forget_hash(ui.ctx(), &mut keys.hash);
            keys.saving = match backend.set_telegram_keys(api_id, &hash) {
                Ok(()) => Saving::Sent,
                Err(error) => Saving::Failed(format!("Could not save your keys: {error}")),
            };
            ui.ctx().request_repaint();
        }
    }

    /// The question before disconnecting, and what its answer does.
    fn confirm(&mut self, ctx: &Context, backend: &dyn MessagingBackend) {
        let colors = theme::colors(&ctx.global_style().visuals);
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
                let text = RichText::new("Disconnect").color(colors.on_accent);
                disconnect = ui.add(Button::new(text).fill(colors.warning)).clicked();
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

fn hash_id() -> Id {
    Id::unique(("connected", "api hash"))
}

/// Keeps a typed hash neither on screen nor in what undo brings back.
fn forget_hash(ctx: &Context, hash: &mut String) {
    hash.clear();
    TextEditState::default().store(ctx, hash_id());
}
