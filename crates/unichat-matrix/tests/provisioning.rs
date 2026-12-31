//! Network provisioning against a fake homeserver: no real network or account.

use std::{
    sync::{Arc, mpsc},
    thread,
    time::{Duration, Instant},
};

use fake_homeserver::{Homeserver, PASSWORD, TWO_STEP_PASSWORD};
use unichat_core::{
    BackendError, ChatNetwork, DomainEvent, LoginAttempt, LoginDisplay, LoginField, LoginFieldKind,
    LoginFlow, LoginStep, MessagingBackend, NetworkAccount, NetworkSetup, Secret,
};
use unichat_matrix::{MatrixBackend, login};

const PATIENCE: Duration = Duration::from_secs(5);

struct Client {
    backend: MatrixBackend,
    events: mpsc::Receiver<DomainEvent>,
}

impl Client {
    fn start(server: &Homeserver) -> Self {
        let session = login(&server.url, "owner", &Secret::new(PASSWORD)).unwrap();
        let backend = MatrixBackend::new(session);
        let (sender, events) = mpsc::channel();
        backend
            .start(Arc::new(move |event: DomainEvent| {
                let _ = sender.send(event);
            }))
            .unwrap();
        Self { backend, events }
    }

    /// The next event that is not about the connection.
    fn next(&self) -> DomainEvent {
        loop {
            let event = self.events.recv_timeout(PATIENCE).expect("no event came");
            if !matches!(event, DomainEvent::ConnectionChanged(_)) {
                return event;
            }
        }
    }

    fn networks(&self) -> Vec<ChatNetwork> {
        self.backend.load_networks().unwrap();
        match self.next() {
            DomainEvent::NetworksLoaded(networks) => networks,
            other => panic!("expected the networks, got {other:?}"),
        }
    }

    /// The next step of `attempt`.
    fn step(&self, attempt: LoginAttempt) -> LoginStep {
        match self.next() {
            DomainEvent::LoginStepped { attempt: of, step } if of == attempt => step,
            other => panic!("expected a step of {attempt:?}, got {other:?}"),
        }
    }

    /// Connects Telegram and returns once its first QR code is shown.
    fn showing_a_code(&self) -> LoginAttempt {
        let attempt = self.backend.connect("telegram", "qr").unwrap();
        assert_eq!(self.step(attempt), qr(1));
        attempt
    }

    fn answer(&self, attempt: LoginAttempt, password: &str) {
        let values = [("password".to_owned(), Secret::new(password))];
        self.backend.submit_login(attempt, &values).unwrap();
    }

    fn assert_quiet(&self) {
        let deadline = Instant::now() + Duration::from_millis(200);
        while let Ok(event) = self
            .events
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        {
            assert!(
                matches!(event, DomainEvent::ConnectionChanged(_)),
                "{event:?}"
            );
        }
    }
}

fn qr(code: u32) -> LoginStep {
    LoginStep::Show {
        instructions: "Scan the code".into(),
        display: LoginDisplay::Qr(Secret::new(format!("synthetic-qr-{code}"))),
    }
}

fn asks_password(instructions: &str) -> LoginStep {
    LoginStep::Ask {
        instructions: instructions.into(),
        fields: vec![LoginField {
            id: "password".into(),
            kind: LoginFieldKind::Password,
            name: "Password".into(),
            description: String::new(),
        }],
    }
}

fn wait_until(mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + PATIENCE;
    while !done() {
        assert!(Instant::now() < deadline, "it never happened");
        thread::sleep(Duration::from_millis(5));
    }
}

fn account(id: &str, name: &str) -> NetworkAccount {
    NetworkAccount {
        id: id.into(),
        name: name.into(),
        state: "CONNECTED".into(),
        message: String::new(),
    }
}

fn flows() -> Vec<LoginFlow> {
    let flow = |id: &str, name: &str, description: &str| LoginFlow {
        id: id.into(),
        name: name.into(),
        description: description.into(),
    };
    vec![
        flow("qr", "QR code", "Scan a QR code"),
        flow("phone", "Phone number", "Log in with your phone number"),
    ]
}

#[test]
fn the_networks_come_with_their_accounts_and_ways_to_connect() {
    let server = Homeserver::start();
    server.add_account("telegram", "1000", "+1 555 0100");
    let client = Client::start(&server);
    assert_eq!(
        client.networks(),
        [
            ChatNetwork {
                id: "telegram".into(),
                setup: NetworkSetup::Running,
                accounts: vec![account("1000", "+1 555 0100")],
                flows: flows(),
            },
            ChatNetwork {
                id: "whatsapp".into(),
                setup: NetworkSetup::Off,
                accounts: Vec::new(),
                flows: Vec::new(),
            },
        ]
    );
}

