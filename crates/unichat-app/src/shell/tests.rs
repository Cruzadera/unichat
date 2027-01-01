//! The whole window over the Matrix adapter, against the fake homeserver.

use std::{
    fs,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

use eframe::egui::{Key, Modifiers, Theme, accesskit::Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};
use fake_homeserver::{Homeserver, PASSWORD, USER_NAME};
use serde_json::json;
use unichat_core::{Secret, SecretStore, SecretStoreError};

use super::*;
use crate::{
    accounts::{MatrixAccounts, SyntheticAccounts},
    appearance::DesktopTheme,
    migrate::{Migration, OldService, Was},
    own_backend::{OwnBackend, Service},
    theme,
};

#[derive(Clone, Default)]
struct MemoryStore {
    secret: Arc<Mutex<Option<Secret>>>,
    broken: bool,
}

impl MemoryStore {
    fn check(&self) -> Result<(), SecretStoreError> {
        if self.broken {
            return Err(SecretStoreError("synthetic failure".into()));
        }
        Ok(())
    }

    fn is_empty(&self) -> bool {
        self.secret.lock().unwrap().is_none()
    }
}

impl SecretStore for MemoryStore {
    fn load(&self) -> Result<Option<Secret>, SecretStoreError> {
        self.check()?;
        Ok(self.secret.lock().unwrap().clone())
    }

    fn save(&self, secret: &Secret) -> Result<(), SecretStoreError> {
        self.check()?;
        *self.secret.lock().unwrap() = Some(secret.clone());
        Ok(())
    }

    fn delete(&self) -> Result<(), SecretStoreError> {
        self.check()?;
        *self.secret.lock().unwrap() = None;
        Ok(())
    }
}

type Window = Harness<'static, Option<Shell>>;

fn window(store: &MemoryStore) -> Window {
    window_of(Arc::new(MatrixAccounts::new(store.clone())))
}

fn window_of(accounts: Arc<dyn Accounts>) -> Window {
    window_importing(accounts, None)
}

/// A window that offers importing from the settings file of TuiMessenger.
fn window_importing(accounts: Arc<dyn Accounts>, source: Option<PathBuf>) -> Window {
    crate::app::tests::plain_emoji();
    let mut themed = false;
    Harness::builder()
        .allow_missing_glyphs()
        // As tall as the app opens.
        .with_size([900.0, 720.0])
        .build_ui_state(
            move |ui, shell: &mut Option<Shell>| {
                if !themed {
                    // New fonts take effect on the next frame.
                    theme::install(ui.ctx());
                    themed = true;
                    ui.ctx().request_repaint();
                    return;
                }
                let shell = shell.get_or_insert_with(|| {
                    Shell::new(ui.ctx(), accounts.clone(), None).importing_from(source.clone())
                });
                shell.receive();
                shell.show(ui);
            },
            None,
        )
}

/// A window over invented conversations, with its settings at `settings`, on
/// a desktop that prefers `desktop`.
fn themed_window(settings: PathBuf, desktop: DesktopTheme) -> Window {
    crate::app::tests::plain_emoji();
    let mut themed = false;
    Harness::builder()
        .allow_missing_glyphs()
        .with_size([900.0, 720.0])
        .build_ui_state(
            move |ui, shell: &mut Option<Shell>| {
                if !themed {
                    theme::install(ui.ctx());
                    themed = true;
                    ui.ctx().request_repaint();
                    return;
                }
                let shell = shell.get_or_insert_with(|| {
                    let accounts = Arc::new(SyntheticAccounts);
                    Shell::new(ui.ctx(), accounts, Some(settings.clone()))
                        .following(desktop.clone())
                });
                shell.receive();
                shell.show(ui);
            },
            None,
        )
}

fn choose_theme(window: &mut Window, choice: &str) {
    wait_for(window, "Settings");
    if window.query_by_label("Close settings").is_none() {
        press_button(window, "Settings");
    }
    // Only a pointer closes the list, so it may still be open.
    if window.query_by_label(choice).is_none() {
        window
            .get_by_role_and_label(Role::ComboBox, "Theme")
            .click_accesskit();
        wait_for(window, choice);
    }
    window.get_by_label(choice).click_accesskit();
    window.step();
    window.step();
}

#[test]
fn the_theme_chosen_in_settings_applies_at_once_and_is_kept() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("settings.conf");
    let mut window = themed_window(path.clone(), DesktopTheme::default());
    window.step();
    window.step();
    assert_eq!(window.ctx.theme(), Theme::Dark);
    choose_theme(&mut window, "Light");
    assert_eq!(window.ctx.theme(), Theme::Light);
    drop(window);

    let mut window = themed_window(path, DesktopTheme::default());
    wait_for(&mut window, "Settings");
    assert_eq!(window.ctx.theme(), Theme::Light);
    choose_theme(&mut window, "Dark");
    assert_eq!(window.ctx.theme(), Theme::Dark);
}

#[test]
fn the_system_choice_follows_the_desktop_and_the_others_do_not() {
    let directory = tempfile::tempdir().unwrap();
    let desktop = DesktopTheme::default();
    let mut window = themed_window(directory.path().join("settings.conf"), desktop.clone());
    wait_for(&mut window, "Settings");
    for preferred in [Theme::Light, Theme::Dark, Theme::Light] {
        desktop.set(preferred);
        window.step();
        window.step();
        assert_eq!(window.ctx.theme(), preferred);
    }
    choose_theme(&mut window, "Dark");
    assert_eq!(window.ctx.theme(), Theme::Dark);
    choose_theme(&mut window, "System");
    assert_eq!(window.ctx.theme(), Theme::Light);
}

/// Clicks a button as a screen reader does: Settings is taller than the
/// window, and a pointer would miss what is below it.
fn press_button(window: &mut Window, label: &str) {
    window
        .get_by_role_and_label(Role::Button, label)
        .click_accesskit();
    window.step();
}

