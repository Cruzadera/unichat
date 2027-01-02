use std::{
    collections::HashSet,
    collections::{BTreeMap, HashMap},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde_json::json;
use tokio::{
    sync::{mpsc, oneshot, watch},
    task::JoinSet,
};
use unichat_core::{
    AttachmentId, BackendError, ConnectionState, ConversationId, DomainEvent, EventSink,
    LoginAttempt, Mention, Message, MessageId, MessagingBackend, PageToken, Secret, Timestamp,
    Upload,
};

use crate::{
    api::{ApiError, Client, SyncResponse},
    forward, history, mention,
    provisioning::{self, Answer, Login, Request},
    room::Room,
    session::Session,
    upload,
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

/// Syncs, sends, and loads history on a thread of its own.
#[derive(Debug)]
pub struct MatrixBackend {
    session: Session,
    retry: RetryDelay,
    worker: Mutex<Option<Worker>>,
    /// Numbers the logins, also across restarts.
    attempts: AtomicU64,
}

/// The conversations a text can go to; `None` until the first sync.
type Known = Arc<Mutex<Option<HashMap<ConversationId, ReadState>>>>;

#[derive(Debug)]
struct Worker {
    thread: JoinHandle<()>,
    stop: oneshot::Sender<()>,
    stopped: Arc<AtomicBool>,
    texts: mpsc::UnboundedSender<Sent>,
    marks: mpsc::UnboundedSender<Mark>,
    /// Marked unread from here, which the server may not have echoed yet.
    asked_unread: HashSet<ConversationId>,
    pages: mpsc::UnboundedSender<PageRequest>,
    media: mpsc::UnboundedSender<AttachmentId>,
    uploads: mpsc::UnboundedSender<(ConversationId, Upload)>,
    networks: mpsc::UnboundedSender<Request>,
    /// Where to answer the logins that may still be going on.
    logins: HashMap<LoginAttempt, mpsc::UnboundedSender<Answer>>,
    known: Known,
}

/// The event sink, silent once the backend is stopped.
#[derive(Clone)]
pub(crate) struct Events {
    sink: Arc<dyn EventSink>,
    stopped: Arc<AtomicBool>,
}

impl Events {
    pub(crate) fn emit(&self, event: DomainEvent) {
        if !self.stopped.load(Ordering::Acquire) {
            self.sink.emit(event);
        }
    }
}

/// What the owner asked for and the worker has yet to do.
struct Queues {
    texts: mpsc::UnboundedReceiver<Sent>,
    marks: mpsc::UnboundedReceiver<Mark>,
    pages: mpsc::UnboundedReceiver<PageRequest>,
    media: mpsc::UnboundedReceiver<AttachmentId>,
    uploads: mpsc::UnboundedReceiver<(ConversationId, Upload)>,
    networks: mpsc::UnboundedReceiver<Request>,
}

#[derive(Debug)]
struct Sent {
    conversation_id: ConversationId,
    what: What,
}

/// What the owner sends, one at a time and in order.
#[derive(Debug)]
enum What {
    Text {
        body: String,
        mentions: Vec<Mention>,
        reply_to: Option<MessageId>,
    },
    Edit {
        message: MessageId,
        body: String,
        mentions: Vec<Mention>,
    },
    Reaction {
        message: MessageId,
        emoji: String,
    },
    Removal(MessageId),
    /// A copy of a message of the conversation `from`.
    Forward {
        from: ConversationId,
        message: MessageId,
        /// The text it shows, when it was edited.
        edited: Option<String>,
    },
}

/// Marks and typing notices have their own queue: they keep their order and
/// never delay a text.
#[derive(Debug)]
enum Mark {
    Read {
        conversation_id: ConversationId,
        read: ReadState,
        receipt: bool,
    },
    Unread(ConversationId),
    Typing {
        conversation_id: ConversationId,
        typing: bool,
    },
}

/// What marking a conversation needs to know about it.
#[derive(Clone, Debug)]
struct ReadState {
    latest: Option<String>,
    marked_unread: bool,
}

#[derive(Debug)]
struct PageRequest {
    conversation_id: ConversationId,
    before: Option<PageToken>,
}

impl Worker {
    fn known(&self, conversation: &ConversationId) -> Result<ReadState, BackendError> {
        match &*lock(&self.known) {
            None => Err(BackendError::Unavailable("not synchronized yet".into())),
            Some(known) => known
                .get(conversation)
                .cloned()
                .ok_or_else(|| BackendError::UnknownConversation(conversation.clone())),
        }
    }
}

impl MatrixBackend {
    pub fn new(session: Session) -> Self {
        Self {
            session,
            retry: RetryDelay::default(),
            worker: Mutex::default(),
            attempts: AtomicU64::new(0),
        }
    }

    pub fn with_retry_delay(mut self, retry: RetryDelay) -> Self {
        self.retry = retry;
        self
    }
}

impl MatrixBackend {
    fn send(&self, conversation: &ConversationId, what: What) -> Result<(), BackendError> {
        let worker = lock(&self.worker);
        let Some(worker) = &*worker else {
            return Err(BackendError::Unavailable("not started".into()));
        };
        worker.known(conversation)?;
        let sent = Sent {
            conversation_id: conversation.clone(),
            what,
        };
        worker.texts.send(sent).map_err(|_| session_ended())
    }

    /// Managing networks does not wait for the first sync.
    fn ask(&self, request: Request) -> Result<(), BackendError> {
        let worker = lock(&self.worker);
        let Some(worker) = &*worker else {
            return Err(BackendError::Unavailable("not started".into()));
        };
        worker.networks.send(request).map_err(|_| session_ended())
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
        let (marks, asked) = mpsc::unbounded_channel();
        let (pages, requested) = mpsc::unbounded_channel();
        let (media, files) = mpsc::unbounded_channel();
        let (uploads, outgoing) = mpsc::unbounded_channel();
        let (networks, managed) = mpsc::unbounded_channel();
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
        let queues = Queues {
            texts: queued,
            marks: asked,
            pages: requested,
            media: files,
            uploads: outgoing,
            networks: managed,
        };
        let thread = thread::Builder::new()
            .name("matrix".into())
            .spawn(move || runtime.block_on(run(sync, queues, stopped)))
            .map_err(unavailable)?;
        *worker = Some(Worker {
            thread,
            stop,
            stopped: is_stopped,
            texts,
            marks,
            asked_unread: HashSet::new(),
            pages,
            media,
            uploads,
            networks,
            logins: HashMap::new(),
            known,
        });
        Ok(())
    }

    fn send_text(
        &self,
        conversation: &ConversationId,
        body: &str,
        mentions: &[Mention],
        reply_to: Option<&MessageId>,
    ) -> Result<(), BackendError> {
        let what = What::Text {
            body: body.into(),
            mentions: mentions.to_vec(),
            reply_to: reply_to.cloned(),
        };
        self.send(conversation, what)
    }

    fn forward(&self, message: &Message, to: &ConversationId) -> Result<(), BackendError> {
        // A location's text is not what it shares.
        let edited = message.edited && message.location.is_none();
        let what = What::Forward {
            from: message.conversation_id.clone(),
            message: message.id.clone(),
            edited: edited.then(|| message.body.clone()),
        };
        self.send(to, what)
    }

    fn edit_text(
        &self,
        conversation: &ConversationId,
        message: &MessageId,
        body: &str,
        mentions: &[Mention],
    ) -> Result<(), BackendError> {
        let what = What::Edit {
            message: message.clone(),
            body: body.into(),
            mentions: mentions.to_vec(),
        };
        self.send(conversation, what)
    }

    fn send_file(
        &self,
        conversation: &ConversationId,
        upload: &Upload,
    ) -> Result<(), BackendError> {
        let worker = lock(&self.worker);
        let Some(worker) = &*worker else {
            return Err(BackendError::Unavailable("not started".into()));
        };
        worker.known(conversation)?;
        let queued = (conversation.clone(), upload.clone());
        worker.uploads.send(queued).map_err(|_| session_ended())
    }

    fn react(
        &self,
        conversation: &ConversationId,
        message: &MessageId,
        emoji: &str,
    ) -> Result<(), BackendError> {
        let what = What::Reaction {
            message: message.clone(),
            emoji: emoji.into(),
        };
        self.send(conversation, what)
    }

    fn unreact(
        &self,
        conversation: &ConversationId,
        reaction: &MessageId,
    ) -> Result<(), BackendError> {
        self.send(conversation, What::Removal(reaction.clone()))
    }

    fn mark_read(&self, conversation: &ConversationId, receipt: bool) -> Result<(), BackendError> {
        let mut worker = lock(&self.worker);
        let Some(worker) = &mut *worker else {
            return Err(BackendError::Unavailable("not started".into()));
        };
        let mut read = worker.known(conversation)?;
        read.marked_unread |= worker.asked_unread.remove(conversation);
        let mark = Mark::Read {
            conversation_id: conversation.clone(),
            read,
            receipt,
        };
        worker.marks.send(mark).map_err(|_| session_ended())
    }

    fn mark_unread(&self, conversation: &ConversationId) -> Result<(), BackendError> {
        let mut worker = lock(&self.worker);
        let Some(worker) = &mut *worker else {
            return Err(BackendError::Unavailable("not started".into()));
        };
        worker.known(conversation)?;
        worker.asked_unread.insert(conversation.clone());
        let mark = Mark::Unread(conversation.clone());
        worker.marks.send(mark).map_err(|_| session_ended())
    }

    fn set_typing(&self, conversation: &ConversationId, typing: bool) -> Result<(), BackendError> {
        let worker = lock(&self.worker);
        let Some(worker) = &*worker else {
            return Err(BackendError::Unavailable("not started".into()));
        };
        worker.known(conversation)?;
        let mark = Mark::Typing {
            conversation_id: conversation.clone(),
            typing,
        };
        worker.marks.send(mark).map_err(|_| session_ended())
    }

    fn load_messages(
        &self,
        conversation: &ConversationId,
        before: Option<&PageToken>,
    ) -> Result<(), BackendError> {
        let worker = lock(&self.worker);
        let Some(worker) = &*worker else {
            return Err(BackendError::Unavailable("not started".into()));
        };
        worker.known(conversation)?;
        let request = PageRequest {
            conversation_id: conversation.clone(),
            before: before.cloned(),
        };
        worker.pages.send(request).map_err(|_| session_ended())
    }

    fn load_media(&self, attachment: &AttachmentId) -> Result<(), BackendError> {
        let worker = lock(&self.worker);
        let Some(worker) = &*worker else {
            return Err(BackendError::Unavailable("not started".into()));
        };
        worker
            .media
            .send(attachment.clone())
            .map_err(|_| session_ended())
    }

    fn load_networks(&self) -> Result<(), BackendError> {
        self.ask(Request::Load)
    }

    fn enable_network(&self, network: &str) -> Result<(), BackendError> {
        self.ask(Request::Enable(network.into()))
    }

    fn disconnect_account(&self, network: &str, account: &str) -> Result<(), BackendError> {
        self.ask(Request::Disconnect {
            network: network.into(),
            account: account.into(),
        })
    }

    fn set_telegram_keys(&self, api_id: u32, api_hash: &Secret) -> Result<(), BackendError> {
        self.ask(Request::TelegramKeys {
            api_id,
            api_hash: api_hash.clone(),
        })
    }

    fn connect(&self, network: &str, flow: &str) -> Result<LoginAttempt, BackendError> {
        let mut worker = lock(&self.worker);
        let Some(worker) = &mut *worker else {
            return Err(BackendError::Unavailable("not started".into()));
        };
        let attempt = LoginAttempt(self.attempts.fetch_add(1, Ordering::Relaxed));
        let (answers, received) = mpsc::unbounded_channel();
        let login = Login {
            attempt,
            network: network.into(),
            flow: flow.into(),
            answers: received,
        };
        worker
            .networks
            .send(Request::Connect(login))
            .map_err(|_| session_ended())?;
        worker.logins.retain(|_, login| !login.is_closed());
        worker.logins.insert(attempt, answers);
        Ok(attempt)
    }

    fn submit_login(
        &self,
        attempt: LoginAttempt,
        values: &[(String, Secret)],
    ) -> Result<(), BackendError> {
        let worker = lock(&self.worker);
        let Some(worker) = &*worker else {
            return Err(BackendError::Unavailable("not started".into()));
        };
        let answer = Answer::Values(values.to_vec());
        worker
            .logins
            .get(&attempt)
            .and_then(|login| login.send(answer).ok())
            .ok_or_else(|| BackendError::Rejected("this login is over".into()))
    }

    fn cancel_login(&self, attempt: LoginAttempt) -> Result<(), BackendError> {
        let mut worker = lock(&self.worker);
        let Some(worker) = &mut *worker else {
            return Err(BackendError::Unavailable("not started".into()));
        };
        if let Some(login) = worker.logins.remove(&attempt) {
            // Fails only when the login is over already.
            let _ = login.send(Answer::Cancel);
        }
        Ok(())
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
async fn run(mut sync: Sync, queues: Queues, stopped: oneshot::Receiver<()>) {
    let (sign_out, signed_out) = watch::channel(false);
    let sending = send_texts(
        sync.client.clone(),
        sync.events.clone(),
        queues.texts,
        signed_out.clone(),
    );
    let uploading = upload::send_files(
        sync.client.clone(),
        sync.events.clone(),
        queues.uploads,
        signed_out.clone(),
    );
    let marking = send_marks(
        sync.client.clone(),
        sync.owner.clone(),
        queues.marks,
        signed_out,
    );
    let loading = load_pages(
        sync.client.clone(),
        sync.events.clone(),
        sync.owner.clone(),
        queues.pages,
    );
    let downloading = load_files(sync.client.clone(), sync.events.clone(), queues.media);
    let managing = provisioning::run(sync.client.clone(), sync.events.clone(), queues.networks);
    let syncing = async {
        sync.run().await;
        let _ = sign_out.send(true);
    };
    tokio::select! {
        biased;
        _ = stopped => {}
        _ = async { tokio::join!(syncing, sending, uploading, marking) } => {}
        _ = async { tokio::join!(loading, downloading, managing) } => {}
    }
}

/// How many attachments are downloaded at once.
const DOWNLOADS: usize = 4;

async fn load_files(
    client: Arc<Client>,
    events: Events,
    mut files: mpsc::UnboundedReceiver<AttachmentId>,
) {
    let mut downloads = JoinSet::new();
    loop {
        tokio::select! {
            file = files.recv(), if downloads.len() < DOWNLOADS => {
                let Some(attachment) = file else { return };
                let client = client.clone();
                downloads.spawn(async move {
                    let bytes = client.media(attachment.as_str()).await;
                    (attachment, bytes)
                });
            }
            Some(done) = downloads.join_next() => {
                let Ok((attachment, bytes)) = done else { continue };
                events.emit(match bytes {
                    Ok(bytes) => DomainEvent::MediaLoaded {
                        attachment,
                        bytes: bytes.into(),
                    },
                    Err(error) => DomainEvent::MediaFailed {
                        attachment,
                        error: error.into(),
                    },
                });
            }
        }
    }
}

/// Loads every requested page at once, apart from syncing and sending. The
/// requests in flight are cancelled when this is dropped.
async fn load_pages(
    client: Arc<Client>,
    events: Events,
    owner: String,
    mut requested: mpsc::UnboundedReceiver<PageRequest>,
) {
    let mut loading = JoinSet::new();
    loop {
        let request = tokio::select! {
            request = requested.recv() => request,
            Some(_) = loading.join_next() => continue,
        };
        let Some(PageRequest {
            conversation_id,
            before,
        }) = request
        else {
            return;
        };
        let (client, events, owner) = (client.clone(), events.clone(), owner.clone());
        loading.spawn(async move {
            let room = conversation_id.as_str();
            let event = match history::page(&client, room, before.as_ref(), &owner).await {
                Ok(page) => {
                    // Before the page, so that it shows as it is now.
                    for change in page.changes {
                        events.emit(DomainEvent::MessageChanged {
                            conversation_id: conversation_id.clone(),
                            change,
                        });
                    }
                    DomainEvent::HistoryLoaded {
                        conversation_id,
                        before,
                        messages: page.messages,
                        older: page.older,
                    }
                }
                Err(error) => DomainEvent::HistoryFailed {
                    conversation_id,
                    before,
                    error: error.into(),
                },
            };
            events.emit(event);
        });
    }
}

/// Sends what is queued one at a time, so that it keeps its order. Once the
/// session is revoked, what is left is reported as failed.
async fn send_texts(
    client: Arc<Client>,
    events: Events,
    mut queued: mpsc::UnboundedReceiver<Sent>,
    mut signed_out: watch::Receiver<bool>,
) {
    let failed = |sent: Sent, error: ApiError| {
        let conversation_id = sent.conversation_id;
        let error = error.into();
        events.emit(match sent.what {
            What::Text {
                body,
                mentions,
                reply_to,
            } => DomainEvent::SendFailed {
                conversation_id,
                body,
                mentions,
                reply_to,
                error,
            },
            What::Edit {
                message,
                body,
                mentions,
            } => DomainEvent::EditFailed {
                conversation_id,
                message,
                body,
                mentions,
                error,
            },
            What::Reaction { .. } | What::Removal(_) => DomainEvent::ReactionFailed {
                conversation_id,
                error,
            },
            What::Forward { .. } => DomainEvent::ForwardFailed {
                conversation_id,
                error,
            },
        });
    };
    // The server drops a repeated transaction, so they must differ between runs.
    let run = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let mut number = 0_u64;
    loop {
        let sent = tokio::select! {
            biased;
            _ = signed_out.wait_for(|out| *out) => break,
            sent = queued.recv() => sent,
        };
        let Some(sent) = sent else { return };
        number += 1;
        let transaction = format!("unichat-{run}-{number}");
        let outcome = tokio::select! {
            biased;
            _ = signed_out.wait_for(|out| *out) => Err(ApiError::SignedOut),
            outcome = deliver(&client, &sent, &transaction) => outcome,
        };
        if let Err(error) = outcome {
            failed(sent, error);
        }
    }
    // Closed first, so that a later send is refused instead of forgotten.
    queued.close();
    while let Ok(sent) = queued.try_recv() {
        failed(sent, ApiError::SignedOut);
    }
}

async fn deliver(client: &Client, sent: &Sent, transaction: &str) -> Result<(), ApiError> {
    let room = sent.conversation_id.as_str();
    match &sent.what {
        What::Text {
            body,
            mentions,
            reply_to,
        } => {
            let mut content = json!({"msgtype": "m.text", "body": body});
            mention::add(&mut content, body, mentions);
            if let Some(to) = reply_to {
                content["m.relates_to"] = json!({"m.in_reply_to": {"event_id": to.as_str()}});
            }
            client
                .send_event(room, "m.room.message", transaction, &content)
                .await
        }
        What::Edit {
            message,
            body,
            mentions,
        } => {
            let mut new = json!({"msgtype": "m.text", "body": body});
            mention::add(&mut new, body, mentions);
            // The outer text is for those who do not know edits.
            let content = json!({
                "msgtype": "m.text",
                "body": format!("* {body}"),
                "m.new_content": new,
                "m.relates_to": {"rel_type": "m.replace", "event_id": message.as_str()},
            });
            client
                .send_event(room, "m.room.message", transaction, &content)
                .await
        }
        What::Reaction { message, emoji } => {
            let content = json!({"m.relates_to": {
                "rel_type": "m.annotation", "event_id": message.as_str(), "key": emoji,
            }});
            client
                .send_event(room, "m.reaction", transaction, &content)
                .await
        }
        What::Removal(reaction) => client.redact(room, reaction.as_str(), transaction).await,
        What::Forward {
            from,
            message,
            edited,
        } => {
            let event = client.event(from.as_str(), message.as_str()).await?;
            let (kind, content) = forward::copy(&event, edited.as_deref())?;
            client.send_event(room, kind, transaction, &content).await
        }
    }
}

/// Makes the queued marks in order until the session ends. One that fails is
/// dropped: the server keeps the conversation as it was.
async fn send_marks(
    client: Arc<Client>,
    owner: String,
    mut asked: mpsc::UnboundedReceiver<Mark>,
    mut signed_out: watch::Receiver<bool>,
) {
    let marking = async {
        while let Some(mark) = asked.recv().await {
            match mark {
                Mark::Read {
                    conversation_id,
                    read,
                    receipt,
                } => {
                    let room = conversation_id.as_str();
                    if let Some(latest) = read.latest {
                        let _ = client.read_markers(room, &latest, receipt).await;
                    }
                    if read.marked_unread {
                        let _ = client.set_marked_unread(&owner, room, false).await;
                    }
                }
                Mark::Unread(conversation_id) => {
                    let room = conversation_id.as_str();
                    let _ = client.set_marked_unread(&owner, room, true).await;
                }
                Mark::Typing {
                    conversation_id,
                    typing,
                } => {
                    let room = conversation_id.as_str();
                    let _ = client.set_typing(&owner, room, typing).await;
                }
            }
        }
    };
    tokio::select! {
        biased;
        _ = signed_out.wait_for(|out| *out) => {}
        () = marking => {}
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
        let mut typing = Vec::new();

        for (id, update) in response.rooms.join {
            let is_new = !rooms.contains_key(&id);
            let room = rooms.entry(id.clone()).or_default();
            let before = room.conversation(&id).filter(|_| !is_new);
            let last_known = if is_new {
                newest
            } else {
                room.last_message_at()
            };
            let missed = update.timeline.limited && !is_first;
            let received = room.receive(&id, update, &self.owner);
            if is_first {
                room.unread.assume_read();
            }
            let Some(conversation) = room.conversation(&id) else {
                continue;
            };
            let conversation_id = conversation.id.clone();
            if before.as_ref() != Some(&conversation) {
                changes.push(DomainEvent::ConversationUpdated(conversation));
            }
            if missed {
                changes.push(DomainEvent::MessagesMissed(conversation_id));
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
            changes.extend(received.changes.into_iter().map(|change| {
                DomainEvent::MessageChanged {
                    conversation_id: ConversationId::new(id.as_str()),
                    change,
                }
            }));
            // After the changes, so that the text is back when it is told. Those
            // of the first sync are history: nobody is waiting for them.
            if !is_first {
                changes.extend(received.failed);
            }
            // After the messages: who is still writing outlasts them.
            if let Some(names) = received.typing {
                typing.push(DomainEvent::TypingChanged {
                    conversation_id: ConversationId::new(id),
                    names,
                });
            }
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
        let known = conversations.iter().filter_map(|conversation| {
            let unread = &rooms.get(conversation.id.as_str())?.unread;
            let read = ReadState {
                latest: unread.latest().map(str::to_owned),
                marked_unread: unread.is_marked_unread(),
            };
            Some((conversation.id.clone(), read))
        });
        *lock(&self.known) = Some(known.collect());
        if is_first {
            // Everything in the first sync is history: one snapshot covers it.
            changes = vec![DomainEvent::ConversationsReplaced(conversations)];
        }
        changes.append(&mut typing);
        for change in changes {
            self.events.emit(change);
        }
    }
}

fn session_ended() -> BackendError {
    BackendError::Unavailable("the session ended".into())
}

/// The guarded values stay valid even if a holder panicked.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
