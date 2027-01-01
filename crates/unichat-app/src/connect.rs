//! The welcome screen and connecting an account of a chat network: by QR code,
//! or by phone number and code.

use std::sync::mpsc::Sender;

use eframe::egui::{
    Align, Button, Color32, ColorImage, ComboBox, Context, Frame, Id, Image, Key, Label, Layout,
    Margin, Modifiers, Popup, RichText, ScrollArea, Stroke, TextureHandle, TextureOptions, Ui,
    Vec2, text_edit::TextEditState, vec2,
};
use qrcode::{Color, QrCode};
use unichat_core::{
    ChatNetwork, ConnectionState, DomainEvent, LoginAttempt, LoginDisplay, LoginField,
    LoginFieldKind, LoginStep, MessagingBackend, NetworkAccount, NetworkSetup, Secret,
};

use crate::{empty, login, theme};

mod connected;

/// The networks offered, as the backend names them, in the order shown.
const OFFERED: [(&str, &str); 2] = [("telegram", "Telegram"), ("whatsapp", "WhatsApp")];
/// The ways to connect that have a screen of their own, as the backend names
/// them.
const BY_QR: &str = "qr";
const BY_PHONE: &str = "phone";
/// The states of an account that only logging in again repairs.
const BROKEN: [&str; 3] = ["BAD_CREDENTIALS", "LOGGED_OUT", "UNKNOWN_ERROR"];
/// The width of the card, its margins included.
const WIDTH: f32 = 420.0;
const MARGIN: i8 = 28;
/// The most a QR code takes, in points.
const QR_SIDE: f32 = 264.0;
/// The blank modules a scanner needs around a code.
const QUIET_ZONE: usize = 4;

#[derive(Default)]
pub(crate) struct Connect {
    /// The offered networks as last loaded. Empty until then, and with a
    /// backend that manages none.
    networks: Vec<ChatNetwork>,
    /// Why they could not be loaded, the last time.
    unloaded: Option<String>,
    /// The screen that is open; `None` while the conversations are shown.
    page: Option<Page>,
    /// The conversations were listed, so that having none means something.
    listed: bool,
    /// Whether to welcome was already decided.
    decided: bool,
    /// The accounts as Settings shows them.
    connected: connected::Connected,
}

enum Page {
    /// The networks to choose from.
    Choose,
    /// Waiting for the backend before a login can start.
    Preparing {
        network: String,
        flow: String,
        /// The network was asked to turn on.
        enabling: bool,
    },
    Login(Box<Login>),
    Connected(String),
    Expired {
        network: String,
        flow: String,
    },
    Failed {
        network: String,
        flow: String,
        reason: String,
    },
}

struct Login {
    network: String,
    flow: String,
    attempt: LoginAttempt,
    step: Step,
}

/// What the screen of a login shows.
enum Step {
    Starting,
    Qr {
        /// One pixel a module.
        code: ColorImage,
        texture: TextureHandle,
    },
    Code(Secret),
    Wait(String),
    Ask(Form),
}

struct Form {
    instructions: String,
    fields: Vec<LoginField>,
    values: Vec<String>,
    /// Which passwords are shown as written.
    reveal: Vec<bool>,
    refused: Option<String>,
    /// The answer is on its way.
    sent: bool,
    /// The form just appeared: its first field takes the focus.
    focus_first: bool,
}

/// What the owner asks for on the screen.
enum Asked {
    Close,
    /// Back to the networks.
    Back,
    Reload,
    Connect {
        network: String,
        flow: String,
    },
    Submit,
}

impl Connect {
    /// `own_backend` when the backend is the one UniChat runs, and restarts.
    pub(crate) fn new(own_backend: bool) -> Self {
        Self {
            connected: connected::Connected::new(own_backend),
            ..Self::default()
        }
    }

    /// Takes the outcome of a restart of the backend, once it is in.
    pub(crate) fn poll(&mut self, backend: &dyn MessagingBackend) {
        self.connected.poll(backend);
    }

