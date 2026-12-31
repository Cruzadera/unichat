//! The chat networks of the backend and the logins to them, apart from
//! syncing and sending.

use std::sync::Arc;

use tokio::{sync::mpsc, task::JoinSet};
use unichat_core::{
    BackendError, ChatNetwork, DomainEvent, LoginAttempt, LoginDisplay, LoginField, LoginFieldKind,
    LoginFlow, LoginStep, NetworkAccount, NetworkSetup, Secret,
};

use crate::{
    api::{ApiError, Client, WireField, WireNetwork, WireStep},
    backend::Events,
};

#[derive(Debug)]
pub(crate) enum Request {
    Load,
    Enable(String),
    Disconnect { network: String, account: String },
    TelegramKeys { api_id: u32, api_hash: Secret },
    Connect(Login),
}

/// A login to carry out, and where its owner answers it.
#[derive(Debug)]
pub(crate) struct Login {
    pub(crate) attempt: LoginAttempt,
    pub(crate) network: String,
    pub(crate) flow: String,
    pub(crate) answers: mpsc::UnboundedReceiver<Answer>,
}

#[derive(Debug)]
pub(crate) enum Answer {
    Values(Vec<(String, Secret)>),
    Cancel,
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
                running.spawn(async move {
                    match request {
                        Request::Connect(login) => connect(&client, &events, login).await,
                        request => events.emit(serve(&client, request).await),
                    }
                });
            }
            Some(_) = running.join_next() => {}
        }
    }
}

/// Answers a request that has a single outcome.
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
        Request::TelegramKeys { api_id, api_hash } => {
            match client.set_telegram_keys(api_id, &api_hash).await {
                Ok(()) => DomainEvent::TelegramKeysSaved,
                Err(error) => DomainEvent::TelegramKeysFailed(failure(error)),
            }
        }
        Request::Connect(_) => unreachable!("a login has more than one outcome"),
    }
}

/// How the backend and its networks say that a login ran out of time.
const TIMED_OUT: &str = "FI.MAU.BRIDGE.LOGIN_TIMED_OUT";

/// Why a login stopped short of an account.
enum End {
    Cancelled,
    Expired,
    Failed(BackendError),
}

/// Carries a login through its steps. The request of a step is only given up
/// when the login is: the backend moves on even if nobody waits for its answer.
async fn connect(client: &Client, events: &Events, login: Login) {
    let Login {
        attempt,
        network,
        flow,
        mut answers,
    } = login;
    // A login can only be cancelled by the id its start answers with, so a
    // cancel that comes before that has to wait.
    let start = client.start_login(&network, &flow);
    tokio::pin!(start);
    let mut given_up = false;
    let reply = loop {
        tokio::select! {
            reply = &mut start => break reply,
            () = cancelled(&mut answers), if !given_up => given_up = true,
        }
    };
    let reply = match reply {
        Ok(reply) => reply,
        Err(error) => {
            if !given_up {
                // Closed before its end is told: it takes no answer after that.
                answers.close();
                let error = failure(error);
                events.emit(DomainEvent::LoginFailed { attempt, error });
            }
            return;
        }
    };
    let id = reply.login_id;
    let mut step = reply.step;
    let end = loop {
        if given_up {
            break End::Cancelled;
        }
        match advance(client, events, attempt, &id, step, &mut answers).await {
            Ok(Some(next)) => step = next,
            Ok(None) => return,
            Err(end) => break end,
        }
    };
    let told = match end {
        End::Cancelled => None,
        End::Expired => Some(DomainEvent::LoginExpired { attempt }),
        End::Failed(error) => Some(DomainEvent::LoginFailed { attempt, error }),
    };
    if let Some(told) = told {
        answers.close();
        events.emit(told);
    }
    // The backend ends a login on most errors; this reaches the ones it keeps.
    // One that is already gone refuses, which changes nothing.
    let _ = client.cancel_login(&id).await;
}