/// Asks to log out in Settings and confirms it.
fn log_out(window: &mut Window) {
    for label in ["Settings", "Log out…", "Log out"] {
        let started = Instant::now();
        while window.query_by_label(label).is_none() {
            assert!(
                started.elapsed() < Duration::from_secs(5),
                "{label:?} never appeared"
            );
            window.step();
        }
        press_button(window, label);
    }
}

/// Runs frames until a widget whose name contains `label` appears.
fn wait_for(window: &mut Window, label: &str) {
    let started = Instant::now();
    while window.query_all_by_label_contains(label).next().is_none() {
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "{label:?} never appeared"
        );
        std::thread::sleep(Duration::from_millis(5));
        window.step();
    }
}

fn type_into(window: &mut Window, label: &str, text: &str) {
    window.get_by_role_and_label(Role::TextInput, label).focus();
    window.step();
    window
        .get_by_role_and_label(Role::TextInput, label)
        .type_text(text);
    window.step();
}

fn log_in(window: &mut Window, server: &Homeserver, password: &str) {
    wait_for(window, "Address");
    window.state_mut().as_mut().unwrap().form.address = server.url.clone();
    type_into(window, "User", USER_NAME);
    type_password(window, password);
    // egui records an undo point once the text has been still for a while.
    for _ in 0..40 {
        window.step();
    }
    window.get_by_role_and_label(Role::Button, "Log in").click();
    window.step();
}

fn type_password(window: &mut Window, password: &str) {
    let field = |window: &Window, act: &dyn Fn(egui_kittest::Node<'_>)| {
        act(window.get_by_role_and_label(Role::PasswordInput, "Password"));
    };
    field(window, &|field| field.focus());
    window.step();
    field(window, &|field| field.type_text(password));
    window.step();
}

/// Asserts that undoing in the password field brings nothing back.
fn assert_password_is_gone(window: &mut Window) {
    type_password(window, "");
    for _ in 0..3 {
        window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        window.step();
        window.step();
        assert_eq!(window.state().as_ref().unwrap().form.password, "");
    }
}

fn server() -> Homeserver {
    let server = Homeserver::start();
    server.load_sample(1_000_000_000);
    server
}

#[test]
fn logging_in_lists_the_rooms_of_the_backend() {
    let (server, store) = (server(), MemoryStore::default());
    let mut window = window(&store);
    log_in(&mut window, &server, PASSWORD);
    wait_for(&mut window, "María Sample, WhatsApp");
    window.get_by_label("Rust Study Group, Telegram");
    window.get_by_label("Unlabelled Room");
    assert!(!store.is_empty());
}

#[test]
fn opening_a_room_shows_its_history_from_the_backend() {
    let (server, store) = (server(), MemoryStore::default());
    let mut window = window(&store);
    log_in(&mut window, &server, PASSWORD);
    wait_for(&mut window, "María Sample, WhatsApp");
    window.get_by_label("María Sample, WhatsApp").click();
    wait_for(&mut window, "María Sample: See you at the station!");
    window.get_by_label_contains("Do not forget the tickets");
}

