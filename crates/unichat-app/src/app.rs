//! The conversations of an open account. It talks to messaging networks only
//! through [`MessagingBackend`].

use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc,
        mpsc::{self, Receiver, Sender},
    },
    time::Duration,
    time::Instant,
};

use eframe::egui::{
    Align, CentralPanel, Context, Frame, Id, Key, Label, Layout, Margin, Modifiers, Panel, Popup,
    RichText, ScrollArea, Sense, Stroke, Ui, Vec2, vec2,
};
use jiff::Zoned;
use unichat_core::{
    BackendError, Change, ChangeKind, ConnectionState, Conversation, ConversationId,
    ConversationList, DomainEvent, Message, MessageId, MessagingBackend, Notification, Throttle,
    Upload, cue,
};

use unichat_store::Thumbnails;

use crate::{
    accounts::Account,
    audio::Player,
    bubble::Media,
    composer::{Composer, Outgoing},
    connect::Connect,
    empty,
    files::Files,
    forwarding::Forwarding,
    header, icons,
    images::Images,
    instance,
    logout::Logout,
    notify::{Alert, Notifier, Silent},
    pins::Pins,
    preview::Preview,
    profiles::ProfileBar,
    save::Saves,
    search,
    settings::{Settings, ThemeChoice},
    sidebar::{self, RowAction},
    startup::{LoginEntry, Startup},
    theme,
    timeline_view::{Request, TimelineView},
    typing::{self, Writing},
    video::Videos,
};

/// The least width the conversation is given.
const CONTENT_WIDTH: f32 = 280.0;
const SIDEBAR_NARROWEST: f32 = 180.0;
/// Under this width of window, one pane is shown at a time.
const NARROW: f32 = 640.0;
/// The widest the groups of Settings are.
const SETTINGS_WIDTH: f32 = 600.0;

pub(crate) struct UniChatApp {
    user: String,
    has_session: bool,
    notice: Option<String>,
    /// The backend is the one UniChat runs.
    own_backend: bool,
    /// Why it did not come up, until it is reached.
    down: Option<String>,
    backend: Box<dyn MessagingBackend>,
    events: Receiver<DomainEvent>,
    connection: ConnectionState,
    conversations: ConversationList,
    query: String,
    composer: Composer,
    profiles: ProfileBar,
    pins: Pins,
    forwarding: Forwarding,
    images: Images,
    pub(crate) files: Files,
    pub(crate) player: Player,
    pub(crate) preview: Preview,
    pub(crate) video: Videos,
    pub(crate) saves: Saves,
    pub(crate) notifier: Arc<dyn Notifier>,
    throttle: Throttle,
    /// The conversations notified and not read since.
    notified: HashSet<ConversationId>,
    ctx: Context,
    /// The open conversation; only its messages are kept.
    open: Option<TimelineView>,
    openings: u64,
    /// Conversations whose newest page was asked for and not answered.
    awaiting_latest: HashSet<ConversationId>,
    selected: Option<ConversationId>,
    log_out_requested: bool,
    logout: Logout,
    settings: Settings,
    /// The settings page is shown instead of a conversation.
    in_settings: bool,
    /// Who else is writing, by conversation.
    typing: HashMap<ConversationId, Vec<String>>,
    writing: Writing,
    pub(crate) connect: Connect,
}

impl UniChatApp {
    /// Starts the account's backend.
    pub(crate) fn new(
        ctx: &Context,
        account: Account,
        settings: Settings,
    ) -> Result<Self, BackendError> {
        let Account {
            user,
            backend,
            has_session,
            notice,
            own_backend,
            down,
        } = account;
        let (sender, events) = mpsc::channel();
        let window = ctx.clone();
        let ctx = ctx.clone();
        backend.start(Arc::new(move |event: DomainEvent| {
            // Fails only once the window is gone, when nobody needs the event.
            if sender.send(event).is_ok() {
                ctx.request_repaint();
            }
        }))?;
        Ok(Self {
            user,
            has_session,
            notice,
            own_backend,
            down,
            backend,
            events,
            connection: ConnectionState::Connecting,
            conversations: ConversationList::default(),
            query: String::new(),
            composer: Composer::default(),
            profiles: ProfileBar::load(settings.profiles_path()),
            pins: Pins::load(settings.pins_path()),
            forwarding: Forwarding::default(),
            images: Images::default(),
            files: Files::default(),
            player: Player::default(),
            preview: Preview::default(),
            video: Videos::default(),
            saves: Saves::load(settings.save_folder_path()),
            notifier: Arc::new(Silent),
            throttle: Throttle::default(),
            notified: HashSet::new(),
            ctx: window,
            open: None,
            openings: 0,
            awaiting_latest: HashSet::new(),
            selected: None,
            log_out_requested: false,
            logout: Logout::default(),
            settings,
            in_settings: false,
            typing: HashMap::new(),
            writing: Writing::default(),
            connect: Connect::new(own_backend),
        })
    }

    /// The theme chosen in Settings.
    pub(crate) fn theme_choice(&self) -> ThemeChoice {
        self.settings.theme
    }