    pub(crate) fn take_restart_request(&mut self) -> Option<Sender<Result<(), String>>> {
        self.connected.take_restart_request()
    }

    pub(crate) fn is_open(&self) -> bool {
        self.page.is_some()
    }

    /// Shows the networks to choose from.
    pub(crate) fn open(&mut self, backend: &dyn MessagingBackend) {
        self.page = Some(Page::Choose);
        reload(backend);
    }

    /// Back to the conversations, giving up the login on screen.
    pub(crate) fn close(&mut self, ctx: &Context, backend: &dyn MessagingBackend) {
        if self.page.is_some() {
            self.cancel(ctx, backend);
            self.page = None;
            reload(backend);
        }
    }

    /// The QR code on screen, one pixel a module.
    #[cfg(test)]
    pub(crate) fn qr(&self) -> Option<&ColorImage> {
        match &self.page {
            Some(Page::Login(login)) => match &login.step {
                Step::Qr { code, .. } => Some(code),
                _ => None,
            },
            _ => None,
        }
    }

    /// Welcomes, once, an owner with nothing connected and nothing to read.
    pub(crate) fn welcome(&mut self, no_conversations: bool) {
        if self.decided || !self.listed || self.networks.is_empty() {
            return;
        }
        self.decided = true;
        if no_conversations && self.page.is_none() && self.is_new() {
            self.page = Some(Page::Choose);
        }
    }

    /// No account is connected.
    fn is_new(&self) -> bool {
        self.networks
            .iter()
            .all(|network| network.accounts.is_empty())
    }

    pub(crate) fn apply(
        &mut self,
        ctx: &Context,
        backend: &dyn MessagingBackend,
        event: &DomainEvent,
    ) {
        self.connected.apply(backend, event);
        match event {
            DomainEvent::ConnectionChanged(ConnectionState::Connected) => reload(backend),
            DomainEvent::ConversationsReplaced(_) => self.listed = true,
            DomainEvent::NetworksLoaded(networks) => self.loaded(backend, networks),
            DomainEvent::NetworksFailed(error) => {
                self.unloaded = Some(error.to_string());
                if let Some(Page::Preparing { network, flow, .. }) = &self.page {
                    self.page = Some(failed(network, flow, error.to_string()));
                }
            }
            DomainEvent::NetworkEnabled(enabled) => {
                if let Some(Page::Preparing { network, .. }) = &self.page
                    && network == enabled
                {
                    reload(backend);
                }
            }
            DomainEvent::NetworkFailed {
                network: refused,
                error,
            } => {
                if let Some(Page::Preparing { network, flow, .. }) = &self.page
                    && network == refused
                {
                    self.page = Some(failed(network, flow, error.to_string()));
                }
            }
            DomainEvent::LoginStepped { attempt, step } => {
                self.stepped(ctx, backend, *attempt, step);
            }
            DomainEvent::LoginInputRefused { attempt, reason } => {
                if let Some(Page::Login(login)) = &mut self.page
                    && login.attempt == *attempt
                    && let Step::Ask(form) = &mut login.step
                {
                    form.sent = false;
                    form.refused = Some(reason.clone());
                }
            }
            DomainEvent::LoginExpired { attempt } => {
                if let Some(login) = self.login(*attempt) {
                    login.forget(ctx);
                    self.page = Some(Page::Expired {
                        network: login.network.clone(),
                        flow: login.flow.clone(),
                    });
                }
            }
            DomainEvent::LoginFailed { attempt, error } => {
                if let Some(login) = self.login(*attempt) {
                    login.forget(ctx);
                    let page = failed(&login.network, &login.flow, error.to_string());
                    self.page = Some(page);
                }
            }
            _ => {}
        }
    }

    /// The login on screen, if it is the try `attempt`: one that was left has
    /// nothing more to say.
    fn login(&mut self, attempt: LoginAttempt) -> Option<&mut Login> {
        match &mut self.page {
            Some(Page::Login(login)) if login.attempt == attempt => Some(login),
            _ => None,
        }
    }