#[test]
fn a_composed_message_with_an_emoji_reaches_the_backend() {
    let (server, store) = (server(), MemoryStore::default());
    let mut window = window(&store);
    log_in(&mut window, &server, PASSWORD);
    wait_for(&mut window, "María Sample, WhatsApp");
    window.get_by_label("María Sample, WhatsApp").click();
    wait_for(&mut window, "Message");
    window.get_by_label("Message").focus();
    window.step();
    window.get_by_label("Message").type_text("On my way ");
    window.step();
    window.get_by_label("Emoji").click();
    wait_for(&mut window, "Search emoji");
    window.get_by_label("Search emoji").focus();
    window.step();
    window.get_by_label("Search emoji").type_text("rocket");
    window.step();
    window.step();
    window.get_by_label("rocket").click();
    window.step();
    window.step();
    window.key_press(Key::Enter);
    let started = Instant::now();
    while server.sent().is_empty() {
        assert!(started.elapsed() < Duration::from_secs(5), "nothing sent");
        window.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(server.sent()[0].2["body"], "On my way 🚀");
}

#[test]
fn a_saved_session_opens_without_logging_in() {
    let (server, store) = (server(), MemoryStore::default());
    let mut first = window(&store);
    log_in(&mut first, &server, PASSWORD);
    wait_for(&mut first, "María Sample");
    drop(first);

    let mut second = window(&store);
    wait_for(&mut second, "María Sample");
    assert_eq!(server.logins().len(), 1);
}

#[test]
fn a_wrong_password_is_explained_and_cleared() {
    let (server, store) = (server(), MemoryStore::default());
    let mut window = window(&store);
    log_in(&mut window, &server, "wrong");
    wait_for(&mut window, "Wrong user or password");
    let form = &window.state().as_ref().unwrap().form;
    assert_eq!(form.user, USER_NAME);
    assert_password_is_gone(&mut window);
    assert!(store.is_empty());
}

#[test]
fn logging_out_ends_and_forgets_the_session() {
    let (server, store) = (server(), MemoryStore::default());
    let mut window = window(&store);
    log_in(&mut window, &server, PASSWORD);
    wait_for(&mut window, "María Sample");
    log_out(&mut window);
    wait_for(&mut window, "Address");
    assert_eq!(server.logouts(), 1);
    assert!(store.is_empty());
    assert_password_is_gone(&mut window);
}

#[test]
fn logging_out_forgets_the_session_before_the_backend_answers() {
    let (server, store) = (server(), MemoryStore::default());
    let mut window = window(&store);
    log_in(&mut window, &server, PASSWORD);
    wait_for(&mut window, "María Sample");
    server.hold_logouts();
    log_out(&mut window);
    wait_for(&mut window, "Logging out");
    wait_until_empty(&store);
}

#[test]
fn synthetic_data_offers_no_logout() {
    let mut window = window_of(Arc::new(SyntheticAccounts));
    wait_for(&mut window, "María Sample");
    window.get_by_label("Settings").click();
    wait_for(&mut window, "Account");
    assert!(window.query_by_label_contains("Log out").is_none());
}

fn wait_until_empty(store: &MemoryStore) {
    let started = Instant::now();
    while !store.is_empty() {
        assert!(started.elapsed() < Duration::from_secs(5), "still stored");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_revoked_session_returns_to_the_login() {
    let (server, store) = (server(), MemoryStore::default());
    let mut window = window(&store);
    log_in(&mut window, &server, PASSWORD);
    wait_for(&mut window, "María Sample");
    server.queue_sync_status(401, json!({"errcode": "M_UNKNOWN_TOKEN", "error": "Gone"}));
    wait_for(&mut window, "Your session ended");
    wait_until_empty(&store);
    assert_password_is_gone(&mut window);
}

#[test]
fn without_secret_storage_the_login_still_works_and_warns() {
    let server = server();
    let store = MemoryStore {
        broken: true,
        ..MemoryStore::default()
    };
    let mut window = window(&store);
    wait_for(&mut window, "Could not look for a saved session");
    log_in(&mut window, &server, PASSWORD);
    wait_for(&mut window, "María Sample");
    window.get_by_label_contains("You will have to log in again next time");
}

#[test]
fn an_unreachable_backend_is_not_mistaken_for_an_empty_one() {
    let (server, store) = (server(), MemoryStore::default());
    let mut first = window(&store);
    log_in(&mut first, &server, PASSWORD);
    wait_for(&mut first, "María Sample");
    drop(first);
    drop(server);

    let mut second = window(&store);
    wait_for(&mut second, "The backend is not running");
}

fn is_focused(window: &Window, role: Role, label: &str) -> bool {
    let field = window.get_by_role_and_label(role, label);
    field.accesskit_node().is_focused()
}

#[test]
fn the_login_focuses_the_first_empty_field_once() {
    let mut window = window(&MemoryStore::default());
    wait_for(&mut window, "Address");
    window.step();
    window.step();
    assert!(is_focused(&window, Role::TextInput, "User"));
    window
        .get_by_role_and_label(Role::TextInput, "Address")
        .focus();
    for _ in 0..3 {
        window.step();
    }
    assert!(is_focused(&window, Role::TextInput, "Address"));
}

#[test]
fn a_refused_login_focuses_the_emptied_password() {
    let (server, store) = (server(), MemoryStore::default());
    let mut window = window(&store);
    log_in(&mut window, &server, "wrong");
    wait_for(&mut window, "Wrong user or password");
    window.step();
    window.step();
    assert!(is_focused(&window, Role::PasswordInput, "Password"));
}

#[test]
fn the_password_can_be_shown_and_is_hidden_again_after_submitting() {
    let (server, store) = (server(), MemoryStore::default());
    let mut window = window(&store);
    wait_for(&mut window, "Address");
    window.get_by_label("Show password").click();
    window.step();
    window.step();
    window.get_by_role_and_label(Role::TextInput, "Password");
    window.get_by_label("Hide password").click();
    window.step();
    window.step();
    window.get_by_role_and_label(Role::PasswordInput, "Password");

    window.get_by_label("Show password").click();
    window.step();
    window.state_mut().as_mut().unwrap().form.address = server.url.clone();
    type_into(&mut window, "User", USER_NAME);
    type_into(&mut window, "Password", "wrong");
    for _ in 0..40 {
        window.step();
    }
    window.get_by_role_and_label(Role::Button, "Log in").click();
    window.step();
    wait_for(&mut window, "Wrong user or password");
    window.get_by_role_and_label(Role::PasswordInput, "Password");
    assert_password_is_gone(&mut window);
}

#[derive(Clone, Default)]
struct Counted(Arc<Mutex<(Vec<usize>, Vec<crate::tray::Asked>)>>);

impl crate::tray::Tray for Counted {
    fn show_unread(&mut self, unread: usize) {
        self.0.lock().unwrap().0.push(unread);
    }

    fn asked(&mut self) -> Vec<crate::tray::Asked> {
        std::mem::take(&mut self.0.lock().unwrap().1)
    }
}

#[test]
fn unread_chats_reach_the_tray_and_quitting_there_closes_the_window() {
    let mut window = window_of(Arc::new(SyntheticAccounts));
    let counted = Counted::default();
    let started = Instant::now();
    while window.query_by_label("Settings").is_none() {
        assert!(started.elapsed() < Duration::from_secs(20));
        window.step();
    }
    let shell = window.state_mut().as_mut().unwrap();
    shell.tray = Some(Box::new(counted.clone()));
    shell.tend_tray();
    let waiting = match &shell.screen {
        Screen::Conversations(app) => app.unread_chats(),
        _ => 0,
    };
    assert!(waiting > 1);
    assert_eq!(counted.0.lock().unwrap().0, [waiting]);
    // Told only when it changes.
    shell.tend_tray();
    assert_eq!(counted.0.lock().unwrap().0.len(), 1);
    shell.screen = Screen::LogIn;
    shell.tend_tray();
    assert_eq!(counted.0.lock().unwrap().0, [waiting, 0]);
    counted.0.lock().unwrap().1.push(crate::tray::Asked::Quit);
    shell.tend_tray();
    window.step();
    let root = &window.output().viewport_output[&eframe::egui::ViewportId::ROOT];
    let closes = eframe::egui::ViewportCommand::Close;
    assert!(root.commands.contains(&closes), "{:?}", root.commands);
}

/// A packaged backend served by the fake homeserver.
#[derive(Clone)]
struct FakeService {
    server: Arc<Homeserver>,
    state: Arc<Mutex<ServiceState>>,
}

struct ServiceState {
    installed: bool,
    running: bool,
    /// What the installed program is, and what the running one was.
    installed_version: &'static str,
    running_version: &'static str,
    /// Starting it does not make it answer.
    broken: bool,
    /// Its `/versions`, when not the usual one.
    answers: Option<serde_json::Value>,
    /// Setting the password fails.
    refuses_passwords: bool,
    /// TuiMessenger is opened while the password is refused.
    opened_meanwhile: bool,
    /// Once a password is set, it cannot be stopped.
    stuck: bool,
    /// TuiMessenger's folder: a start with it in place is recorded as such.
    watched: Option<PathBuf>,
    calls: Vec<&'static str>,
}

impl FakeService {
    fn new(server: &Arc<Homeserver>) -> Self {
        server.set_versions(None);
        Self {
            server: server.clone(),
            state: Arc::new(Mutex::new(ServiceState {
                installed: true,
                running: false,
                installed_version: "new",
                running_version: "new",
                broken: false,
                answers: None,
                refuses_passwords: false,
                opened_meanwhile: false,
                stuck: false,
                watched: None,
                calls: Vec::new(),
            })),
        }
    }

    fn set(&self, change: impl FnOnce(&mut ServiceState)) {
        change(&mut self.state.lock().unwrap());
    }

    /// It runs already, as `version`.
    fn running(self, version: &'static str) -> Self {
        self.set(|state| {
            state.running = true;
            state.running_version = version;
        });
        self.announce();
        self
    }

    fn announce(&self) {
        let state = self.state.lock().unwrap();
        let answers = (state.running && !state.broken).then(|| {
            let usual = || fake_homeserver::backend_versions(state.running_version);
            state.answers.clone().unwrap_or_else(usual)
        });
        self.server.set_versions(answers);
    }

    fn calls(&self) -> Vec<&'static str> {
        std::mem::take(&mut self.state.lock().unwrap().calls)
    }
}

impl Service for FakeService {
    fn is_installed(&self) -> bool {
        self.state.lock().unwrap().installed
    }

    fn start(&self) -> Result<(), String> {
        self.set(|state| {
            let beside = state.watched.as_ref().is_some_and(|old| old.exists());
            state.calls.push(if beside {
                "start beside TuiMessenger"
            } else {
                "start"
            });
            if !state.running {
                state.running = true;
                state.running_version = state.installed_version;
                self.server.restart_networks();
            }
        });
        self.announce();
        Ok(())
    }

    fn stop(&self) -> Result<(), String> {
        {
            let state = self.state.lock().unwrap();
            if state.stuck && state.calls.contains(&"set password") {
                return Err("it did not stop".into());
            }
        }
        self.set(|state| {
            state.calls.push("stop");
            state.running = false;
        });
        self.announce();
        Ok(())
    }

    fn installed_version(&self) -> Option<String> {
        Some(self.state.lock().unwrap().installed_version.into())
    }

    fn set_password(&self, password: &Secret) -> Result<(), String> {
        let running = self.state.lock().unwrap().running;
        if running {
            return Err("it is running".into());
        }
        self.set(|state| state.calls.push("set password"));
        if self.state.lock().unwrap().refuses_passwords {
            // As TuiMessenger does when it is opened and finds no folder.
            let state = self.state.lock().unwrap();
            if let Some(old) = state.watched.as_ref().filter(|_| state.opened_meanwhile)
                && !old.exists()
            {
                fs::create_dir(old).unwrap();
                fs::write(old.join("store.db"), "new and empty").unwrap();
            }
            drop(state);
            return Err("no room".into());
        }
        self.server.set_password(password.expose());
        Ok(())
    }
}

/// UniChat on a computer with the package: what is kept between openings.
struct Packaged {
    server: Arc<Homeserver>,
    service: FakeService,
    sessions: MemoryStore,
    passwords: MemoryStore,
}

impl Packaged {
    fn new() -> Self {
        let server = Arc::new(server());
        Self {
            service: FakeService::new(&server),
            server,
            sessions: MemoryStore::default(),
            passwords: MemoryStore::default(),
        }
    }

    fn open(&self) -> Window {
        window_of(Arc::new(self.accounts()))
    }

    fn accounts(&self) -> MatrixAccounts<MemoryStore> {
        let own = OwnBackend {
            service: Box::new(self.service.clone()),
            passwords: Box::new(self.passwords.clone()),
            address: self.server.url.clone(),
            patience: Duration::from_millis(300),
        };
        MatrixAccounts::new(self.sessions.clone()).managing(own)
    }

    fn password(&self) -> Option<Secret> {
        self.passwords.secret.lock().unwrap().clone()
    }
}

const CONNECT: &str = "Connect to UniChat's backend";

#[test]
fn opening_it_the_first_time_reaches_the_conversations_with_nothing_to_type() {
    let packaged = Packaged::new();
    let mut window = packaged.open();
    wait_for(&mut window, "María Sample");
    assert_eq!(packaged.service.calls(), ["stop", "set password", "start"]);
    let password = packaged.password().expect("the password is kept");
    assert!(password.expose().len() >= 32);
    let logins = packaged.server.logins();
    assert_eq!(logins.len(), 1);
    assert_eq!(logins[0]["identifier"]["user"], "me");
    assert_eq!(logins[0]["password"], password.expose());
    assert!(!packaged.sessions.is_empty());
}

#[test]
fn opening_it_again_only_makes_sure_the_backend_runs() {
    let packaged = Packaged::new();
    let mut first = packaged.open();
    wait_for(&mut first, "María Sample");
    drop(first);
    packaged.service.calls();
    // As after restarting the computer.
    packaged.service.set(|state| state.running = false);
    packaged.service.announce();

    let mut second = packaged.open();
    wait_for(&mut second, "María Sample");
    assert_eq!(packaged.service.calls(), ["start"]);
    assert_eq!(packaged.server.logins().len(), 1);
}

#[test]
fn a_backend_older_than_the_installed_one_is_restarted() {
    let packaged = Packaged::new();
    let mut first = packaged.open();
    wait_for(&mut first, "María Sample");
    drop(first);
    packaged.service.calls();
    packaged
        .service
        .set(|state| state.installed_version = "newer");

    let mut second = packaged.open();
    wait_for(&mut second, "María Sample");
    assert_eq!(packaged.service.calls(), ["start", "stop", "start"]);
    assert_eq!(
        packaged.service.state.lock().unwrap().running_version,
        "newer"
    );
}

#[test]
fn one_started_by_hand_before_is_given_the_password_while_stopped() {
    let mut packaged = Packaged::new();
    packaged.service = packaged.service.clone().running("old");
    let mut window = packaged.open();
    wait_for(&mut window, "María Sample");
    assert_eq!(packaged.service.calls(), ["stop", "set password", "start"]);
    assert_eq!(
        packaged.service.state.lock().unwrap().running_version,
        "new"
    );
}

#[test]
fn a_backend_that_does_not_start_is_told_on_the_login() {
    let packaged = Packaged::new();
    packaged.service.set(|state| state.broken = true);
    let mut window = packaged.open();
    wait_for(&mut window, "UniChat's backend did not start");
    window.get_by_label_contains("journalctl --user -u unichat-backend");
    window.get_by_role_and_label(Role::Button, CONNECT);
    assert!(packaged.sessions.is_empty());
}

#[test]
fn a_backend_that_stops_starting_is_told_over_the_conversations() {
    let packaged = Packaged::new();
    let mut first = packaged.open();
    wait_for(&mut first, "María Sample");
    drop(first);
    packaged.service.set(|state| {
        state.broken = true;
        state.running = false;
    });
    packaged.service.announce();

    let mut second = packaged.open();
    wait_for(&mut second, "UniChat's backend did not start");
    // The warning goes once it answers.
    packaged.service.set(|state| state.broken = false);
    packaged.service.announce();
    wait_for(&mut second, "María Sample");
    for _ in 0..5 {
        second.step();
    }
    assert!(second.query_by_label_contains("did not start").is_none());
}

#[test]
fn an_incompatible_backend_is_warned_of_and_not_given_the_password() {
    let packaged = Packaged::new();
    let old = json!({"versions": ["v1.11"]});
    packaged
        .service
        .set(|state| state.answers = Some(old.clone()));
    let mut window = packaged.open();
    wait_for(&mut window, "is not compatible with this UniChat");
    assert!(packaged.server.logins().is_empty());
    drop(window);

    // With a session from when it was compatible.
    packaged.service.set(|state| state.answers = None);
    packaged.service.announce();
    let mut window = packaged.open();
    wait_for(&mut window, "María Sample");
    drop(window);
    packaged.service.set(|state| state.answers = Some(old));
    packaged.service.announce();
    let mut window = packaged.open();
    wait_for(&mut window, "is not compatible with this UniChat");
    wait_for(&mut window, "María Sample");
}

#[test]
fn a_password_the_backend_refuses_is_replaced() {
    let packaged = Packaged::new();
    packaged
        .passwords
        .save(&Secret::new("forgotten by the backend"))
        .unwrap();
    let mut window = packaged.open();
    wait_for(&mut window, "María Sample");
    assert_ne!(
        packaged.password().unwrap().expose(),
        "forgotten by the backend"
    );
    assert!(packaged.service.calls().contains(&"set password"));
}

#[test]
fn logging_out_lasts_until_the_owner_connects_again() {
    let packaged = Packaged::new();
    let mut first = packaged.open();
    wait_for(&mut first, "María Sample");
    let password = packaged.password().unwrap();
    log_out(&mut first);
    wait_for(&mut first, "Address");
    drop(first);
    packaged.service.calls();

    let mut second = packaged.open();
    wait_for(&mut second, "Address");
    assert_eq!(packaged.server.logins().len(), 1);
    second.get_by_role_and_label(Role::Button, CONNECT).click();
    wait_for(&mut second, "María Sample");
    // The same password, set once.
    assert_eq!(packaged.password(), Some(password));
    assert!(!packaged.service.calls().contains(&"set password"));
}

#[test]
fn a_typed_password_does_not_outlive_connecting_to_the_own_backend() {
    let packaged = Packaged::new();
    packaged.service.set(|state| state.broken = true);
    let mut window = packaged.open();
    wait_for(&mut window, "UniChat's backend did not start");
    type_password(&mut window, "typed-for-another-backend");
    packaged.service.set(|state| state.broken = false);
    packaged.service.announce();
    window.get_by_role_and_label(Role::Button, CONNECT).click();
    wait_for(&mut window, "María Sample");
    log_out(&mut window);
    wait_for(&mut window, "Address");
    assert_eq!(window.state().as_ref().unwrap().form.password, "");
    assert_password_is_gone(&mut window);
}

#[test]
fn an_unusable_password_store_touches_neither_service_nor_backend() {
    let mut packaged = Packaged::new();
    packaged.passwords.broken = true;
    let mut window = packaged.open();
    wait_for(&mut window, "Could not reach the keyring");
    assert!(packaged.service.calls().is_empty());
    assert!(packaged.server.logins().is_empty());
}

#[test]
fn a_backend_that_is_down_keeps_the_kept_password() {
    let packaged = Packaged::new();
    packaged
        .passwords
        .save(&Secret::new("kept-password"))
        .unwrap();
    packaged.service.set(|state| state.broken = true);
    let mut window = packaged.open();
    wait_for(&mut window, "UniChat's backend did not start");
    assert_eq!(packaged.password(), Some(Secret::new("kept-password")));
    assert_eq!(packaged.service.calls(), ["start"]);
    assert!(packaged.server.logins().is_empty());
}

#[test]
fn the_packaged_session_ending_is_still_replaced_at_the_next_opening() {
    let packaged = Packaged::new();
    let mut first = packaged.open();
    wait_for(&mut first, "María Sample");
    let password = packaged.password();
    packaged
        .server
        .queue_sync_status(401, json!({"errcode": "M_UNKNOWN_TOKEN", "error": "Gone"}));
    wait_for(&mut first, "Your session ended");
    assert!(packaged.sessions.is_empty());
    drop(first);
    packaged.service.calls();
    let mut second = packaged.open();
    wait_for(&mut second, "María Sample");
    assert_eq!(packaged.server.logins().len(), 2);
    assert_eq!(packaged.password(), password);
    assert!(!packaged.service.calls().contains(&"set password"));
}

#[test]
fn another_backend_ending_its_session_is_not_replaced_by_the_packaged_one() {
    let packaged = Packaged::new();
    let other = server();
    let mut first = window(&packaged.sessions);
    log_in(&mut first, &other, PASSWORD);
    wait_for(&mut first, "María Sample");
    drop(first);

    let mut second = packaged.open();
    wait_for(&mut second, "María Sample");
    other.queue_sync_status(401, json!({"errcode": "M_UNKNOWN_TOKEN", "error": "Gone"}));
    wait_for(&mut second, "Your session ended");
    drop(second);

    let mut third = packaged.open();
    wait_for(&mut third, "Address");
    assert!(packaged.service.calls().is_empty());
    assert!(packaged.server.logins().is_empty());
}

#[test]
fn a_session_of_another_backend_leaves_the_packaged_one_alone() {
    let packaged = Packaged::new();
    let other = server();
    let mut first = window(&packaged.sessions);
    log_in(&mut first, &other, PASSWORD);
    wait_for(&mut first, "María Sample");
    drop(first);

    let mut second = packaged.open();
    wait_for(&mut second, "María Sample");
    assert!(packaged.service.calls().is_empty());
    assert_eq!(packaged.password(), None);
}

#[test]
fn without_the_package_the_login_is_as_before() {
    let packaged = Packaged::new();
    packaged.service.set(|state| state.installed = false);
    let mut window = packaged.open();
    wait_for(&mut window, "Address");
    assert!(window.query_by_label(CONNECT).is_none());
    assert!(packaged.service.calls().is_empty());
    let address = window.get_by_role_and_label(Role::TextInput, "Address");
    assert_eq!(address.value().as_deref(), Some("http://127.0.0.1:28008"));
}

#[test]
fn the_offline_view_says_how_to_start_the_backend_unichat_runs() {
    // Nothing is loaded, and the sync fails.
    let server = Arc::new(Homeserver::start());
    for _ in 0..10 {
        server.queue_sync_status(500, json!({"errcode": "M_UNKNOWN", "error": "Down"}));
    }
    let packaged = Packaged {
        service: FakeService::new(&server),
        server,
        sessions: MemoryStore::default(),
        passwords: MemoryStore::default(),
    };
    let mut window = packaged.open();
    wait_for(&mut window, "The backend is not running");
    window.get_by_label_contains("systemctl --user start unichat-backend");
}

#[test]
fn the_offline_view_of_another_backend_names_no_command() {
    let server = Homeserver::start();
    for _ in 0..10 {
        server.queue_sync_status(500, json!({"errcode": "M_UNKNOWN", "error": "Down"}));
    }
    let mut window = window(&MemoryStore::default());
    log_in(&mut window, &server, PASSWORD);
    wait_for(&mut window, "The backend is not running");
    assert!(window.query_by_label_contains("systemctl").is_none());
}

/// TuiMessenger's service, which records its calls among the packaged one's.
#[derive(Clone)]
struct FakeOld {
    service: FakeService,
    state: Arc<Mutex<Was>>,
    /// Once turned off, it cannot be stopped again.
    stuck: Arc<AtomicBool>,
    /// Stopping it waits for this.
    gate: Arc<Mutex<Option<mpsc::Receiver<()>>>>,
}

impl FakeOld {
    fn record(&self, call: &'static str) {
        self.service.set(|state| state.calls.push(call));
    }
}

impl OldService for FakeOld {
    fn data_dir(&self) -> Option<PathBuf> {
        None
    }

    fn state(&self) -> Result<Was, String> {
        Ok(*self.state.lock().unwrap())
    }

    fn stop(&self) -> Result<(), String> {
        let turned_off = self
            .service
            .state
            .lock()
            .unwrap()
            .calls
            .contains(&"old disable");
        if turned_off && self.stuck.load(Ordering::Relaxed) {
            return Err("it did not stop".into());
        }
        self.record("old stop");
        if let Some(gate) = self.gate.lock().unwrap().take() {
            let _ = gate.recv();
        }
        self.state.lock().unwrap().running = false;
        Ok(())
    }

    fn disable(&self) -> Result<(), String> {
        self.record("old disable");
        self.state.lock().unwrap().at_login = false;
        Ok(())
    }

    fn restore(&self, was: Was) -> Result<(), String> {
        self.record("old restore");
        *self.state.lock().unwrap() = was;
        Ok(())
    }
}

const IN_USE: Was = Was {
    running: true,
    at_login: true,
};

/// A computer with TuiMessenger's data beside the package, all invented.
struct Beside {
    packaged: Packaged,
    old: FakeOld,
    root: PathBuf,
}

impl Beside {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("unichat-move-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for (file, text) in [
            ("tuimessenger/store.db", "chats of TuiMessenger"),
            ("tuimessenger/whatsapp/bridge.db", "keys"),
            ("tuimessenger/config.yaml", "networks: [whatsapp]"),
            ("tuimessenger/tui/client.db", "of its terminal"),
        ] {
            let path = root.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        let packaged = Packaged::new();
        packaged
            .service
            .set(|state| state.watched = Some(root.join("tuimessenger")));
        let old = FakeOld {
            service: packaged.service.clone(),
            state: Arc::new(Mutex::new(IN_USE)),
            stuck: Arc::default(),
            gate: Arc::default(),
        };
        Self {
            packaged,
            old,
            root,
        }
    }

    fn open(&self) -> Window {
        let migration = Migration {
            old: Box::new(self.old.clone()),
            from: self.root.join("tuimessenger"),
            to: self.root.join("unichat-backend"),
        };
        window_importing(
            Arc::new(self.packaged.accounts().moving_from(migration)),
            Some(self.root.join("none.yaml")),
        )
    }

    /// Opened, with UniChat's backend already holding data of its own.
    fn opened(&self) -> Window {
        let mut window = self.open();
        wait_for(&mut window, "María Sample");
        let own = self.root.join("unichat-backend");
        fs::create_dir_all(&own).unwrap();
        fs::write(own.join("store.db"), "of its own").unwrap();
        self.packaged.service.calls();
        window
    }

    fn folders(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(&self.root)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn read(&self, file: &str) -> String {
        fs::read_to_string(self.root.join(file)).unwrap()
    }

    /// The folder whose name starts with `prefix`.
    fn folder(&self, prefix: &str) -> String {
        let found = self
            .folders()
            .into_iter()
            .find(|name| name.starts_with(prefix));
        found.unwrap_or_else(|| panic!("no {prefix} among {:?}", self.folders()))
    }

    /// All is back; a copy that was put in place may be kept beside it.
    fn assert_as_it_was(&self) {
        let mut folders = self.folders();
        folders.retain(|name| !name.starts_with("unichat-backend.failed-"));
        assert_eq!(folders, ["tuimessenger", "unichat-backend"]);
        assert_eq!(self.read("tuimessenger/store.db"), "chats of TuiMessenger");
        assert_eq!(self.read("tuimessenger/whatsapp/bridge.db"), "keys");
        assert_eq!(self.read("tuimessenger/tui/client.db"), "of its terminal");
        assert_eq!(self.read("unichat-backend/store.db"), "of its own");
        assert_eq!(*self.old.state.lock().unwrap(), IN_USE);
    }
}

impl Drop for Beside {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

const MOVE: &str = "Move accounts…";

/// Clicks each button in turn, once it is there.
fn press(window: &mut Window, labels: &[&str]) {
    for label in labels {
        let started = Instant::now();
        while window
            .query_by_role_and_label(Role::Button, label)
            .is_none()
        {
            assert!(
                started.elapsed() < Duration::from_secs(5),
                "{label:?} never appeared"
            );
            std::thread::sleep(Duration::from_millis(5));
            window.step();
        }
        press_button(window, label);
    }
}

#[test]
fn nothing_is_moved_until_it_is_asked_for_and_confirmed() {
    let beside = Beside::new("asked");
    let mut window = beside.opened();
    press(&mut window, &["Settings", MOVE]);
    wait_for(&mut window, "Move from TuiMessenger?");
    press(&mut window, &["Cancel"]);
    for _ in 0..5 {
        window.step();
    }
    assert!(window.query_by_label("Move from TuiMessenger?").is_none());
    assert!(beside.packaged.service.calls().is_empty());
    beside.assert_as_it_was();
}

#[test]
fn a_move_sets_the_old_data_aside_and_only_then_starts_on_a_copy_of_it() {
    let beside = Beside::new("done");
    let mut window = beside.opened();
    press(&mut window, &["Settings", MOVE, "Move"]);
    wait_for(&mut window, "Moved from TuiMessenger");
    wait_for(&mut window, "María Sample");
    // The old service is stopped and its folder gone before anything starts.
    assert_eq!(
        beside.packaged.service.calls(),
        [
            "old stop",
            "stop",
            "old disable",
            "stop",
            "set password",
            "start"
        ]
    );
    let backup = beside.folder("tuimessenger.before-unichat-");
    let replaced = beside.folder("unichat-backend.replaced-");
    assert_eq!(
        beside.folders(),
        [backup.clone(), "unichat-backend".into(), replaced.clone()]
    );
    for (file, text) in [
        ("store.db", "chats of TuiMessenger"),
        ("whatsapp/bridge.db", "keys"),
        ("config.yaml", "networks: [whatsapp]"),
    ] {
        assert_eq!(beside.read(&format!("{backup}/{file}")), text);
        assert_eq!(beside.read(&format!("unichat-backend/{file}")), text);
    }
    assert_eq!(
        beside.read(&format!("{backup}/tui/client.db")),
        "of its terminal"
    );
    assert!(!beside.root.join("unichat-backend/tui").exists());
    assert_eq!(beside.read(&format!("{replaced}/store.db")), "of its own");
    window.get_by_label_contains(&backup);
    assert_eq!(*beside.old.state.lock().unwrap(), Was::default());
    let logins = beside.packaged.server.logins();
    let password = beside.packaged.password().unwrap();
    assert_eq!(logins.last().unwrap()["password"], password.expose());
    // There is nothing left to move, not even once TuiMessenger is opened
    // again and starts over in an empty folder.
    drop(window);
    fs::create_dir(beside.root.join("tuimessenger")).unwrap();
    fs::write(beside.root.join("tuimessenger/store.db"), "new and empty").unwrap();
    let mut window = beside.open();
    wait_for(&mut window, "María Sample");
    press(&mut window, &["Settings"]);
    wait_for(&mut window, "Import from TuiMessenger");
    assert!(window.query_by_label(MOVE).is_none());
}

#[test]
fn a_move_whose_backend_does_not_start_leaves_tuimessenger_as_it_was() {
    let beside = Beside::new("failed");
    // UniChat is logged in to TuiMessenger.
    let tuimessenger = server();
    let session = unichat_matrix::login(&tuimessenger.url, USER_NAME, &Secret::new(PASSWORD));
    let session = session.unwrap().to_secret();
    beside.packaged.sessions.save(&session).unwrap();
    let mut window = beside.open();
    wait_for(&mut window, "María Sample");
    let own = beside.root.join("unichat-backend");
    fs::create_dir_all(&own).unwrap();
    fs::write(own.join("store.db"), "of its own").unwrap();
    beside.packaged.service.set(|state| state.broken = true);

    press(&mut window, &["Settings", MOVE, "Move"]);
    wait_for(&mut window, "Nothing was moved from TuiMessenger");
    window.get_by_label_contains("did not start");
    wait_for(&mut window, "María Sample");
    beside.assert_as_it_was();
    assert_eq!(
        beside.packaged.service.calls(),
        [
            "old stop",
            "stop",
            "old disable",
            "stop",
            "set password",
            "start",
            "stop",
            "old restore"
        ]
    );
    let kept = beside.packaged.sessions.load().unwrap().unwrap();
    assert_eq!(kept.expose(), session.expose());
    // What the backend may have received in the copy is not thrown away.
    let used = beside.folder("unichat-backend.failed-");
    assert_eq!(
        beside.read(&format!("{used}/store.db")),
        "chats of TuiMessenger"
    );
    window.get_by_label_contains(&used);
}

#[test]
fn a_password_that_cannot_be_set_starts_no_backend() {
    let beside = Beside::new("password");
    let mut window = beside.opened();
    beside
        .packaged
        .service
        .set(|state| state.refuses_passwords = true);
    press(&mut window, &["Settings", MOVE, "Move"]);
    wait_for(&mut window, "Nothing was moved from TuiMessenger");
    window.get_by_label_contains("no room");
    beside.assert_as_it_was();
    let calls = beside.packaged.service.calls();
    let failed = calls
        .iter()
        .position(|call| *call == "set password")
        .unwrap();
    // Only the account of before is opened again, on the data it had.
    assert_eq!(
        calls[failed + 1..],
        ["stop", "old restore", "start beside TuiMessenger"]
    );
}

#[test]
fn tuimessenger_open_by_hand_is_not_moved() {
    // Each on its own computer: the notice of one must not stand for the next.
    for (name, lock) in [("open", "backend.lock"), ("open-terminal", "tui/lock")] {
        let beside = Beside::new(name);
        let mut window = beside.opened();
        let path = beside.root.join("tuimessenger").join(lock);
        let _held = unichat_store::lock_file(&path).unwrap().unwrap();
        press(&mut window, &["Settings", MOVE, "Move"]);
        wait_for(&mut window, "TuiMessenger is still running");
        beside.assert_as_it_was();
        // UniChat's own account is opened again, on the data it had.
        assert_eq!(
            beside.packaged.service.calls(),
            ["old stop", "old restore", "start beside TuiMessenger"],
            "{lock}"
        );
    }
}

#[test]
fn a_backend_that_cannot_be_stopped_keeps_tuimessenger_off() {
    let beside = Beside::new("stuck");
    let mut window = beside.opened();
    beside.packaged.service.set(|state| {
        state.broken = true;
        state.stuck = true;
    });
    press(&mut window, &["Settings", MOVE, "Move"]);
    wait_for(&mut window, "TuiMessenger is left turned off");
    let backup = beside.folder("tuimessenger.before-unichat-");
    window.get_by_label_contains(&backup);
    assert!(!beside.root.join("tuimessenger").exists());
    assert_eq!(
        beside.read(&format!("{backup}/store.db")),
        "chats of TuiMessenger"
    );
    assert!(!beside.packaged.service.calls().contains(&"old restore"));
}

#[test]
fn closing_the_window_waits_for_the_move() {
    let beside = Beside::new("closing");
    let mut window = beside.opened();
    let (release, gate) = mpsc::channel();
    *beside.old.gate.lock().unwrap() = Some(gate);
    press(&mut window, &["Settings", MOVE, "Move"]);
    wait_for(&mut window, "Keep UniChat open");
    let root = eframe::egui::ViewportId::ROOT;
    let close = eframe::egui::ViewportEvent::Close;
    window
        .input_mut()
        .viewports
        .get_mut(&root)
        .unwrap()
        .events
        .push(close);
    window.step();
    let commands = &window.output().viewport_output[&root].commands;
    let cancel = eframe::egui::ViewportCommand::CancelClose;
    assert!(commands.contains(&cancel), "{commands:?}");
    release.send(()).unwrap();
    wait_for(&mut window, "Moved from TuiMessenger");
}

#[test]
fn the_move_is_offered_only_with_the_package_and_data_to_move() {
    for (name, installed, data) in [("no-package", false, true), ("no-data", true, false)] {
        let beside = Beside::new(name);
        if !data {
            fs::remove_dir_all(beside.root.join("tuimessenger")).unwrap();
        }
        beside
            .packaged
            .service
            .set(|state| state.installed = installed);
        let tuimessenger = server();
        if !installed {
            let session =
                unichat_matrix::login(&tuimessenger.url, USER_NAME, &Secret::new(PASSWORD));
            let session = session.unwrap().to_secret();
            beside.packaged.sessions.save(&session).unwrap();
        }
        let mut window = beside.open();
        wait_for(&mut window, "María Sample");
        // The card of the profiles is there either way.
        press(&mut window, &["Settings"]);
        wait_for(&mut window, "Import from TuiMessenger");
        assert!(window.query_by_label(MOVE).is_none(), "{name}");
    }
}

#[test]
fn tuimessenger_opened_during_a_failed_move_does_not_keep_the_old_data_away() {
    let beside = Beside::new("intruder");
    let mut window = beside.opened();
    beside.packaged.service.set(|state| {
        state.refuses_passwords = true;
        state.opened_meanwhile = true;
    });
    press(&mut window, &["Settings", MOVE, "Move"]);
    wait_for(&mut window, "Nothing was moved from TuiMessenger");
    assert_eq!(
        beside.read("tuimessenger/store.db"),
        "chats of TuiMessenger"
    );
    let made = beside.folder("tuimessenger.made-during-move-");
    assert_eq!(beside.read(&format!("{made}/store.db")), "new and empty");
    assert_eq!(beside.read("unichat-backend/store.db"), "of its own");
}

#[test]
fn what_uni_chats_backend_had_comes_back_even_when_tuimessengers_data_cannot() {
    let beside = Beside::new("half");
    let mut window = beside.opened();
    beside.old.stuck.store(true, Ordering::Relaxed);
    beside.packaged.service.set(|state| {
        state.refuses_passwords = true;
        state.opened_meanwhile = true;
    });
    press(&mut window, &["Settings", MOVE, "Move"]);
    wait_for(&mut window, "The move from TuiMessenger failed");
    let backup = beside.folder("tuimessenger.before-unichat-");
    window.get_by_label_contains(&backup);
    window.get_by_label_contains(&beside.folder("unichat-backend.failed-"));
    assert_eq!(beside.read("unichat-backend/store.db"), "of its own");
    assert_eq!(
        beside.read(&format!("{backup}/store.db")),
        "chats of TuiMessenger"
    );
    assert!(!beside.packaged.service.calls().contains(&"old restore"));
}

mod connect;