    /// The backend ended the session.
    pub(crate) fn is_signed_out(&self) -> bool {
        self.connection == ConnectionState::SignedOut
    }

    /// Removes what was kept of the messages `event` shows as deleted, whether
    /// or not their conversation is open.
    fn forget_deleted(&mut self, event: &DomainEvent) {
        match event {
            DomainEvent::MessageChanged {
                conversation_id,
                change,
            } if change.kind == ChangeKind::Removal => {
                self.forwarding.forget(conversation_id, &change.target);
                self.images.forget(conversation_id, &change.target);
                self.files.forget(conversation_id, &change.target);
                self.preview.forget(conversation_id, &change.target);
                self.video.forget(conversation_id, &change.target);
                self.saves.forget(conversation_id, &change.target);
                self.player.forget(conversation_id, &change.target);
            }
            DomainEvent::HistoryLoaded {
                conversation_id,
                messages,
                ..
            } => {
                for message in messages.iter().filter(|m| m.deleted) {
                    self.forwarding.forget(conversation_id, &message.id);
                    self.images.forget(conversation_id, &message.id);
                    self.files.forget(conversation_id, &message.id);
                    self.preview.forget(conversation_id, &message.id);
                    self.video.forget(conversation_id, &message.id);
                    self.saves.forget(conversation_id, &message.id);
                    self.player.forget(conversation_id, &message.id);
                }
            }
            _ => {}
        }
    }

    /// Keeps the pictures seen in `cache`.
    pub(crate) fn keep_pictures(&mut self, cache: Thumbnails) {
        self.images.cache = Some(cache);
    }

    /// Removes what was kept of the conversations, as the session ends.
    pub(crate) fn drop_kept_data(&self) {
        for id in &self.notified {
            self.notifier.withdraw(id);
        }
        if let Some(cache) = &self.images.cache {
            // What stays is private to the owner; there is nobody to tell.
            let _ = cache.clear();
        }
        if let Some(store) = &self.files.store {
            let _ = store.clear();
        }
    }

    /// The conversations with something waiting, leaving out the muted ones
    /// and those the active profile hides.
    pub(crate) fn unread_chats(&self) -> usize {
        let chats = self.conversations.conversations().iter();
        chats
            .filter(|c| (c.unread_count > 0 || c.marked_unread) && !c.muted)
            .filter(|c| self.profiles.shows(c))
            .count()
    }

    pub(crate) fn offer_startup(&mut self, entry: Arc<dyn LoginEntry>) {
        self.settings.startup = Some(Startup::load(entry, self.settings.startup_path()));
    }

    /// Shows the profile chosen for when UniChat starts at login.
    pub(crate) fn show_login_profile(&mut self) {
        if let Some(startup) = &self.settings.startup {
            self.profiles.open_at_login(&startup.profile);
        }
    }

    pub(crate) fn wants_to_log_out(&self) -> bool {
        self.log_out_requested
    }

    /// Set once when the own backend is to be restarted; the outcome goes to
    /// the sender.
    pub(crate) fn take_restart_request(&mut self) -> Option<Sender<Result<(), String>>> {
        self.connect.take_restart_request()
    }