    /// Takes the networks and, when a login waits for them, moves it on.
    fn loaded(&mut self, backend: &dyn MessagingBackend, networks: &[ChatNetwork]) {
        self.unloaded = None;
        let offered = OFFERED
            .iter()
            .filter_map(|(id, _)| networks.iter().find(|network| network.id == *id));
        self.networks = offered.cloned().collect();
        let Some(Page::Preparing {
            network,
            flow,
            enabling,
        }) = &mut self.page
        else {
            return;
        };
        let name = title(network);
        let found = self.networks.iter().find(|found| found.id == *network);
        let reason = match found.map(|found| (found.setup, found)) {
            Some((NetworkSetup::Running, found)) => {
                let wanted = found.flows.iter().find(|offered| offered.id == *flow);
                match wanted.or_else(|| found.flows.first()) {
                    Some(way) => match backend.connect(network, &way.id) {
                        Ok(attempt) => {
                            self.page = Some(Page::Login(Box::new(Login {
                                network: network.clone(),
                                flow: way.id.clone(),
                                attempt,
                                step: Step::Starting,
                            })));
                            return;
                        }
                        Err(error) => error.to_string(),
                    },
                    None => format!("{name} offers no way to connect"),
                }
            }
            Some((NetworkSetup::Off, _)) => {
                if *enabling {
                    return;
                }
                *enabling = true;
                match backend.enable_network(network) {
                    Ok(()) => return,
                    Err(error) => error.to_string(),
                }
            }
            Some((NetworkSetup::NeedsTelegramKeys, _)) => "This build of UniChat has no Telegram \
                 keys, so Telegram cannot be connected yet. Add your own in Settings → Connected \
                 accounts → Advanced options."
                .into(),
            Some((NetworkSetup::Unavailable, _)) | None => {
                format!("{name} cannot run on this backend")
            }
        };
        self.page = Some(failed(network, flow, reason));
    }

    fn stepped(
        &mut self,
        ctx: &Context,
        backend: &dyn MessagingBackend,
        attempt: LoginAttempt,
        step: &LoginStep,
    ) {
        // Also of a login that was left: it may have finished all the same.
        if *step == LoginStep::Connected {
            reload(backend);
        }
        let Some(login) = self.login(attempt) else {
            return;
        };
        login.forget(ctx);
        login.step = match step {
            LoginStep::Connected => {
                self.page = Some(Page::Connected(login.network.clone()));
                return;
            }
            LoginStep::Show {
                instructions,
                display,
            } => match display {
                LoginDisplay::Qr(data) => match qr_image(data.expose()) {
                    Some(code) => {
                        let texture =
                            ctx.load_texture("login code", code.clone(), TextureOptions::NEAREST);
                        Step::Qr { code, texture }
                    }
                    None => {
                        let reason = "The QR code could not be drawn".into();
                        let page = failed(&login.network, &login.flow, reason);
                        // Nobody can scan it.
                        let _ = backend.cancel_login(attempt);
                        self.page = Some(page);
                        return;
                    }
                },
                LoginDisplay::Code(code) => Step::Code(code.clone()),
                LoginDisplay::Nothing => Step::Wait(instructions.clone()),
            },
            LoginStep::Ask {
                instructions,
                fields,
            } => {
                let values = fields.iter().map(|field| match &field.kind {
                    LoginFieldKind::Choice(choices) => choices.first().cloned().unwrap_or_default(),
                    _ => String::new(),
                });
                let form = Form {
                    instructions: instructions.clone(),
                    values: values.collect(),
                    reveal: vec![false; fields.len()],
                    fields: fields.clone(),
                    refused: None,
                    sent: false,
                    focus_first: true,
                };
                forget_typed(ctx, &form.fields);
                Step::Ask(form)
            }
        };
    }

