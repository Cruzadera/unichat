//! The welcome screen and connecting a network, over the Matrix adapter.

use fake_homeserver::{PAIRING_CODE, PHONE_CODE, TWO_STEP_PASSWORD};

use super::*;

const TELEGRAM_QR: &str = "QR code to connect Telegram";
const WHATSAPP_QR: &str = "QR code to connect WhatsApp";

/// A backend with no conversations.
fn empty_server() -> Homeserver {
    let server = Homeserver::start();
    server.set_first_sync(json!({"next_batch": "empty"}));
    server
}

/// A window logged in to a backend with no conversations and no account,
/// showing the welcome screen.
fn welcomed() -> (Homeserver, Window) {
    let server = empty_server();
    let mut window = window(&MemoryStore::default());
    log_in(&mut window, &server, PASSWORD);
    wait_for(&mut window, "Welcome to UniChat");
    (server, window)
}

fn click(window: &mut Window, label: &str) {
    wait_for(window, label);
    // The card takes a frame to learn its height and be centred.
    window.step();
    window.step();
    window.get_by_role_and_label(Role::Button, label).click();
    window.step();
}

/// Runs frames until `done`.
fn wait_until(window: &mut Window, what: &str, done: impl Fn(&mut Window) -> bool) {
    let started = Instant::now();
    while !done(window) {
        assert!(started.elapsed() < Duration::from_secs(5), "never {what}");
        std::thread::sleep(Duration::from_millis(5));
        window.step();
    }
}

/// What a phone would read from the QR code on screen.
fn scanned(window: &Window) -> Option<String> {
    let Screen::Conversations(app) = &window.state().as_ref()?.screen else {
        return None;
    };
    let image = app.connect.qr()?;
    // Four bytes a pixel, the red one first.
    let (width, height, pixels) = (image.width(), image.height(), image.as_raw());
    // A camera sees each module as more than one pixel.
    const SCALE: usize = 4;
    let mut picture =
        rqrr::PreparedImage::prepare_from_greyscale(width * SCALE, height * SCALE, |x, y| {
            pixels[4 * ((y / SCALE) * width + x / SCALE)]
        });
    let grids = picture.detect_grids();
    let (_, content) = grids.first()?.decode().ok()?;
    Some(content)
}

fn wait_for_code(window: &mut Window, data: &str) {
    wait_until(window, &format!("showed {data}"), |window| {
        scanned(window).as_deref() == Some(data)
    });
}

/// Types into the field `name` and moves on.
fn fill(window: &mut Window, name: &str, text: &str) {
    wait_for(window, name);
    type_into(window, name, text);
    click(window, "Continue");
}

fn type_two_step(window: &mut Window, password: &str) {
    wait_for(window, "Password");
    type_password(window, password);
    click(window, "Continue");
}

#[test]
fn a_new_backend_welcomes_and_telegram_connects_by_a_qr_that_renews() {
    let (server, mut window) = welcomed();
    window.get_by_label_contains("unofficial");
    assert!(window.query_by_label_contains("TuiMessenger").is_none());
    click(&mut window, "Connect Telegram");
    wait_for(&mut window, TELEGRAM_QR);
    window.get_by_label_contains("Settings → Devices");
    window.get_by_label("Waiting for you to scan the code…");
    wait_for_code(&mut window, "synthetic-qr-1");
    server.refresh_qr();
    wait_for_code(&mut window, "synthetic-qr-2");
    server.scan_qr();
    wait_for(&mut window, "Telegram is connected");
    assert!(window.query_by_label(TELEGRAM_QR).is_none());
    click(&mut window, "Open conversations");
    wait_for(&mut window, "No conversations yet");
    assert_eq!(server.cancelled_logins(), Vec::<String>::new());
}