    pub(crate) fn receive_events(&mut self) {
        self.connect.poll(&*self.backend);
        // Announced once the whole batch is in: what it also takes back or
        // corrects is not repeated to the desktop.
        let mut arrived: Vec<Message> = Vec::new();
        while let Ok(event) = self.events.try_recv() {
            if let DomainEvent::MessageReceived(message) = &event {
                arrived.push(message.clone());
            }
            if let DomainEvent::MessageChanged {
                conversation_id,
                change,
            } = &event
            {
                amend(&mut arrived, conversation_id, change);
            }
            self.forget_deleted(&event);
            self.connect.apply(&self.ctx, &*self.backend, &event);
            match &event {
                DomainEvent::ConnectionChanged(state) => {
                    self.connection = *state;
                    if *state == ConnectionState::Connected {
                        self.images.retry_failed();
                        self.down = None;
                    }
                    // What ended while unreachable would never be heard of.
                    if *state != ConnectionState::Connected {
                        self.typing.clear();
                    }
                }
                DomainEvent::TypingChanged {
                    conversation_id,
                    names,
                } => {
                    self.typing.insert(conversation_id.clone(), names.clone());
                }
                // A message ends its sender's typing.
                DomainEvent::MessageReceived(message) if !message.outgoing => {
                    if let Some(names) = self.typing.get_mut(&message.conversation_id) {
                        names.retain(|name| *name != message.sender_name);
                    }
                }
                DomainEvent::SendFailed {
                    conversation_id,
                    body,
                    mentions,
                    reply_to,
                    error,
                } => {
                    self.composer.failed(
                        conversation_id.clone(),
                        body.clone(),
                        mentions.clone(),
                        reply_to.clone(),
                        error.clone(),
                    );
                }
                DomainEvent::EditFailed {
                    conversation_id,
                    message,
                    body,
                    mentions,
                    error,
                } => {
                    self.composer.edit_failed(
                        conversation_id.clone(),
                        message.clone(),
                        body.clone(),
                        mentions.clone(),
                        error.clone(),
                    );
                }
                DomainEvent::FileSent {
                    conversation_id,
                    upload,
                } => self.composer.files.sent(conversation_id, upload),
                DomainEvent::FileFailed {
                    conversation_id,
                    upload,
                    error,
                } => self.composer.files.failed(
                    conversation_id.clone(),
                    upload.clone(),
                    error.clone(),
                ),
                DomainEvent::ForwardFailed {
                    conversation_id,
                    error,
                } => {
                    let mut chats = self.conversations.conversations().iter();
                    let chat = chats.find(|chat| chat.id == *conversation_id);
                    self.forwarding.failed(conversation_id, chat, error);
                }
                DomainEvent::ReactionFailed {
                    conversation_id,
                    error,
                } => {
                    self.composer
                        .reaction_failed(conversation_id.clone(), error.clone());
                }
                DomainEvent::MessageChanged {
                    conversation_id,
                    change,
                } => {
                    self.composer
                        .changed(conversation_id, change, &change.target);
                }
                DomainEvent::MessagesMissed(id) => self.composer.doubt(id),
                DomainEvent::MediaLoaded { attachment, bytes } => {
                    self.files.loaded(&self.ctx, attachment, bytes);
                    self.preview.loaded(&self.ctx, attachment, bytes);
                    let store = self.files.store.as_ref();
                    self.video.loaded(&self.ctx, attachment, bytes, store);
                    self.saves.loaded(&self.ctx, attachment, bytes);
                    self.player.loaded(&self.ctx, attachment, bytes);
                    self.images.loaded(&self.ctx, attachment, bytes.clone());
                }
                DomainEvent::MediaFailed { attachment, .. } => {
                    self.files.failed(attachment);
                    self.preview.failed(attachment);
                    self.video.failed(attachment);
                    self.saves.failed(attachment);
                    self.player.failed(attachment);
                    self.images.failed(attachment);
                }
                DomainEvent::ConversationRemoved(id) => {
                    self.typing.remove(id);
                    if self.selected.as_ref() == Some(id) {
                        self.selected = None;
                        self.open = None;
                    }
                }
                DomainEvent::HistoryLoaded {
                    conversation_id,
                    before: None,
                    ..
                }
                | DomainEvent::HistoryFailed {
                    conversation_id,
                    before: None,
                    ..
                } => {
                    self.awaiting_latest.remove(conversation_id);
                }
                _ => {}
            }
            self.conversations.apply(&event);
            if let Some(view) = &mut self.open {
                view.timeline.apply(&event);
            }
        }
        self.connect
            .welcome(self.conversations.conversations().is_empty());
        for message in &arrived {
            self.announce(message);
        }
        for click in self.notifier.clicks() {
            self.follow(&click.conversation, &click.message);
        }
        self.withdraw_read();
    }

    /// Raises the window on the message a clicked notification announced.
    fn follow(&mut self, id: &ConversationId, message: &MessageId) {
        let ctx = self.ctx.clone();
        instance::show(&ctx);
        let shown = self.conversation(id);
        if shown.is_none_or(|conversation| !self.profiles.shows(conversation)) {
            return;
        }
        self.open_conversation(&ctx, id.clone());
        if let Some(view) = &mut self.open {
            view.show_message(message.clone());
        }
    }

    /// Takes off the desktop what has been read, here or elsewhere.
    fn withdraw_read(&mut self) {
        let read: Vec<_> = self
            .notified
            .iter()
            .filter(|id| {
                self.conversation(id)
                    .is_none_or(|c| c.unread_count == 0 || c.marked_unread)
            })
            .cloned()
            .collect();
        for id in read {
            self.notified.remove(&id);
            self.throttle.reset(&id);
            self.notifier.withdraw(&id);
        }
    }

    /// Notifies of a new message, unless it is the owner's, muted, hidden by
    /// the profile, or already being looked at.
    fn announce(&mut self, message: &Message) {
        if !self.settings.notifications {
            return;
        }
        let id = &message.conversation_id;
        let focused = self
            .ctx
            .input(|input| input.viewport().focused.unwrap_or(true));
        let covered = self.in_settings || self.connect.is_open();
        let watched = focused && !covered && self.selected.as_ref() == Some(id);
        let announced = self
            .conversation(id)
            // Nothing waiting: it was read elsewhere while this was away.
            .filter(|c| c.unread_count > 0 && !c.marked_unread)
            .filter(|c| !watched && self.profiles.shows(c))
            .and_then(|c| {
                let notification = Notification::for_message(c, message)?;
                Some((notification, c.is_group, c.avatar.clone()))
            });
        let Some((mut notification, is_group, avatar)) = announced else {
            return;
        };
        let limited = self.settings.limit_repeats.covers(is_group);
        if !self
            .throttle
            .admit(id, message.for_owner, limited, Instant::now())
        {
            return;
        }
        if !self.settings.notification_preview {
            notification.body = "New message".into();
        }
        // One not on disk yet is fetched for the next notification.
        let picture = avatar.and_then(|avatar| {
            self.images.portrait(&avatar, id);
            let file = self.images.file(&avatar);
            if file.is_none() {
                self.images.see(&avatar);
            }
            file
        });
        let cue = cue(is_group, message.for_owner, self.settings.group_sounds);
        self.notified.insert(id.clone());
        self.notifier.notify(&Alert {
            notification,
            sound: cue.and_then(|cue| self.settings.sound(cue)),
            picture,
        });
    }

