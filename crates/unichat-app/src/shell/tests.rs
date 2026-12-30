//! The whole window over the Matrix adapter, against the fake homeserver.

use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use eframe::egui::{Key, Modifiers, accesskit::Role};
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
                let shell =
                    shell.get_or_insert_with(|| Shell::new(ui.ctx(), accounts.clone(), None));
                shell.receive();
                shell.show(ui);
            },
            None,
        )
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
        window.get_by_role_and_label(Role::Button, label).click();
        window.step();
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