/// Shows or asks `step` and returns the one after it, or `None` once the
/// account is connected.
async fn advance(
    client: &Client,
    events: &Events,
    attempt: LoginAttempt,
    login: &str,
    step: WireStep,
    answers: &mut mpsc::UnboundedReceiver<Answer>,
) -> Result<Option<WireStep>, End> {
    let WireStep {
        kind,
        step_id,
        instructions,
        display_and_wait,
        user_input,
    } = step;
    let stepped = |step| events.emit(DomainEvent::LoginStepped { attempt, step });
    let unsupported = || {
        let reason = "this way of connecting is not supported".into();
        End::Failed(BackendError::Rejected(reason))
    };
    let failed = |error| match error {
        ApiError::Refused { ref code, .. } if code == TIMED_OUT => End::Expired,
        error => End::Failed(failure(error)),
    };
    match kind.as_str() {
        "complete" => {
            answers.close();
            stepped(LoginStep::Connected);
            Ok(None)
        }
        "display_and_wait" => {
            let data = Secret::new(display_and_wait.data);
            let display = match display_and_wait.kind.as_str() {
                "qr" => LoginDisplay::Qr(data),
                "code" | "emoji" => LoginDisplay::Code(data),
                "nothing" => LoginDisplay::Nothing,
                _ => return Err(unsupported()),
            };
            stepped(LoginStep::Show {
                instructions,
                display,
            });
            tokio::select! {
                reply = client.login_step(login, &step_id, &kind, &[]) => {
                    Ok(Some(reply.map_err(failed)?.step))
                }
                () = cancelled(answers) => Err(End::Cancelled),
            }
        }
        "user_input" => {
            let fields = user_input.fields.into_iter().map(field).collect();
            stepped(LoginStep::Ask {
                instructions,
                fields,
            });
            loop {
                let Some(Answer::Values(values)) = answers.recv().await else {
                    return Err(End::Cancelled);
                };
                let reply = tokio::select! {
                    reply = client.login_step(login, &step_id, &kind, &values) => reply,
                    () = cancelled(answers) => return Err(End::Cancelled),
                };
                match reply {
                    // The backend keeps the step, so that it can be fixed.
                    Err(ApiError::Refused { code, message }) if code == "M_INVALID_PARAM" => {
                        events.emit(DomainEvent::LoginInputRefused {
                            attempt,
                            reason: message,
                        });
                    }
                    reply => return Ok(Some(reply.map_err(failed)?.step)),
                }
            }
        }
        _ => Err(unsupported()),
    }
}

/// Returns once the login is cancelled. Values sent meanwhile answer no step
/// and are dropped.
async fn cancelled(answers: &mut mpsc::UnboundedReceiver<Answer>) {
    while let Some(Answer::Values(_)) = answers.recv().await {}
}

fn field(wire: WireField) -> LoginField {
    let kind = match wire.kind.as_str() {
        "password" | "token" => LoginFieldKind::Password,
        "phone_number" => LoginFieldKind::PhoneNumber,
        "2fa_code" | "captcha_code" => LoginFieldKind::Code,
        "select" => LoginFieldKind::Choice(wire.options),
        _ => LoginFieldKind::Text,
    };
    LoginField {
        id: wire.id,
        kind,
        name: wire.name,
        description: wire.description,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::LoginReply;

    /// A step as the backend writes it for its networks, extra keys included.
    #[test]
    fn the_fields_of_a_real_step_are_read() {
        let body = r#"{"login_id":"a","step":{"type":"user_input","step_id":"s","txn_id":"t",
            "instructions":"","user_input":{"attachments":null,"fields":[
            {"type":"phone_number","id":"a","name":"A","description":"","autofill_domain":"x"},
            {"type":"2fa_code","id":"b","name":"B","description":""},
            {"type":"token","id":"c","name":"C","description":"","pattern":"x"},
            {"type":"select","id":"d","name":"D","description":"","options":["x","y"]},
            {"type":"username","id":"e","name":"E","description":""}]}}}"#;
        let reply: LoginReply = serde_json::from_str(body).unwrap();
        let fields = reply.step.user_input.fields.into_iter();
        let kinds: Vec<_> = fields.map(|wire| field(wire).kind).collect();
        assert_eq!(
            kinds,
            [
                LoginFieldKind::PhoneNumber,
                LoginFieldKind::Code,
                LoginFieldKind::Password,
                LoginFieldKind::Choice(vec!["x".into(), "y".into()]),
                LoginFieldKind::Text,
            ]
        );
    }
}