#[test]
fn whatsapp_is_turned_on_and_connects_on_the_same_screen() {
    let (server, mut window) = welcomed();
    click(&mut window, "Connect WhatsApp");
    wait_for(&mut window, WHATSAPP_QR);
    window.get_by_label_contains("Linked devices");
    wait_for_code(&mut window, "synthetic-qr-1");
    server.scan_qr();
    wait_for(&mut window, "WhatsApp is connected");
    click(&mut window, "Connect another network");
    wait_for(&mut window, "WhatsApp: connected as +1 555 0200");
    window.get_by_role_and_label(Role::Button, "Connect Telegram");
}

#[test]
fn the_two_step_password_is_asked_and_a_wrong_one_explained() {
    let (server, mut window) = welcomed();
    click(&mut window, "Connect Telegram");
    wait_for(&mut window, TELEGRAM_QR);
    server.scan_qr_with_two_step();
    wait_for(&mut window, "Enter your two-step password");
    type_two_step(&mut window, "synthetic-wrong");
    wait_for(&mut window, "Wrong password, try again");
    let button = window.get_by_role_and_label(Role::Button, "Continue");
    assert!(button.accesskit_node().is_disabled());
    type_two_step(&mut window, TWO_STEP_PASSWORD);
    wait_for(&mut window, "Telegram is connected");
}

#[test]
fn an_expired_code_offers_a_new_one() {
    let (server, mut window) = welcomed();
    click(&mut window, "Connect Telegram");
    wait_for(&mut window, TELEGRAM_QR);
    server.expire_qr();
    wait_for(&mut window, "The code expired");
    assert!(window.query_by_label(TELEGRAM_QR).is_none());
    click(&mut window, "Show a new code");
    wait_for(&mut window, TELEGRAM_QR);
    server.scan_qr();
    wait_for(&mut window, "Telegram is connected");
}

#[test]
fn a_failed_login_says_why_and_can_be_tried_again() {
    let (server, mut window) = welcomed();
    wait_for(&mut window, "Connect Telegram");
    // It stops between the list and the login.
    server.set_network_setup("telegram", "something_newer");
    click(&mut window, "Connect Telegram");
    wait_for(&mut window, "Telegram cannot run on this backend");
    server.set_network_setup("telegram", "turn_on");
    click(&mut window, "Try again");
    wait_for(&mut window, TELEGRAM_QR);
}

#[test]
fn telegram_without_keys_says_so() {
    let (server, mut window) = welcomed();
    server.set_network_setup("telegram", "telegram_api_keys");
    click(&mut window, "Connect Telegram");
    wait_for(&mut window, "has no Telegram keys");
    wait_for(&mut window, "Advanced options");
    click(&mut window, "Back");
    wait_for(&mut window, "Connect WhatsApp");
}

#[test]
fn going_back_from_a_code_cancels_its_login() {
    let (server, mut window) = welcomed();
    click(&mut window, "Connect Telegram");
    wait_for(&mut window, TELEGRAM_QR);
    click(&mut window, "Back");
    wait_for(&mut window, "Connect WhatsApp");
    wait_until(&mut window, "cancelled the login", |_| {
        server.cancelled_logins() == ["login-1"]
    });
}

#[test]
fn telegram_connects_by_phone_number_and_code_instead() {
    let (server, mut window) = welcomed();
    click(&mut window, "Connect Telegram");
    wait_for(&mut window, TELEGRAM_QR);
    click(&mut window, "Use a phone number instead");
    fill(&mut window, "Phone number", "555 0200");
    wait_for(&mut window, "Phone number must be in international format");
    window
        .get_by_role_and_label(Role::TextInput, "Phone number")
        .focus();
    window.key_press_modifiers(Modifiers::COMMAND, Key::A);
    window.step();
    fill(&mut window, "Phone number", "+1 555 0200");
    wait_for(&mut window, "Enter the code sent to your phone");
    fill(&mut window, "Code", "00000");
    wait_for(&mut window, "Wrong code, try again");
    fill(&mut window, "Code", PHONE_CODE);
    wait_for(&mut window, "Telegram is connected");
    // Only the login by QR that was left.
    assert_eq!(server.cancelled_logins(), ["login-1"]);
}