    /// Sends the backend the request for history that the open view has.
    fn request_history(&mut self, ctx: &Context) {
        let Some(view) = &mut self.open else {
            return;
        };
        while let Some(before) = view.timeline.take_request() {
            let id = view.timeline.conversation().clone();
            if before.is_none() && !self.awaiting_latest.insert(id.clone()) {
                // The answer under way may be older than this view: take it,
                // then ask again.
                view.timeline.apply(&DomainEvent::MessagesMissed(id));
            } else if let Err(error) = self.backend.load_messages(&id, before.as_ref()) {
                self.awaiting_latest.remove(&id);
                view.timeline.apply(&DomainEvent::HistoryFailed {
                    conversation_id: id,
                    before,
                    error,
                });
                ctx.request_repaint();
            }
        }
    }

    pub(crate) fn show(&mut self, ui: &mut Ui) {
        let colors = theme::colors(ui.visuals());
        if self.connect.is_open() {
            self.player.stop();
            self.video.close();
            self.video.show(ui.ctx(), &mut self.saves);
            self.show_connect(ui);
            return;
        }
        let to_search = search::keys(ui.ctx(), search_id(), &mut self.query);
        self.leave_settings_on_escape(ui.ctx());
        let narrow = ui.available_width() < NARROW;
        // The search is on the list, which a page of its own hides.
        if narrow && to_search {
            self.in_settings = false;
            self.close_conversation();
        }
        self.images.begin_frame(ui.ctx());
        self.take_dropped(ui.ctx());
        self.files.begin_frame();
        self.player.begin_frame(ui.ctx());
        for attachment in self.saves.begin_frame(ui.ctx()) {
            if self.backend.load_media(&attachment).is_err() {
                self.saves.failed(&attachment);
            }
        }
        let page = self.in_settings || self.open_one().is_some();
        let sidebar = Frame::new()
            .fill(colors.sidebar)
            .inner_margin(Margin::same(10));
        if narrow && !page {
            CentralPanel::default()
                .frame(sidebar)
                .show(ui, |ui| self.show_sidebar(ui, true));
        } else {
            if !narrow {
                // The sidebar gives way so that the conversation keeps room to
                // write.
                let widest = (ui.available_width() - CONTENT_WIDTH).clamp(SIDEBAR_NARROWEST, 520.0);
                Panel::left("sidebar")
                    .default_size(340.0)
                    .size_range(widest.min(240.0)..=widest)
                    .frame(sidebar)
                    .show(ui, |ui| self.show_sidebar(ui, false));
            }
            CentralPanel::default()
                .frame(Frame::new().fill(colors.content))
                .show(ui, |ui| {
                    if self.in_settings {
                        self.show_settings(ui, narrow);
                    } else {
                        self.show_conversation(ui, narrow);
                    }
                });
        }
        if !self.in_settings {
            self.logout.close();
            self.connect.leave_settings(ui.ctx());
        }
        self.log_out_requested |= self.logout.confirm(ui.ctx(), self.own_backend);
        if let Some(view) = &mut self.open
            && let Some((message, attachment)) = view.opening_file.take()
            && self.files.open(ui.ctx(), &message, &attachment)
            && self.backend.load_media(&attachment.id).is_err()
        {
            self.files.failed(&attachment.id);
        }
        if let Some(view) = &mut self.open
            && let Some((message, attachment)) = view.viewing.take()
        {
            self.preview.open(&message, &attachment);
            if self.backend.load_media(&attachment.id).is_err() {
                self.preview.failed(&attachment.id);
            }
        }
        if let Some(view) = &mut self.open
            && let Some((message, attachment)) = view.watching.take()
        {
            // One sound at a time.
            self.player.stop();
            let store = self.files.store.as_ref();
            if self.video.open(ui.ctx(), &message, &attachment, store)
                && self.backend.load_media(&attachment.id).is_err()
            {
                self.video.failed(&attachment.id);
            }
            ui.ctx().request_repaint();
        }
        if let Some(view) = &mut self.open
            && let Some((message, attachment)) = view.downloading.take()
        {
            let name = &attachment.file_name;
            self.saves
                .ask(ui.ctx(), &message, &attachment.id, name, None);
        }
        if let Some(view) = &mut self.open
            && let Some((message, attachment, ask)) = view.listening.take()
        {
            if self.player.ask(ui.ctx(), &message, &attachment, ask)
                && self.backend.load_media(&attachment.id).is_err()
            {
                self.player.failed(&attachment.id);
            }
            ui.ctx().request_repaint();
        }
        // Nobody could pause what is no longer on screen.
        if self.in_settings || self.player.conversation() != self.selected.as_ref() {
            self.player.stop();
        }
        // Left behind when something else opened another conversation.
        if self.preview.conversation() != self.selected.as_ref() {
            self.preview.close();
        }
        self.preview.show(ui.ctx(), &mut self.saves);
        // Nor anyone could stop a video behind Settings or another chat.
        if self.in_settings || self.video.conversation() != self.selected.as_ref() {
            self.video.close();
        }
        self.video.show(ui.ctx(), &mut self.saves);
        self.profiles
            .show_editor(ui.ctx(), &self.conversations, &mut self.images);
        self.show_forwarding(ui.ctx());
        // The history draws again once it has found its place.
        if ui.ctx().will_discard() {
            self.images.discard_wanted();
        }
        for attachment in self.images.take_wanted() {
            if self.images.load_cached(ui.ctx(), &attachment) {
                continue;
            }
            if self.backend.load_media(&attachment).is_err() {
                self.images.failed(&attachment);
            }
        }
        self.images.evict();
        if let Some((old, new)) = self.profiles.take_renamed()
            && let Some(startup) = &mut self.settings.startup
        {
            startup.renamed(&old, new);
        }
        self.close_what_is_hidden(ui.ctx());
        self.tell_writing(ui.ctx());
        self.read_what_is_seen(ui.ctx());
        self.withdraw_read();
        self.request_history(ui.ctx());
    }