    /// Gives up the login on screen, if any.
    fn cancel(&mut self, ctx: &Context, backend: &dyn MessagingBackend) {
        if let Some(Page::Login(login)) = &mut self.page {
            login.forget(ctx);
            // Fails only once the backend is gone, and its logins with it.
            let _ = backend.cancel_login(login.attempt);
        }
    }

    /// Sends what was typed into the form on screen.
    fn submit(&mut self, ctx: &Context, backend: &dyn MessagingBackend) {
        let Some(Page::Login(login)) = &mut self.page else {
            return;
        };
        let Step::Ask(form) = &mut login.step else {
            return;
        };
        let typed = form.fields.iter().zip(&mut form.values);
        let values: Vec<_> = typed
            .map(|(field, value)| {
                // A password or a one-time code does not stay on the screen.
                let value = match field.kind {
                    LoginFieldKind::Password => std::mem::take(value),
                    LoginFieldKind::Code => std::mem::take(value).trim().to_owned(),
                    _ => value.trim().to_owned(),
                };
                (field.id.clone(), Secret::new(value))
            })
            .collect();
        form.sent = true;
        form.refused = None;
        forget_typed(ctx, &form.fields);
        if let Err(error) = backend.submit_login(login.attempt, &values) {
            let page = failed(&login.network, &login.flow, error.to_string());
            self.page = Some(page);
        }
    }

    /// The accounts of Settings; true when the screen was asked for.
    pub(crate) fn show_settings(&mut self, ui: &mut Ui, backend: &dyn MessagingBackend) -> bool {
        if self.networks.is_empty() {
            return false;
        }
        self.connected.show(ui, backend, &self.networks)
    }

    /// Drops what Settings was asking or had typed, once it is left.
    pub(crate) fn leave_settings(&mut self, ctx: &Context) {
        self.connected.close(ctx);
    }