#[test]
fn whatsapp_by_phone_number_shows_the_code_to_type() {
    let (server, mut window) = welcomed();
    click(&mut window, "Connect WhatsApp");
    wait_for(&mut window, WHATSAPP_QR);
    click(&mut window, "Use a phone number instead");
    fill(&mut window, "Phone number", "+1 555 0200");
    wait_for(&mut window, PAIRING_CODE);
    window.get_by_label("Waiting for your phone…");
    click(&mut window, "Use a QR code instead");
    wait_for(&mut window, WHATSAPP_QR);
    click(&mut window, "Use a phone number instead");
    fill(&mut window, "Phone number", "+1 555 0200");
    wait_for(&mut window, PAIRING_CODE);
    server.scan_qr();
    wait_for(&mut window, "WhatsApp is connected");
}

#[test]
fn the_welcome_screen_can_be_left_and_settings_opens_it_again() {
    let (_server, mut window) = welcomed();
    click(&mut window, "Not now");
    wait_for(&mut window, "No conversations yet");
    for _ in 0..5 {
        window.step();
    }
    assert!(window.query_by_label("Welcome to UniChat").is_none());
    click(&mut window, "Settings");
    click(&mut window, "Connect…");
    wait_for(&mut window, "Connect Telegram");
}

#[test]
fn a_connected_account_shows_no_welcome() {
    let server = empty_server();
    server.add_account("telegram", "1000", "+1 555 0100");
    let mut window = window(&MemoryStore::default());
    log_in(&mut window, &server, PASSWORD);
    wait_for(&mut window, "No conversations yet");
    click(&mut window, "Settings");
    click(&mut window, "Connect…");
    wait_for(&mut window, "Telegram: connected as +1 555 0100");
    window.get_by_label("Connect your chats");
    assert!(window.query_by_label("Connect Telegram").is_none());
    window.get_by_role_and_label(Role::Button, "Connect WhatsApp");
}

#[test]
fn a_tuimessenger_owner_is_pointed_to_the_move_instead() {
    let beside = Beside::new("welcomed");
    let empty = json!({"next_batch": "empty"});
    beside.packaged.server.set_first_sync(empty);
    let mut window = beside.open();
    wait_for(&mut window, "Welcome to UniChat");
    wait_for(&mut window, "Settings → TuiMessenger");
}

fn settle(window: &mut Window) {
    for _ in 0..40 {
        window.step();
    }
}

/// Undoes three times, looking after each: a password brought back by the
/// first undo is gone again after the next.
fn assert_undo_never_shows_a_password(window: &mut Window) {
    let field = |window: &Window| {
        window
            .get_by_role_and_label(Role::PasswordInput, "Password")
            .accesskit_node()
            .value()
    };
    window
        .get_by_role_and_label(Role::PasswordInput, "Password")
        .focus();
    settle(window);
    for _ in 0..3 {
        window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        window.step();
        window.step();
        assert_eq!(field(window).unwrap_or_default(), "");
    }
}

#[test]
fn undo_brings_back_neither_a_sent_password_nor_a_left_one() {
    let (server, mut window) = welcomed();
    click(&mut window, "Connect Telegram");
    wait_for(&mut window, TELEGRAM_QR);
    server.scan_qr_with_two_step();
    wait_for(&mut window, "Enter your two-step password");
    settle(&mut window);
    type_password(&mut window, "synthetic-wrong");
    settle(&mut window);
    click(&mut window, "Continue");
    wait_for(&mut window, "Wrong password, try again");
    assert_undo_never_shows_a_password(&mut window);
    type_password(&mut window, "synthetic-left");
    settle(&mut window);
    click(&mut window, "Back");
    wait_for(&mut window, "Connect WhatsApp");
    click(&mut window, "Connect Telegram");
    wait_for(&mut window, TELEGRAM_QR);
    server.scan_qr_with_two_step();
    wait_for(&mut window, "Enter your two-step password");
    assert_undo_never_shows_a_password(&mut window);
}

