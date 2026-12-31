//! Network provisioning against a fake homeserver: no real network or account.

use std::{
    sync::{Arc, mpsc},
    time::Duration,
};

use fake_homeserver::{Homeserver, PASSWORD};
use unichat_core::{
    BackendError, ChatNetwork, DomainEvent, LoginFlow, MessagingBackend, NetworkAccount,
    NetworkSetup, Secret,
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
}

fn account(id: &str, name: &str) -> NetworkAccount {
    NetworkAccount {
        id: id.into(),
        name: name.into(),
        state: "CONNECTED".into(),
        message: String::new(),
    }
}

fn qr_flow() -> LoginFlow {
    LoginFlow {
        id: "qr".into(),
        name: "QR code".into(),
        description: "Scan a QR code".into(),
    }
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
                flows: vec![qr_flow()],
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
            error: BackendError::Rejected("unknown network".into()),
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
fn nothing_is_asked_of_a_backend_that_is_not_started() {
    let server = Homeserver::start();
    let session = login(&server.url, "owner", &Secret::new(PASSWORD)).unwrap();
    let backend = MatrixBackend::new(session);
    let refused = [
        backend.load_networks(),
        backend.enable_network("whatsapp"),
        backend.disconnect_account("telegram", "1000"),
    ];
    for result in refused {
        assert_eq!(result, Err(BackendError::Unavailable("not started".into())));
    }
}