    /// Draws the screen over the whole window; `can_migrate` when TuiMessenger
    /// has accounts that could be moved instead.
    pub(crate) fn show(&mut self, ui: &mut Ui, backend: &dyn MessagingBackend, can_migrate: bool) {
        let colors = theme::colors(ui.visuals());
        let mut asked = None;
        if !Popup::is_any_open(ui.ctx())
            && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape))
        {
            asked = Some(match self.page {
                Some(Page::Choose) => Asked::Close,
                _ => Asked::Back,
            });
        }
        // Scrolls in a window too low for the card.
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            empty::centred(ui, Id::unique("connect"), |ui| {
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
                        ui.vertical_centered(|ui| {
                            ui.spacing_mut().item_spacing.y = 12.0;
                            if let Some(wanted) = self.show_page(ui, can_migrate) {
                                asked = Some(wanted);
                            }
                        });
                    });
                });
            });
        });
        match asked {
            Some(Asked::Close) => self.close(ui.ctx(), backend),
            Some(Asked::Back) => {
                self.cancel(ui.ctx(), backend);
                self.open(backend);
            }
            Some(Asked::Reload) => {
                self.unloaded = None;
                reload(backend);
            }
            Some(Asked::Connect { network, flow }) => {
                self.cancel(ui.ctx(), backend);
                // How the network is now decides what comes first.
                self.page = Some(match backend.load_networks() {
                    Ok(()) => Page::Preparing {
                        network,
                        flow,
                        enabling: false,
                    },
                    Err(error) => failed(&network, &flow, error.to_string()),
                });
            }
            Some(Asked::Submit) => self.submit(ui.ctx(), backend),
            None => return,
        }
        ui.ctx().request_repaint();
    }

    fn show_page(&mut self, ui: &mut Ui, can_migrate: bool) -> Option<Asked> {
        match &mut self.page {
            None => None,
            Some(Page::Choose) => self.show_choice(ui, can_migrate),
            Some(Page::Preparing { network, .. }) => {
                heading(ui, &format!("Connect {}", title(network)));
                muted(ui, "Preparing…");
                link(ui, "Back").then_some(Asked::Back)
            }
            Some(Page::Login(login)) => {
                let flows = self.networks.iter().find(|found| found.id == login.network);
                let offers =
                    |flow| flows.is_some_and(|found| found.flows.iter().any(|way| way.id == flow));
                show_login(ui, login, offers(BY_QR), offers(BY_PHONE))
            }
            Some(Page::Connected(network)) => {
                heading(ui, &format!("{} is connected", title(network)));
                muted(ui, "Your chats appear as they load.");
                let open = login::primary_button(ui, "Open conversations", true);
                let another = link(ui, "Connect another network");
                open.then_some(Asked::Close)
                    .or(another.then_some(Asked::Back))
            }
            Some(Page::Expired { network, flow }) => {
                let (what, again) = if flow == BY_QR {
                    ("The code expired", "Show a new code")
                } else {
                    ("This took too long", "Start again")
                };
                heading(ui, what);
                muted(ui, "Nothing was connected.");
                retry(ui, again, network, flow)
            }
            Some(Page::Failed {
                network,
                flow,
                reason,
            }) => {
                heading(ui, &format!("Could not connect {}", title(network)));
                warning(ui, reason);
                retry(ui, "Try again", network, flow)
            }
        }
    }

    fn show_choice(&self, ui: &mut Ui, can_migrate: bool) -> Option<Asked> {
        let mut asked = None;
        let new = self.is_new();
        heading(
            ui,
            if new {
                "Welcome to UniChat"
            } else {
                "Connect your chats"
            },
        );
        muted(ui, "Choose a network. Have your phone at hand.");
        if self.networks.is_empty() {
            match &self.unloaded {
                Some(reason) => {
                    warning(ui, reason);
                    if login::primary_button(ui, "Try again", true) {
                        asked = Some(Asked::Reload);
                    }
                }
                None => muted(ui, "Loading the networks…"),
            }
        }
        for network in &self.networks {
            let name = title(&network.id);
            let account = network.accounts.first();
            let broken = account.is_some_and(|account| BROKEN.contains(&account.state.as_str()));
            if let Some(account) = account {
                if broken {
                    warning(ui, &trouble(name, account));
                } else {
                    muted(ui, &connected(name, account));
                    continue;
                }
            }
            let action = if broken { "Reconnect" } else { "Connect" };
            if login::primary_button(ui, &format!("{action} {name}"), true) {
                asked = Some(Asked::Connect {
                    network: network.id.clone(),
                    flow: BY_QR.into(),
                });
            }
        }
        // A move replaces what was connected here before it.
        if new && can_migrate {
            muted(
                ui,
                "Already using TuiMessenger? Move its accounts instead, \
                 from Settings → TuiMessenger.",
            );
        }
        // Telegram's terms ask apps to say so in their introduction.
        small(
            ui,
            "UniChat is unofficial. It uses the Telegram API to connect to Telegram.",
        );
        if link(ui, if new { "Not now" } else { "Close" }) {
            asked = Some(Asked::Close);
        }
        asked
    }
}

impl Login {
    /// Drops what was typed for this step, its undo history too.
    fn forget(&mut self, ctx: &Context) {
        if let Step::Ask(form) = &mut self.step {
            form.values.iter_mut().for_each(String::clear);
            forget_typed(ctx, &form.fields);
        }
    }
}