#[test]
fn a_login_left_before_it_starts_is_still_cancelled() {
    let (server, mut window) = welcomed();
    server.hold_login_starts();
    click(&mut window, "Connect Telegram");
    wait_for(&mut window, "Preparing…");
    settle(&mut window);
    click(&mut window, "Back");
    wait_for(&mut window, "Connect WhatsApp");
    server.release_login_starts();
    wait_until(&mut window, "cancelled the login", |_| {
        server.cancelled_logins() == ["login-1"]
    });
    assert!(window.query_by_label(TELEGRAM_QR).is_none());
}

#[test]
fn settings_asks_again_for_networks_that_could_not_be_loaded() {
    let server = server();
    server.fail_networks(true);
    let mut window = window(&MemoryStore::default());
    log_in(&mut window, &server, PASSWORD);
    wait_for(&mut window, "María Sample, WhatsApp");
    click(&mut window, "Settings");
    settle(&mut window);
    assert!(window.query_by_label("Connect…").is_none());
    server.fail_networks(false);
    click(&mut window, "Close settings");
    click(&mut window, "Settings");
    click(&mut window, "Connect…");
    wait_for(&mut window, "Connect Telegram");
}

/// A window showing Settings, on a backend with a Telegram account.
fn settings_with_telegram() -> (Homeserver, Window) {
    let server = empty_server();
    server.add_account("telegram", "1000", "+1 555 0100");
    let mut window = window(&MemoryStore::default());
    log_in(&mut window, &server, PASSWORD);
    wait_for(&mut window, "No conversations yet");
    click(&mut window, "Settings");
    wait_for(&mut window, "Connected accounts");
    (server, window)
}

fn reopen_settings(window: &mut Window) {
    click(window, "Close settings");
    click(window, "Settings");
}

/// Runs frames until `count` networks read "Not connected".
fn wait_for_unconnected(window: &mut Window, count: usize) {
    wait_until(window, &format!("showed {count} unconnected"), |window| {
        window.query_all_by_label("Not connected").count() == count
    });
}

#[test]
fn settings_shows_the_status_of_each_network() {
    let (server, mut window) = settings_with_telegram();
    wait_for(&mut window, "Connected as +1 555 0100");
    wait_for_unconnected(&mut window, 1);
    window.get_by_role_and_label(Role::Button, "Disconnect Telegram");
    assert!(window.query_by_label("Disconnect WhatsApp").is_none());

    server.set_account_state("telegram", "TRANSIENT_DISCONNECT", "");
    reopen_settings(&mut window);
    wait_for(&mut window, "Reconnecting…");

    server.set_account_state("telegram", "BAD_CREDENTIALS", "Log in again.");
    reopen_settings(&mut window);
    wait_for(&mut window, "Session ended: Log in again.");
    window.get_by_role_and_label(Role::Button, "Disconnect Telegram");

    server.set_account_state("telegram", "CONNECTING", "");
    reopen_settings(&mut window);
    wait_for(&mut window, "Connecting…");
}

#[test]
fn an_account_is_disconnected_from_settings_only_once_confirmed() {
    let (_server, mut window) = settings_with_telegram();
    press_button(&mut window, "Disconnect Telegram");
    wait_for(&mut window, "Disconnect Telegram?");
    click(&mut window, "Cancel");
    settle(&mut window);
    assert!(window.query_by_label("Disconnect Telegram?").is_none());
    window.get_by_label("Connected as +1 555 0100");

    press_button(&mut window, "Disconnect Telegram");
    click(&mut window, "Disconnect");
    wait_for_unconnected(&mut window, 2);
    assert!(window.query_by_label("Disconnect Telegram").is_none());
}