    /// Asks for the chats of a message to forward, sends it to them, and
    /// says which did not get one.
    fn show_forwarding(&mut self, ctx: &Context) {
        let chosen = self
            .forwarding
            .show(ctx, &self.conversations, &mut self.images);
        if let Some((message, chats)) = chosen {
            // As it is now: it may have been edited while they were chosen.
            let shown = self.open.as_ref().and_then(|view| {
                let mut loaded = view.timeline.messages();
                loaded.find(|m| m.id == message.id && m.conversation_id == message.conversation_id)
            });
            let message = shown.unwrap_or(&message);
            for id in &chats {
                if let Err(error) = self.backend.forward(message, id) {
                    let mut known = self.conversations.conversations().iter();
                    let chat = known.find(|chat| chat.id == *id);
                    self.forwarding.failed(id, chat, &error);
                }
            }
            if self.selected.as_ref().is_some_and(|id| chats.contains(id))
                && let Some(view) = &mut self.open
            {
                view.go_to_latest();
            }
            ctx.request_repaint();
        }
        self.forwarding.show_failures(ctx);
    }

    /// The screen to connect chat networks, which takes the whole window.
    fn show_connect(&mut self, ui: &mut Ui) {
        let colors = theme::colors(ui.visuals());
        let frame = Frame::new()
            .fill(colors.content)
            .inner_margin(Margin::same(16));
        CentralPanel::default().frame(frame).show(ui, |ui| {
            if let Some(warning) = connection_warning(self.connection) {
                show_banner(ui, warning);
            }
            self.connect.show(ui, &*self.backend);
        });
    }

    /// Closes the open conversation when the profile hides it, so that it is
    /// not read unseen.
    fn close_what_is_hidden(&mut self, ctx: &Context) {
        let hidden = self
            .selected
            .as_ref()
            .and_then(|id| self.conversation(id))
            .is_some_and(|conversation| !self.profiles.shows(conversation));
        if hidden {
            self.selected = None;
            self.open = None;
            ctx.request_repaint();
        }
    }

    /// Tells the others when the owner starts and stops writing.
    fn tell_writing(&mut self, ctx: &Context) {
        let now = ctx.input(|input| input.time);
        let wrote = self.composer.take_wrote();
        let open = self
            .selected
            .as_ref()
            .filter(|_| !self.in_settings && self.settings.send_typing);
        let backend = &self.backend;
        self.writing.follow(now, open, wrote, |id, typing| {
            // A notice that cannot be given is not missed.
            let _ = backend.set_typing(id, typing);
        });
        if let Some(seconds) = self.writing.pauses_in(now) {
            ctx.request_repaint_after(Duration::from_secs_f64(seconds));
        }
    }

    /// Marks the open conversation as read while the owner is looking at it.
    fn read_what_is_seen(&mut self, ctx: &Context) {
        let focused = ctx.input(|input| input.viewport().focused.unwrap_or(true));
        if focused
            && !self.in_settings
            && let Some(id) = self.selected.clone()
            // A mark is the owner's reminder: only opening takes it back.
            && self
                .conversation(&id)
                .is_some_and(|c| c.unread_count > 0 && !c.marked_unread)
        {
            self.mark_read(ctx, &id);
        }
    }

    fn conversation(&self, id: &ConversationId) -> Option<&Conversation> {
        let mut conversations = self.conversations.conversations().iter();
        conversations.find(|conversation| conversation.id == *id)
    }

    fn mark_read(&mut self, ctx: &Context, id: &ConversationId) {
        let receipt = self.settings.send_read_receipts;
        if self.backend.mark_read(id, receipt).is_ok() {
            self.show_unread(ctx, id, 0);
        }
    }

    /// Shows the count at once; the backend confirms it later. A count above
    /// zero set here is always the owner's mark.
    fn show_unread(&mut self, ctx: &Context, id: &ConversationId, unread_count: u32) {
        if let Some(mut conversation) = self.conversation(id).cloned() {
            conversation.unread_count = unread_count;
            conversation.marked_unread = unread_count > 0;
            self.conversations
                .apply(&DomainEvent::ConversationUpdated(conversation));
            ctx.request_repaint();
        }
    }