fn show_login(ui: &mut Ui, login: &mut Login, by_qr: bool, by_phone: bool) -> Option<Asked> {
    let colors = theme::colors(ui.visuals());
    let mut asked = None;
    let name = title(&login.network);
    heading(ui, &format!("Connect {name}"));
    let whatsapp = login.network == "whatsapp";
    match &mut login.step {
        Step::Starting => muted(ui, "Preparing…"),
        Step::Qr { code, texture } => {
            muted(
                ui,
                if whatsapp {
                    "On your phone, open WhatsApp → Settings → Linked devices → Link a device, \
                     and point the camera here."
                } else {
                    "On your phone, open Telegram → Settings → Devices → Link Desktop Device, \
                     and point the camera here."
                },
            );
            // A whole number of points a module keeps its edges sharp.
            let modules = code.width() as f32;
            let side = modules
                * (QR_SIDE.min(ui.available_width()) / modules)
                    .floor()
                    .max(1.0);
            let picture = Image::new(&*texture)
                .fit_to_exact_size(Vec2::splat(side))
                .alt_text(format!("QR code to connect {name}"));
            ui.add(picture);
            muted(ui, "Waiting for you to scan the code…");
        }
        Step::Code(code) => {
            muted(
                ui,
                if whatsapp {
                    "On your phone, open WhatsApp → Settings → Linked devices → Link a device → \
                     Link with phone number instead, and type this code."
                } else {
                    "Type this code on your phone."
                },
            );
            let code = RichText::new(code.expose())
                .font(theme::monospace(28.0))
                .color(colors.accent);
            ui.label(code);
            muted(ui, "Waiting for your phone…");
        }
        Step::Wait(instructions) => {
            if !instructions.is_empty() {
                muted(ui, instructions);
            }
            muted(ui, "Waiting for your phone…");
        }
        Step::Ask(form) => {
            if show_form(ui, form) {
                asked = Some(Asked::Submit);
            }
        }
    }
    let other = match login.flow.as_str() {
        // Not once the code was scanned and something else is asked.
        BY_QR if by_phone && matches!(login.step, Step::Starting | Step::Qr { .. }) => {
            Some(("Use a phone number instead", BY_PHONE))
        }
        BY_PHONE if by_qr => Some(("Use a QR code instead", BY_QR)),
        _ => None,
    };
    if let Some((label, flow)) = other
        && link(ui, label)
    {
        asked = Some(Asked::Connect {
            network: login.network.clone(),
            flow: flow.into(),
        });
    }
    if link(ui, "Back") {
        asked = Some(Asked::Back);
    }
    asked
}

/// The values a login asks for; true when they are to be sent.
fn show_form(ui: &mut Ui, form: &mut Form) -> bool {
    let colors = theme::colors(ui.visuals());
    let password = form
        .fields
        .iter()
        .any(|field| field.kind == LoginFieldKind::Password);
    if !form.instructions.is_empty() {
        muted(ui, &form.instructions);
    } else if password {
        muted(ui, "Enter your two-step verification password.");
    }
    if let Some(reason) = &form.refused {
        warning(ui, reason);
    }
    let mut entered = false;
    let size = vec2(ui.available_width(), 0.0);
    let column = Layout::top_down(Align::Min);
    ui.allocate_ui_with_layout(size, column, |ui| {
        ui.add_enabled_ui(!form.sent, |ui| {
            let enter = ui.input(|input| input.key_pressed(Key::Enter));
            let fields = form
                .fields
                .iter()
                .zip(&mut form.values)
                .zip(&mut form.reveal);
            for (index, ((field, value), reveal)) in fields.enumerate() {
                if let LoginFieldKind::Choice(choices) = &field.kind {
                    ui.label(RichText::new(&field.name).color(colors.muted_text));
                    ComboBox::from_id_salt(field_id(&field.id))
                        .selected_text(value.as_str())
                        .show_ui(ui, |ui| {
                            for choice in choices {
                                ui.selectable_value(value, choice.clone(), choice);
                            }
                        });
                } else {
                    let secret = field.kind == LoginFieldKind::Password;
                    let id = field_id(&field.id);
                    let reveal = secret.then_some(reveal);
                    let drawn = login::field(ui, id, &field.name, value, reveal);
                    if index == 0 && ui.is_enabled() && std::mem::take(&mut form.focus_first) {
                        drawn.request_focus();
                    }
                    entered |= enter && drawn.lost_focus();
                }
                if !field.description.is_empty() {
                    small(ui, &field.description);
                }
            }
        });
    });
    let complete = !form.sent && form.values.iter().all(|value| !value.is_empty());
    let label = if form.sent { "Checking…" } else { "Continue" };
    let pressed = login::primary_button(ui, label, complete);
    complete && (pressed || entered)
}