#[test]
fn a_refused_disconnection_says_why() {
    let (server, mut window) = settings_with_telegram();
    wait_for(&mut window, "Connected as +1 555 0100");
    // Another account took its place meanwhile.
    server.add_account("telegram", "2000", "+1 555 0200");
    press_button(&mut window, "Disconnect Telegram");
    click(&mut window, "Disconnect");
    wait_for(&mut window, "Not logged in with that account");
    wait_for(&mut window, "Connected as +1 555 0200");
}

#[test]
fn leaving_settings_drops_the_question_about_disconnecting() {
    let (_server, mut window) = settings_with_telegram();
    press_button(&mut window, "Disconnect Telegram");
    wait_for(&mut window, "Disconnect Telegram?");
    window.key_press(Key::Escape);
    settle(&mut window);
    assert!(window.query_by_label("Disconnect Telegram?").is_none());
    window.get_by_label("Connected accounts");
}

const API_HASH: &str = "0123456789abcdef0123456789abcdef";
const SAVE_KEYS: &str = "Save keys";

fn hash_field(window: &Window) -> egui_kittest::Node<'_> {
    window.get_by_role_and_label(Role::PasswordInput, "API hash")
}

fn open_advanced(window: &mut Window) {
    press_button(window, "Show advanced options");
    wait_for(window, "API hash");
    settle(window);
}

fn type_keys(window: &mut Window, id: &str, hash: &str) {
    type_into(window, "API ID", id);
    hash_field(window).focus();
    window.step();
    hash_field(window).type_text(hash);
    // egui records an undo point once the text has been still for a while.
    settle(window);
}

fn cannot_save(window: &Window) -> bool {
    let button = window.get_by_role_and_label(Role::Button, SAVE_KEYS);
    button.accesskit_node().is_disabled()
}

/// A window on the packaged backend, without Telegram keys, showing the
/// advanced options of Settings.
fn advanced_on_own_backend() -> (Packaged, Window) {
    let packaged = Packaged::new();
    packaged
        .server
        .set_network_setup("telegram", "telegram_api_keys");
    let mut window = packaged.open();
    wait_for(&mut window, "María Sample, WhatsApp");
    packaged.service.calls();
    click(&mut window, "Settings");
    wait_for(&mut window, "It needs your Telegram keys");
    open_advanced(&mut window);
    (packaged, window)
}

#[test]
fn own_telegram_keys_are_saved_and_the_own_backend_restarted() {
    let (packaged, mut window) = advanced_on_own_backend();
    type_keys(&mut window, " 12345 ", API_HASH);
    press_button(&mut window, SAVE_KEYS);
    wait_for(&mut window, "Your keys are saved and in use.");
    wait_for_unconnected(&mut window, 2);
    assert_eq!(packaged.service.calls(), ["stop", "start"]);
    assert_eq!(
        packaged.server.telegram_keys(),
        Some((12345, API_HASH.into()))
    );
    // The hash does not stay on the screen, nor comes back.
    hash_field(&window).focus();
    settle(&mut window);
    for _ in 0..3 {
        window.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        window.step();
        window.step();
        assert_eq!(
            hash_field(&window)
                .accesskit_node()
                .value()
                .unwrap_or_default(),
            ""
        );
    }
}

#[test]
fn another_backend_is_left_for_its_owner_to_restart() {
    // With conversations, so that no welcome is in the way.
    let server = server();
    server.set_network_setup("telegram", "telegram_api_keys");
    let mut window = window(&MemoryStore::default());
    log_in(&mut window, &server, PASSWORD);
    wait_for(&mut window, "María Sample, WhatsApp");
    click(&mut window, "Settings");
    wait_for(&mut window, "Connected accounts");
    open_advanced(&mut window);
    type_keys(&mut window, "12345", API_HASH);
    press_button(&mut window, SAVE_KEYS);
    wait_for(&mut window, "Restart your backend to use them.");
    assert_eq!(server.telegram_keys(), Some((12345, API_HASH.into())));
}