#[test]
fn a_network_says_why_it_does_not_run() {
    let server = Homeserver::start();
    server.set_network_setup("telegram", "telegram_api_keys");
    server.set_network_setup("whatsapp", "something_newer");
    let client = Client::start(&server);
    let setups: Vec<_> = client.networks().iter().map(|it| it.setup).collect();
    assert_eq!(
        setups,
        [NetworkSetup::NeedsTelegramKeys, NetworkSetup::Unavailable]
    );
}

#[test]
fn a_backend_that_does_not_answer_fails_the_list() {
    let server = Homeserver::start();
    let client = Client::start(&server);
    server.set_versions(None);
    client.backend.load_networks().unwrap();
    let event = client.next();
    assert!(
        matches!(
            event,
            DomainEvent::NetworksFailed(BackendError::Rejected(_))
        ),
        "{event:?}"
    );
}

#[test]
fn a_network_is_turned_on() {
    let server = Homeserver::start();
    let client = Client::start(&server);
    client.backend.enable_network("whatsapp").unwrap();
    assert_eq!(
        client.next(),
        DomainEvent::NetworkEnabled("whatsapp".into())
    );
    assert_eq!(client.networks()[1].setup, NetworkSetup::Running);
}

#[test]
fn an_unknown_network_is_not_turned_on() {
    let server = Homeserver::start();
    let client = Client::start(&server);
    client.backend.enable_network("nope").unwrap();
    assert_eq!(
        client.next(),
        DomainEvent::NetworkFailed {
            network: "nope".into(),
            error: BackendError::Rejected("unknown network: nope".into()),
        }
    );
}

#[test]
fn telegram_is_not_turned_on_without_its_keys() {
    let server = Homeserver::start();
    server.set_network_setup("telegram", "telegram_api_keys");
    let client = Client::start(&server);
    client.backend.enable_network("telegram").unwrap();
    assert_eq!(
        client.next(),
        DomainEvent::NetworkFailed {
            network: "telegram".into(),
            error: BackendError::Rejected("Internal error".into()),
        }
    );
}

#[test]
fn an_account_is_disconnected() {
    let server = Homeserver::start();
    server.add_account("telegram", "1000", "+1 555 0100");
    let client = Client::start(&server);
    client
        .backend
        .disconnect_account("telegram", "1000")
        .unwrap();
    assert_eq!(
        client.next(),
        DomainEvent::AccountDisconnected {
            network: "telegram".into(),
            account: "1000".into(),
        }
    );
    assert_eq!(client.networks()[0].accounts, []);

    client
        .backend
        .disconnect_account("telegram", "1000")
        .unwrap();
    assert_eq!(
        client.next(),
        DomainEvent::NetworkFailed {
            network: "telegram".into(),
            error: BackendError::Rejected("Not logged in with that account".into()),
        }
    );
}

#[test]
fn the_owners_telegram_keys_are_saved() {
    let server = Homeserver::start();
    let client = Client::start(&server);
    let hash = "0123456789abcdef0123456789abcdef";
    client
        .backend
        .set_telegram_keys(12345, &Secret::new(hash))
        .unwrap();
    assert_eq!(client.next(), DomainEvent::TelegramKeysSaved);
    assert_eq!(server.telegram_keys(), Some((12345, hash.into())));

    client
        .backend
        .set_telegram_keys(1, &Secret::new("short"))
        .unwrap();
    assert_eq!(
        client.next(),
        DomainEvent::TelegramKeysFailed(BackendError::Rejected(
            "api_id is a number and api_hash is 32 characters, both from my.telegram.org".into()
        ))
    );
    assert_eq!(server.telegram_keys(), Some((12345, hash.into())));
}

#[test]
fn nothing_is_asked_of_a_backend_that_is_not_started() {
    let server = Homeserver::start();
    let session = login(&server.url, "owner", &Secret::new(PASSWORD)).unwrap();
    let backend = MatrixBackend::new(session);
    let refused = [
        backend.load_networks(),
        backend.enable_network("whatsapp"),
        backend.disconnect_account("telegram", "1000"),
        backend.set_telegram_keys(1, &Secret::new("0123456789abcdef0123456789abcdef")),
        backend.connect("telegram", "qr").map(drop),
        backend.submit_login(LoginAttempt(0), &[]),
        backend.cancel_login(LoginAttempt(0)),
    ];
    for result in refused {
        assert_eq!(result, Err(BackendError::Unavailable("not started".into())));
    }
}

