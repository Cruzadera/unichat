//! The chat networks of the backend, apart from syncing and sending.

use std::sync::Arc;

use tokio::{sync::mpsc, task::JoinSet};
use unichat_core::{
    BackendError, ChatNetwork, DomainEvent, LoginFlow, NetworkAccount, NetworkSetup,
};

use crate::{
    api::{ApiError, Client, WireNetwork},
    backend::Events,
};

#[derive(Debug)]
pub(crate) enum Request {
    Load,
    Enable(String),
    Disconnect { network: String, account: String },
}

/// Serves every request at once: some take minutes, and none may delay
/// another. The calls in flight are cancelled when this is dropped.
pub(crate) async fn run(
    client: Arc<Client>,
    events: Events,
    mut requests: mpsc::UnboundedReceiver<Request>,
) {
    let mut running = JoinSet::new();
    loop {
        tokio::select! {
            request = requests.recv() => {
                let Some(request) = request else { return };
                let client = client.clone();
                let events = events.clone();
                running.spawn(async move { events.emit(serve(&client, request).await) });
            }
            Some(_) = running.join_next() => {}
        }
    }
}

async fn serve(client: &Client, request: Request) -> DomainEvent {
    match request {
        Request::Load => match client.networks().await {
            Ok(networks) => {
                DomainEvent::NetworksLoaded(networks.into_iter().map(network).collect())
            }
            Err(error) => DomainEvent::NetworksFailed(failure(error)),
        },
        Request::Enable(network) => match client.enable_network(&network).await {
            Ok(()) => DomainEvent::NetworkEnabled(network),
            Err(error) => DomainEvent::NetworkFailed {
                network,
                error: failure(error),
            },
        },
        Request::Disconnect { network, account } => {
            match client.logout_network(&network, &account).await {
                Ok(()) => DomainEvent::AccountDisconnected { network, account },
                Err(error) => DomainEvent::NetworkFailed {
                    network,
                    error: failure(error),
                },
            }
        }
    }
}

/// What the backend or its network refused is told in its own words.
fn failure(error: ApiError) -> BackendError {
    match error {
        ApiError::Refused { message, .. } => BackendError::Rejected(message),
        other => other.into(),
    }
}

fn network(wire: WireNetwork) -> ChatNetwork {
    let setup = match (wire.running, wire.setup.as_str()) {
        (true, _) => NetworkSetup::Running,
        (false, "turn_on") => NetworkSetup::Off,
        (false, "telegram_api_keys") => NetworkSetup::NeedsTelegramKeys,
        (false, _) => NetworkSetup::Unavailable,
    };
    ChatNetwork {
        id: wire.name,
        setup,
        accounts: wire
            .logins
            .into_iter()
            .map(|login| NetworkAccount {
                id: login.id,
                name: login.name,
                state: login.state,
                message: login.message,
            })
            .collect(),
        flows: wire
            .flows
            .into_iter()
            .map(|flow| LoginFlow {
                id: flow.id,
                name: flow.name,
                description: flow.description,
            })
            .collect(),
    }
}
