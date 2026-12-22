use std::{
    collections::{BTreeMap, HashSet},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use tokio::sync::{mpsc, oneshot, watch};
use unichat_core::{
    BackendError, ConnectionState, ConversationId, DomainEvent, EventSink, MessagingBackend,
    Timestamp,
};

use crate::{
    api::{ApiError, Client, SyncResponse},
    room::Room,
    session::Session,
};

/// How long to wait before syncing again after a failure. The delay doubles
/// with every failure in a row.
#[derive(Clone, Copy, Debug)]
pub struct RetryDelay {
    pub first: Duration,
    pub max: Duration,
}

impl Default for RetryDelay {
    fn default() -> Self {
        Self {
            first: Duration::from_secs(1),
            max: Duration::from_secs(60),
        }
    }
}

/// Syncs and sends on a thread of its own.
#[derive(Debug)]
pub struct MatrixBackend {
    session: Session,
    retry: RetryDelay,
    worker: Mutex<Option<Worker>>,
}

/// The conversations a text can go to; `None` until the first sync.
type Known = Arc<Mutex<Option<HashSet<ConversationId>>>>;

#[derive(Debug)]
struct Worker {
    thread: JoinHandle<()>,
    stop: oneshot::Sender<()>,
    stopped: Arc<AtomicBool>,
    texts: mpsc::UnboundedSender<Text>,
    known: Known,
}

/// The event sink, silent once the backend is stopped.
#[derive(Clone)]
struct Events {
    sink: Arc<dyn EventSink>,
    stopped: Arc<AtomicBool>,
}

impl Events {
    fn emit(&self, event: DomainEvent) {
        if !self.stopped.load(Ordering::Acquire) {
            self.sink.emit(event);
        }
    }
}

#[derive(Debug)]
struct Text {
    conversation_id: ConversationId,
    body: String,
}

impl MatrixBackend {
    pub fn new(session: Session) -> Self {
        Self {
            session,
            retry: RetryDelay::default(),
            worker: Mutex::default(),
        }
    }

    pub fn with_retry_delay(mut self, retry: RetryDelay) -> Self {
        self.retry = retry;
        self
    }
}

impl MessagingBackend for MatrixBackend {
    fn start(&self, events: Arc<dyn EventSink>) -> Result<(), BackendError> {
        let mut worker = lock(&self.worker);
        if worker.as_ref().is_some_and(|w| !w.thread.is_finished()) {
            return Err(BackendError::Unavailable("already started".into()));
        }
        let unavailable = |error: std::io::Error| BackendError::Unavailable(error.to_string());
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(unavailable)?;
        let client = Arc::new(Client::new(&self.session)?);
        let (stop, stopped) = oneshot::channel();
        let (texts, queued) = mpsc::unbounded_channel();
        let known = Known::default();
        let is_stopped = Arc::new(AtomicBool::new(false));
        let sync = Sync {
            client,
            events: Events {
                sink: events,
                stopped: is_stopped.clone(),
            },
            owner: self.session.user_id.clone(),
            retry: self.retry,
            known: known.clone(),
            rooms: None,
        };
        let thread = thread::Builder::new()
            .name("matrix".into())
            .spawn(move || runtime.block_on(run(sync, queued, stopped)))
            .map_err(unavailable)?;
        *worker = Some(Worker {
            thread,
            stop,
            stopped: is_stopped,
            texts,
            known,
        });
        Ok(())
    }

    fn send_text(&self, conversation: &ConversationId, body: &str) -> Result<(), BackendError> {
        let worker = lock(&self.worker);
        let Some(worker) = &*worker else {
            return Err(BackendError::Unavailable("not started".into()));
        };
        match &*lock(&worker.known) {
            None => return Err(BackendError::Unavailable("not synchronized yet".into())),
            Some(known) if !known.contains(conversation) => {
                return Err(BackendError::UnknownConversation(conversation.clone()));
            }
            Some(_) => {}
        }
        let text = Text {
            conversation_id: conversation.clone(),
            body: body.into(),
        };
        worker
            .texts
            .send(text)
            .map_err(|_| BackendError::Unavailable("the session ended".into()))
    }

    fn stop(&self) {
        let Some(worker) = lock(&self.worker).take() else {
            return;
        };
        worker.stopped.store(true, Ordering::Release);
        // Fails only when the worker already ended.
        let _ = worker.stop.send(());
        // An event sink may stop the backend from the worker's own thread,
        // which cannot wait for itself.
        if worker.thread.thread().id() != thread::current().id() {
            let _ = worker.thread.join();
        }
    }
}

impl Drop for MatrixBackend {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Runs until stopped or signed out. Stopping drops the requests in flight,
/// which cancels them.
async fn run(
    mut sync: Sync,
    queued: mpsc::UnboundedReceiver<Text>,
    stopped: oneshot::Receiver<()>,
) {
    let (sign_out, signed_out) = watch::channel(false);
    let sending = send_texts(sync.client.clone(), sync.events.clone(), queued, signed_out);
    let syncing = async {
        sync.run().await;
        let _ = sign_out.send(true);
    };
    tokio::select! {
        biased;
        _ = stopped => {}
        _ = async { tokio::join!(syncing, sending) } => {}
    }
}

/// Sends queued texts one at a time, so that they keep their order. Once
/// signed out, reports every text left as failed and ends.
async fn send_texts(
    client: Arc<Client>,
    events: Events,
    mut queued: mpsc::UnboundedReceiver<Text>,
    mut signed_out: watch::Receiver<bool>,
) {
    let failed = |text: Text, error: ApiError| {
        events.emit(DomainEvent::SendFailed {
            conversation_id: text.conversation_id,
            body: text.body,
            error: error.into(),
        });
    };
    // The server drops a repeated transaction, so they must differ between runs.
    let run = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let mut number = 0_u64;
    loop {
        let text = tokio::select! {
            biased;
            _ = signed_out.wait_for(|out| *out) => break,
            text = queued.recv() => text,
        };
        let Some(text) = text else { return };
        number += 1;
        let transaction = format!("unichat-{run}-{number}");
        let sent = tokio::select! {
            biased;
            _ = signed_out.wait_for(|out| *out) => Err(ApiError::SignedOut),
            sent = client.send_text(text.conversation_id.as_str(), &transaction, &text.body) => sent,
        };
        if let Err(error) = sent {
            failed(text, error);
        }
    }
    // Closed first, so that a later send is refused instead of forgotten.
    queued.close();
    while let Ok(text) = queued.try_recv() {
        failed(text, ApiError::SignedOut);
    }
}

struct Sync {
    client: Arc<Client>,
    events: Events,
    owner: String,
    retry: RetryDelay,
    known: Known,
    /// `None` until the first sync.
    rooms: Option<BTreeMap<String, Room>>,
}

impl Sync {
    /// Ends only when the session is no longer valid.
    async fn run(&mut self) {
        let mut state = ConnectionState::Connecting;
        self.connection_changed(state);
        let mut since: Option<String> = None;
        let mut delay = self.retry.first;
        loop {
            let next = match self.client.sync(since.as_deref()).await {
                Ok(response) => {
                    delay = self.retry.first;
                    since = Some(response.next_batch.clone());
                    if state != ConnectionState::Connected {
                        self.connection_changed(ConnectionState::Connected);
                    }
                    self.receive(response);
                    ConnectionState::Connected
                }
                Err(ApiError::SignedOut) => {
                    self.connection_changed(ConnectionState::SignedOut);
                    return;
                }
                Err(_) => {
                    if state != ConnectionState::Disconnected {
                        self.connection_changed(ConnectionState::Disconnected);
                    }
                    tokio::time::sleep(delay).await;
                    delay = (delay * 2).min(self.retry.max);
                    ConnectionState::Disconnected
                }
            };
            state = next;
        }
    }

    fn connection_changed(&self, state: ConnectionState) {
        self.events.emit(DomainEvent::ConnectionChanged(state));
    }

    fn receive(&mut self, response: SyncResponse) {
        let is_first = self.rooms.is_none();
        let rooms = self.rooms.get_or_insert_default();
        let newest = rooms.values().filter_map(Room::last_message_at).max();
        let mut changes = Vec::new();

        for (id, update) in response.rooms.join {
            let is_new = !rooms.contains_key(&id);
            let room = rooms.entry(id.clone()).or_default();
            let before = room.conversation(&id).filter(|_| !is_new);
            let last_known = if is_new {
                newest
            } else {
                room.last_message_at()
            };
            let received = room.receive(&id, update, &self.owner);
            let Some(conversation) = room.conversation(&id) else {
                continue;
            };
            if before.as_ref() != Some(&conversation) {
                changes.push(DomainEvent::ConversationUpdated(conversation));
            }
            let is_news = |sent_at: Timestamp| {
                !received.is_whole_room || last_known.is_none_or(|last| sent_at > last)
            };
            changes.extend(
                received
                    .messages
                    .into_iter()
                    .filter(|message| is_news(message.sent_at))
                    .map(DomainEvent::MessageReceived),
            );
        }
        for id in response.rooms.leave.into_keys() {
            if let Some(room) = rooms.remove(&id)
                && room.conversation(&id).is_some()
            {
                changes.push(DomainEvent::ConversationRemoved(ConversationId::new(id)));
            }
        }

        let conversations: Vec<_> = rooms
            .iter()
            .filter_map(|(id, room)| room.conversation(id))
            .collect();
        *lock(&self.known) = Some(conversations.iter().map(|c| c.id.clone()).collect());
        if is_first {
            // Everything in the first sync is history: one snapshot covers it.
            changes = vec![DomainEvent::ConversationsReplaced(conversations)];
        }
        for change in changes {
            self.events.emit(change);
        }
    }
}

/// The guarded values stay valid even if a holder panicked.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