#[test]
fn a_qr_code_is_refreshed_until_it_is_scanned() {
    let server = Homeserver::start();
    let client = Client::start(&server);
    let attempt = client.showing_a_code();
    server.refresh_qr();
    assert_eq!(client.step(attempt), qr(2));
    server.refresh_qr();
    assert_eq!(client.step(attempt), qr(3));
    server.scan_qr();
    assert_eq!(client.step(attempt), LoginStep::Connected);
    let late = client.backend.submit_login(attempt, &[]);
    assert!(matches!(late, Err(BackendError::Rejected(_))), "{late:?}");
    assert_eq!(
        client.networks()[0].accounts,
        [account("2000", "+1 555 0200")]
    );
    assert_eq!(server.cancelled_logins(), Vec::<String>::new());
}

#[test]
fn an_expired_qr_code_ends_the_login() {
    let server = Homeserver::start();
    let client = Client::start(&server);
    let attempt = client.showing_a_code();
    server.expire_qr();
    assert_eq!(client.next(), DomainEvent::LoginExpired { attempt });
    let late = client.backend.submit_login(attempt, &[]);
    assert!(matches!(late, Err(BackendError::Rejected(_))), "{late:?}");
    assert_eq!(client.backend.cancel_login(attempt), Ok(()));
    // Another try has an id of its own.
    assert_ne!(client.showing_a_code(), attempt);
}

#[test]
fn two_step_verification_asks_for_the_password() {
    let server = Homeserver::start();
    let client = Client::start(&server);
    let attempt = client.showing_a_code();
    server.scan_qr_with_two_step();
    assert_eq!(
        client.step(attempt),
        asks_password("Enter your two-step password")
    );
    client.answer(attempt, "");
    assert_eq!(
        client.next(),
        DomainEvent::LoginInputRefused {
            attempt,
            reason: "Password is required".into(),
        }
    );
    client.answer(attempt, "not it");
    assert_eq!(
        client.step(attempt),
        asks_password("Wrong password, try again")
    );
    client.answer(attempt, TWO_STEP_PASSWORD);
    assert_eq!(client.step(attempt), LoginStep::Connected);
}

#[test]
fn a_login_is_cancelled_while_its_code_is_shown() {
    let server = Homeserver::start();
    let client = Client::start(&server);
    let attempt = client.showing_a_code();
    client.backend.cancel_login(attempt).unwrap();
    wait_until(|| server.cancelled_logins() == ["login-1"]);
    server.scan_qr();
    client.assert_quiet();
    let late = client.backend.submit_login(attempt, &[]);
    assert!(matches!(late, Err(BackendError::Rejected(_))), "{late:?}");
    assert_eq!(client.backend.cancel_login(attempt), Ok(()));
}

#[test]
fn a_login_is_cancelled_while_it_asks() {
    let server = Homeserver::start();
    let client = Client::start(&server);
    let attempt = client.showing_a_code();
    server.scan_qr_with_two_step();
    client.step(attempt);
    client.backend.cancel_login(attempt).unwrap();
    wait_until(|| server.cancelled_logins() == ["login-1"]);
    client.assert_quiet();
}

#[test]
fn a_login_cancelled_before_it_starts_is_cancelled_on_the_server_too() {
    let server = Homeserver::start();
    server.hold_login_starts();
    let client = Client::start(&server);
    let attempt = client.backend.connect("telegram", "qr").unwrap();
    client.backend.cancel_login(attempt).unwrap();
    client.assert_quiet();
    server.release_login_starts();
    wait_until(|| server.cancelled_logins() == ["login-1"]);
    client.assert_quiet();
}

#[test]
fn a_login_that_needs_a_browser_fails_and_is_cancelled() {
    let server = Homeserver::start();
    let client = Client::start(&server);
    let attempt = client.backend.connect("telegram", "browser").unwrap();
    assert_eq!(
        client.next(),
        DomainEvent::LoginFailed {
            attempt,
            error: BackendError::Rejected("this way of connecting is not supported".into()),
        }
    );
    wait_until(|| server.cancelled_logins() == ["login-1"]);
}

#[test]
fn a_network_that_is_off_cannot_be_connected() {
    let server = Homeserver::start();
    let client = Client::start(&server);
    let attempt = client.backend.connect("whatsapp", "qr").unwrap();
    assert_eq!(
        client.next(),
        DomainEvent::LoginFailed {
            attempt,
            error: BackendError::Rejected("No such network is running".into()),
        }
    );
}

#[test]
fn stopping_gives_up_a_login_without_waiting_for_it() {
    let server = Homeserver::start();
    let client = Client::start(&server);
    client.showing_a_code();
    let started = Instant::now();
    client.backend.stop();
    assert!(started.elapsed() < PATIENCE);
}

/// Takes half a minute: the general limit of a request must not apply.
#[test]
fn a_step_answered_after_the_usual_limit_is_not_cut_off() {
    let server = Homeserver::start();
    let client = Client::start(&server);
    let attempt = client.showing_a_code();
    thread::sleep(Duration::from_secs(31));
    client.assert_quiet();
    server.scan_qr();
    assert_eq!(client.step(attempt), LoginStep::Connected);
}