fn field_id(field: &str) -> Id {
    Id::unique(("connect", field))
}

/// Keeps undo from bringing back what was typed, a password least of all.
fn forget_typed(ctx: &Context, fields: &[LoginField]) {
    for field in fields {
        TextEditState::default().store(ctx, field_id(&field.id));
    }
}

/// Asks for the networks. A backend that manages none refuses, which leaves
/// nothing to connect.
fn reload(backend: &dyn MessagingBackend) {
    let _ = backend.load_networks();
}

fn failed(network: &str, flow: &str, reason: String) -> Page {
    Page::Failed {
        network: network.into(),
        flow: flow.into(),
        reason,
    }
}

/// What the owner calls a network.
fn title(network: &str) -> &'static str {
    let offered = OFFERED.iter().find(|(id, _)| *id == network);
    offered.map_or("the network", |(_, title)| title)
}

fn connected(network: &str, account: &NetworkAccount) -> String {
    if account.name.is_empty() {
        format!("{network}: connected")
    } else {
        format!("{network}: connected as {}", account.name)
    }
}

/// Why an account is to be connected again, in the network's words if it has
/// any.
fn trouble(network: &str, account: &NetworkAccount) -> String {
    if account.message.is_empty() {
        format!("{network}: the session ended")
    } else {
        format!("{network}: {}", account.message)
    }
}

/// A code to scan, one pixel a module, dark on light as scanners expect.
fn qr_image(data: &str) -> Option<ColorImage> {
    let code = QrCode::new(data.as_bytes()).ok()?;
    let width = code.width();
    let side = width + 2 * QUIET_ZONE;
    let mut pixels = vec![Color32::WHITE; side * side];
    for (index, module) in code.to_colors().into_iter().enumerate() {
        if module == Color::Dark {
            let (x, y) = (index % width, index / width);
            pixels[(y + QUIET_ZONE) * side + x + QUIET_ZONE] = Color32::BLACK;
        }
    }
    Some(ColorImage::new([side, side], pixels))
}

fn retry(ui: &mut Ui, label: &str, network: &str, flow: &str) -> Option<Asked> {
    let again = login::primary_button(ui, label, true);
    let back = link(ui, "Back");
    let connect = again.then(|| Asked::Connect {
        network: network.into(),
        flow: flow.into(),
    });
    connect.or(back.then_some(Asked::Back))
}

fn heading(ui: &mut Ui, text: &str) {
    let colors = theme::colors(ui.visuals());
    let text = RichText::new(text)
        .font(theme::semibold(20.0))
        .color(colors.text);
    ui.add(Label::new(text).wrap());
}

fn muted(ui: &mut Ui, text: &str) {
    let colors = theme::colors(ui.visuals());
    ui.add(Label::new(RichText::new(text).color(colors.muted_text)).wrap());
}

fn small(ui: &mut Ui, text: &str) {
    let colors = theme::colors(ui.visuals());
    let text = RichText::new(text).font(theme::regular(12.0));
    ui.add(Label::new(text.color(colors.muted_text)).wrap());
}

fn warning(ui: &mut Ui, text: &str) {
    let colors = theme::colors(ui.visuals());
    ui.add(Label::new(RichText::new(text).color(colors.warning)).wrap());
}