    /// Files dropped on the window go to the open conversation.
    fn take_dropped(&mut self, ctx: &Context) {
        let dropped = ctx.input(|input| {
            let files = input.raw.dropped_files.iter();
            files
                .map(|file| file.path().to_path_buf())
                .collect::<Vec<_>>()
        });
        if let Some(view) = &self.open
            && !self.in_settings
        {
            for path in dropped {
                self.composer.files.add(view.timeline.conversation(), path);
            }
        }
    }

    /// Esc closes Settings, unless something is open over it: that takes it.
    fn leave_settings_on_escape(&mut self, ctx: &Context) {
        if self.in_settings
            && !Popup::is_any_open(ctx)
            && ctx.memory(|memory| memory.top_modal_layer().is_none())
            && ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape))
        {
            self.in_settings = false;
        }
    }

    fn show_settings(&mut self, ui: &mut Ui, narrow: bool) {
        let colors = theme::colors(ui.visuals());
        header::bar(ui, "settings header", if narrow { 8 } else { 16 }, |ui| {
            let size = vec2(ui.available_width(), 52.0);
            ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
                ui.set_min_size(size);
                if narrow && header::back_button(ui) {
                    self.in_settings = false;
                }
                let title = RichText::new("Settings").font(theme::semibold(18.0));
                ui.label(title.color(colors.text));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icons::button(ui, icons::CLOSE, "Close settings", 34.0).clicked() {
                        self.in_settings = false;
                    }
                });
            });
        });
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let width = (ui.available_width() - 32.0).min(SETTINGS_WIDTH);
            ui.vertical_centered(|ui| {
                let column = Layout::top_down(Align::Min);
                ui.allocate_ui_with_layout(vec2(width, 0.0), column, |ui| {
                    ui.set_width(width);
                    ui.add_space(12.0);
                    self.show_settings_groups(ui);
                });
            });
        });
    }

    fn show_settings_groups(&mut self, ui: &mut Ui) {
        if self.connect.show_settings(ui, &*self.backend) {
            self.in_settings = false;
            self.connect.open(&*self.backend);
            ui.ctx().request_repaint();
        }
        if let Some(sound) = self.settings.show(ui, self.profiles.names()) {
            self.notifier.preview(sound);
        }
        self.profiles.show_list(ui);
        self.logout.show(ui, &self.user, self.has_session);
    }

    fn show_sidebar(&mut self, ui: &mut Ui, alone: bool) {
        let colors = theme::colors(ui.visuals());
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("UniChat")
                    .font(theme::bold(20.0))
                    .color(colors.text),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icons::button(ui, icons::GEAR, "Settings", 34.0).clicked() {
                    self.in_settings = !self.in_settings;
                    // They may have changed, or not have loaded before. A
                    // backend that manages none refuses.
                    if self.in_settings {
                        let _ = self.backend.load_networks();
                    }
                    ui.ctx().request_repaint();
                }
            });
        });
        for notice in self.notice.iter().chain(&self.down) {
            ui.add(Label::new(RichText::new(notice).color(colors.warning)).wrap());
        }
        ui.add_space(6.0);
        if let Some(warning) = connection_warning(self.connection) {
            show_banner(ui, warning);
            ui.add_space(6.0);
        }
        search::field(
            ui,
            search_id(),
            &mut self.query,
            "Search",
            "Search by name",
            Some("Ctrl K"),
        );
        ui.add_space(6.0);
        self.profiles.show(ui, self.conversations.conversations());
        self.close_what_is_hidden(ui.ctx());

        let mut shown = self.conversations.search(&self.query);
        shown.retain(|conversation| self.profiles.shows(conversation));
        self.pins.sort(&mut shown);
        if let Some(error) = &self.pins.error {
            ui.label(RichText::new(error).color(colors.warning));
        }
        if shown.is_empty() {
            self.show_empty_list(ui, alone);
            return;
        }
        let chosen = sidebar::conversations(
            ui,
            &shown,
            self.selected.as_ref(),
            &Zoned::now(),
            &self.typing,
            &self.pins,
            &mut self.images,
        );
        match chosen {
            Some((id, RowAction::Open)) => self.open_conversation(ui.ctx(), id),
            Some((id, RowAction::Pin(pinned))) => {
                self.pins.set(&id, pinned);
                ui.ctx().request_repaint();
            }
            Some((id, RowAction::MarkRead)) => self.mark_read(ui.ctx(), &id),
            Some((id, RowAction::MarkUnread)) if self.backend.mark_unread(&id).is_ok() => {
                self.show_unread(ui.ctx(), &id, 1);
            }
            _ => {}
        }
    }

    /// What the list says when it has no row to show; `alone` when there is no
    /// pane beside it to say the rest.
    fn show_empty_list(&mut self, ui: &mut Ui, alone: bool) {
        if self.is_backend_down() {
            if alone {
                empty::backend_down(ui, self.own_backend);
            }
            return;
        }
        let (icon, title, hint) = if self.query.is_empty() && self.profiles.is_filtering() {
            (
                icons::CHAT,
                "No conversations in this profile",
                "Choose All, or add chats to the profile.",
            )
        } else if !self.conversations.conversations().is_empty() {
            (icons::SEARCH, "No conversations match", "Try another name.")
        } else if self.connection == ConnectionState::Connecting {
            (
                icons::CHAT,
                "Loading conversations…",
                "UniChat is asking the backend for them.",
            )
        } else {
            (
                icons::CHAT,
                "No conversations yet",
                "They appear here as they reach the backend.",
            )
        };
        empty::state(ui, icon, title, hint, |_| {});
    }

    /// Nothing was loaded, and the backend does not answer.
    fn is_backend_down(&self) -> bool {
        self.connection == ConnectionState::Disconnected
            && self.conversations.conversations().is_empty()
    }

    /// The conversation on screen, or to be.
    fn open_one(&self) -> Option<&Conversation> {
        self.selected.as_ref().and_then(|id| self.conversation(id))
    }

    fn close_conversation(&mut self) {
        self.selected = None;
        self.open = None;
    }

    fn open_conversation(&mut self, ctx: &Context, id: ConversationId) {
        self.in_settings = false;
        self.connect.close(ctx, &*self.backend);
        // Choosing it reads it, a mark included.
        if self.conversation(&id).is_some_and(|c| c.unread_count > 0) {
            self.mark_read(ctx, &id);
        }
        if self.selected.as_ref() != Some(&id) {
            self.openings += 1;
            self.open = Some(TimelineView::new(id.clone(), self.openings));
            self.selected = Some(id);
        }
    }

    fn show_conversation(&mut self, ui: &mut Ui, narrow: bool) {
        let mut back = false;
        let selected = self
            .conversations
            .conversations()
            .iter()
            .find(|conversation| Some(&conversation.id) == self.selected.as_ref());
        match selected {
            Some(conversation) => {
                let typers = self.typing.get(&conversation.id);
                let writing = typers.and_then(|names| typing::line(names, &conversation.name));
                let face = sidebar::face(&mut self.images, conversation);
                back = header::bar(ui, "header", if narrow { 8 } else { 16 }, |ui| {
                    let writing = writing.as_deref();
                    header::show(ui, conversation, face.as_ref(), writing, narrow)
                });
                if let Some(view) = &self.open {
                    let answering = self.composer.answering(&conversation.id);
                    let mut loaded = view.timeline.messages();
                    if let Some(message) = loaded.find(|m| Some(&m.id) == answering) {
                        self.composer.refresh(message);
                    }
                    self.composer.keep_reply_on_escape(
                        view.is_picking()
                            || self.profiles.is_editing()
                            || self.preview.is_open()
                            || self.video.is_open()
                            || self.forwarding.is_open(),
                    );
                }
                // The latest is not known while the newest ones are not kept.
                let last = self
                    .open
                    .as_ref()
                    .filter(|view| view.timeline.is_at_latest())
                    .and_then(|view| {
                        let now = crate::time::now();
                        let messages = view.timeline.messages();
                        let own = messages.filter(|m| m.can_edit(conversation.network, now));
                        own.last()
                    });
                let bottom = ui.max_rect().bottom();
                let composer = Panel::bottom("composer")
                    .frame(Frame::new().inner_margin(Margin {
                        left: 12,
                        right: 12,
                        top: 8,
                        bottom: 12,
                    }))
                    .show_separator_line(false)
                    .show(ui, |ui| {
                        self.composer
                            .show(ui, &conversation.id, &conversation.members, last)
                    });
                // A panel takes a frame to learn its height; do not show one
                // where it hangs off the window or stops short of its end.
                if (composer.response.rect.bottom() - bottom).abs() > 0.5 {
                    ui.ctx().request_discard("the composer changed its height");
                }
                let outgoing = composer.inner;
                if let Some(view) = &mut self.open {
                    if let Some(Outgoing {
                        body,
                        mentions,
                        reply_to,
                        edit,
                        files,
                    }) = outgoing
                    {
                        // An edit changes a message where it is.
                        if edit.is_none() {
                            view.go_to_latest();
                        }
                        let backend = &self.backend;
                        self.writing.stop(|id, typing| {
                            let _ = backend.set_typing(id, typing);
                        });
                        let uploads = files.iter().enumerate().map(|(index, path)| {
                            // The text and what it answers go with the first.
                            let first = index == 0;
                            Upload {
                                path: path.clone(),
                                caption: if first { body.clone() } else { String::new() },
                                mentions: if first { mentions.clone() } else { Vec::new() },
                                reply_to: reply_to.clone().filter(|_| first),
                            }
                        });
                        let uploads: Vec<_> = uploads.collect();
                        let id = &conversation.id;
                        let attach = &mut self.composer.files;
                        // All listed before any is refused: a pasted picture
                        // that is listed nowhere is deleted.
                        for upload in &uploads {
                            attach.sending(id.clone(), upload.clone());
                        }
                        for upload in uploads {
                            if let Err(error) = self.backend.send_file(id, &upload) {
                                attach.failed(id.clone(), upload, error);
                            }
                            ui.ctx().request_repaint();
                        }
                        if let Some(message) = edit {
                            let sent = self.backend.edit_text(
                                &conversation.id,
                                &message,
                                &body,
                                &mentions,
                            );
                            if let Err(error) = sent {
                                let id = conversation.id.clone();
                                self.composer
                                    .edit_failed(id, message, body, mentions, error);
                            }
                            ui.ctx().request_repaint();
                        } else if files.is_empty() {
                            let sent = self.backend.send_text(
                                &conversation.id,
                                &body,
                                &mentions,
                                reply_to.as_ref(),
                            );
                            if let Err(error) = sent {
                                self.composer.failed(
                                    conversation.id.clone(),
                                    body,
                                    mentions,
                                    reply_to,
                                    error,
                                );
                                ui.ctx().request_repaint();
                            }
                        }
                    }
                    // The scroll bar takes the rest of the right margin.
                    let history = Frame::new().inner_margin(Margin {
                        left: 20,
                        right: 10,
                        top: 8,
                        bottom: 0,
                    });
                    CentralPanel::default().frame(history).show(ui, |ui| {
                        view.show_pins(ui, &conversation.pinned);
                        view.show(
                            ui,
                            conversation,
                            writing.is_some(),
                            &mut Media {
                                images: &mut self.images,
                                files: &self.files,
                                saves: &self.saves,
                                player: &self.player,
                            },
                        );
                    });
                    match view.take_request() {
                        Some(Request::Reply(message)) => {
                            self.composer.reply_to(*message);
                            ui.ctx().request_repaint();
                        }
                        Some(Request::Forward(message)) => {
                            self.forwarding.ask(message);
                            ui.ctx().request_repaint();
                        }
                        Some(Request::Edit(message)) => {
                            self.composer.edit(*message);
                            ui.ctx().request_repaint();
                        }
                        Some(Request::React(message, emoji)) => {
                            if let Err(error) = react(&*self.backend, &message, emoji) {
                                self.composer
                                    .reaction_failed(conversation.id.clone(), error);
                                ui.ctx().request_repaint();
                            }
                        }
                        None => {}
                    }
                }
            }
            None if self.is_backend_down() => empty::backend_down(ui, self.own_backend),
            None => empty::state(
                ui,
                icons::CHAT,
                "Select a conversation",
                "Choose one from the list to read and answer it.",
                |_| {},
            ),
        }
        if back {
            self.close_conversation();
            ui.ctx().request_repaint();
        }
    }
}