#[test]
fn keys_that_cannot_be_telegrams_are_not_sent() {
    let (packaged, mut window) = advanced_on_own_backend();
    assert!(cannot_save(&window));
    type_keys(&mut window, "12a", API_HASH);
    assert!(cannot_save(&window));
    type_into_again(&mut window, "API ID", "12345");
    assert!(!cannot_save(&window));
    hash_field(&window).focus();
    window.key_press_modifiers(Modifiers::COMMAND, Key::A);
    window.step();
    hash_field(&window).type_text("short");
    window.step();
    assert!(cannot_save(&window));
    assert_eq!(packaged.server.telegram_keys(), None);
}

/// Replaces what the field `name` holds.
fn type_into_again(window: &mut Window, name: &str, text: &str) {
    window.get_by_role_and_label(Role::TextInput, name).focus();
    window.step();
    window.key_press_modifiers(Modifiers::COMMAND, Key::A);
    window.step();
    window
        .get_by_role_and_label(Role::TextInput, name)
        .type_text(text);
    window.step();
}

#[test]
fn keys_that_are_not_saved_say_why_and_restart_nothing() {
    let (packaged, mut window) = advanced_on_own_backend();
    packaged.server.fail_networks(true);
    type_keys(&mut window, "12345", API_HASH);
    press_button(&mut window, SAVE_KEYS);
    wait_for(&mut window, "Could not save your keys: Internal error");
    assert_eq!(packaged.service.calls(), Vec::<&str>::new());
}

#[test]
fn a_backend_that_does_not_come_back_is_told() {
    let (packaged, mut window) = advanced_on_own_backend();
    packaged.service.set(|state| state.broken = true);
    type_keys(&mut window, "12345", API_HASH);
    press_button(&mut window, SAVE_KEYS);
    wait_for(&mut window, "Your keys are saved, but");
    wait_for(&mut window, "Open UniChat again to retry.");
}

#[test]
fn a_typed_hash_is_dropped_when_settings_is_left() {
    let (_packaged, mut window) = advanced_on_own_backend();
    type_keys(&mut window, "12345", API_HASH);
    reopen_settings(&mut window);
    wait_for(&mut window, "Connected accounts");
    settle(&mut window);
    assert!(window.query_by_label("API hash").is_none());
    open_advanced(&mut window);
    assert_eq!(
        hash_field(&window)
            .accesskit_node()
            .value()
            .unwrap_or_default(),
        ""
    );
}

#[test]
fn a_refusal_does_not_outlive_leaving_settings() {
    let (server, mut window) = settings_with_telegram();
    wait_for(&mut window, "Connected as +1 555 0100");
    server.add_account("telegram", "2000", "+1 555 0200");
    press_button(&mut window, "Disconnect Telegram");
    click(&mut window, "Disconnect");
    wait_for(&mut window, "Could not disconnect Telegram");
    reopen_settings(&mut window);
    wait_for(&mut window, "Connected as +1 555 0200");
    settle(&mut window);
    assert!(
        window
            .query_by_label_contains("Could not disconnect")
            .is_none()
    );
}

#[test]
fn a_restart_that_fails_out_of_sight_is_told_on_return() {
    let (packaged, mut window) = advanced_on_own_backend();
    packaged.service.set(|state| state.broken = true);
    type_keys(&mut window, "12345", API_HASH);
    press_button(&mut window, SAVE_KEYS);
    click(&mut window, "Close settings");
    // Longer than the backend is waited for.
    let left = Instant::now();
    wait_until(&mut window, "waited", |_| {
        left.elapsed() > Duration::from_secs(1)
    });
    click(&mut window, "Settings");
    wait_for(&mut window, "Your keys are saved, but");
}