/// A button drawn as its text alone.
fn link(ui: &mut Ui, text: &str) -> bool {
    let colors = theme::colors(ui.visuals());
    let text = RichText::new(text).color(colors.accent);
    ui.add(Button::new(text).frame(false)).clicked()
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use unichat_core::{
        AttachmentId, BackendError, ConversationId, EventSink, Mention, MessageId, PageToken,
        Upload,
    };

    use super::*;

    /// Keeps what the screen asks of the backend, and takes every answer.
    #[derive(Default)]
    struct Asking {
        loads: Mutex<usize>,
        sent: Mutex<Vec<(String, Secret)>>,
    }

    impl MessagingBackend for Asking {
        fn start(&self, _: Arc<dyn EventSink>) -> Result<(), BackendError> {
            Ok(())
        }
        fn send_text(
            &self,
            _: &ConversationId,
            _: &str,
            _: &[Mention],
            _: Option<&MessageId>,
        ) -> Result<(), BackendError> {
            Ok(())
        }
        fn send_file(&self, _: &ConversationId, _: &Upload) -> Result<(), BackendError> {
            Ok(())
        }
        fn edit_text(
            &self,
            _: &ConversationId,
            _: &MessageId,
            _: &str,
            _: &[Mention],
        ) -> Result<(), BackendError> {
            Ok(())
        }
        fn react(&self, _: &ConversationId, _: &MessageId, _: &str) -> Result<(), BackendError> {
            Ok(())
        }
        fn unreact(&self, _: &ConversationId, _: &MessageId) -> Result<(), BackendError> {
            Ok(())
        }
        fn load_media(&self, _: &AttachmentId) -> Result<(), BackendError> {
            Ok(())
        }
        fn load_messages(
            &self,
            _: &ConversationId,
            _: Option<&PageToken>,
        ) -> Result<(), BackendError> {
            Ok(())
        }
        fn mark_read(&self, _: &ConversationId, _: bool) -> Result<(), BackendError> {
            Ok(())
        }
        fn mark_unread(&self, _: &ConversationId) -> Result<(), BackendError> {
            Ok(())
        }
        fn set_typing(&self, _: &ConversationId, _: bool) -> Result<(), BackendError> {
            Ok(())
        }
        fn load_networks(&self) -> Result<(), BackendError> {
            *self.loads.lock().unwrap() += 1;
            Ok(())
        }
        fn submit_login(
            &self,
            _: LoginAttempt,
            values: &[(String, Secret)],
        ) -> Result<(), BackendError> {
            self.sent.lock().unwrap().extend_from_slice(values);
            Ok(())
        }
        fn stop(&self) {}
    }

    #[test]
    fn a_login_that_connects_after_it_was_left_is_still_noticed() {
        let (backend, mut connect) = (Asking::default(), Connect::default());
        connect.open(&backend);
        let connected = DomainEvent::LoginStepped {
            attempt: LoginAttempt(7),
            step: LoginStep::Connected,
        };
        connect.apply(&Context::default(), &backend, &connected);
        // Once on opening and once more for the new account.
        assert_eq!(*backend.loads.lock().unwrap(), 2);
        assert!(matches!(connect.page, Some(Page::Choose)));
    }

    #[test]
    fn a_sent_code_does_not_stay_on_the_screen() {
        let backend = Asking::default();
        let field = |id: &str, kind| LoginField {
            id: id.into(),
            kind,
            name: id.into(),
            description: String::new(),
        };
        let form = Form {
            instructions: String::new(),
            fields: vec![
                field("phone", LoginFieldKind::PhoneNumber),
                field("code", LoginFieldKind::Code),
            ],
            values: vec![" +1 555 0200 ".into(), "24680".into()],
            reveal: vec![false; 2],
            refused: None,
            sent: false,
            focus_first: false,
        };
        let login = Login {
            network: "telegram".into(),
            flow: BY_PHONE.into(),
            attempt: LoginAttempt(0),
            step: Step::Ask(form),
        };
        let mut connect = Connect {
            page: Some(Page::Login(Box::new(login))),
            ..Connect::default()
        };
        connect.submit(&Context::default(), &backend);
        let sent = [
            ("phone".to_owned(), Secret::new("+1 555 0200")),
            ("code".to_owned(), Secret::new("24680")),
        ];
        assert_eq!(*backend.sent.lock().unwrap(), sent);
        let Some(Page::Login(login)) = &connect.page else {
            panic!("the login was left");
        };
        let Step::Ask(form) = &login.step else {
            panic!("the form was left");
        };
        // The number stays, to be fixed if it is refused.
        assert_eq!(form.values, [" +1 555 0200 ", ""]);
    }
}