/// The search over the conversation list.
fn search_id() -> Id {
    Id::unique("search")
}

/// What to warn of; nothing while the backend answers.
fn connection_warning(connection: ConnectionState) -> Option<&'static str> {
    match connection {
        ConnectionState::Connecting => Some("Connecting…"),
        ConnectionState::Connected => None,
        ConnectionState::Disconnected => Some("Can't reach the backend. Retrying…"),
        ConnectionState::SignedOut => Some("Signed out"),
    }
}

/// An outlined warning across the sidebar.
fn show_banner(ui: &mut Ui, text: &str) {
    let colors = theme::colors(ui.visuals());
    Frame::new()
        .stroke(Stroke::new(1.0, colors.warning))
        .corner_radius(theme::CONTROL_RADIUS)
        .inner_margin(Margin::symmetric(11, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (area, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                icons::paint(ui.painter(), area, icons::PLUG, colors.warning);
                let text = RichText::new(text).font(theme::regular(13.0));
                ui.add(Label::new(text.color(colors.warning)).wrap());
            });
        });
}

/// Reacts as the networks do: choosing one's own reaction takes it back, and
/// choosing another replaces it.
fn react(
    backend: &dyn MessagingBackend,
    message: &Message,
    emoji: &str,
) -> Result<(), BackendError> {
    let id = &message.conversation_id;
    let own = || message.reactions.iter().filter(|r| r.outgoing);
    let same = own().any(|r| r.emoji == emoji);
    for reaction in own().filter(|r| !same || r.emoji == emoji) {
        for event in &reaction.ids {
            backend.unreact(id, event)?;
        }
    }
    if same {
        Ok(())
    } else {
        backend.react(id, &message.id, emoji)
    }
}

/// Applies `change` to what is about to be announced.
fn amend(arrived: &mut Vec<Message>, conversation: &ConversationId, change: &Change) {
    let target = |m: &Message| m.conversation_id == *conversation && m.id == change.target;
    match &change.kind {
        ChangeKind::Removal => arrived.retain(|m| !target(m)),
        ChangeKind::Edit {
            body,
            spans,
            location,
            ..
        } => {
            let own = arrived
                .iter_mut()
                .find(|m| target(m) && m.sender == change.sender);
            if let Some(message) = own {
                message.body.clone_from(body);
                message.spans.clone_from(spans);
                if location.is_some() {
                    message.location.clone_from(location);
                }
            }
        }
        ChangeKind::Reaction { .. } | ChangeKind::Refusal => {}
    }
}

impl Drop for UniChatApp {
    fn drop(&mut self) {
        self.backend.stop();
    }
}

#[cfg(test)]
pub(crate) mod tests;
