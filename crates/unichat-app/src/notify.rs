//! Desktop notifications, through the freedesktop service, and their sounds.

use std::{
    collections::VecDeque,
    path::PathBuf,
    process::Command,
    sync::{
        Mutex, MutexGuard, OnceLock, PoisonError,
        mpsc::{self, Receiver, Sender},
    },
    thread,
};

use eframe::egui::Context;
use fastframe_notifications::{App, Client, Event, Handle, Notification as Native, Sound as Os};
use tempfile::TempDir;
use unichat_core::{ConversationId, Cue, MessageId, Notification};

/// What is heard with a notification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sound {
    /// UniChat's own sound for `Cue`.
    Bundled(Cue),
    /// The desktop theme's message sound.
    System,
}

/// A notification to show.
pub(crate) struct Alert {
    pub(crate) notification: Notification,
    pub(crate) sound: Option<Sound>,
    /// The chat's picture, when it is on disk.
    pub(crate) picture: Option<PathBuf>,
}

/// A notification the owner clicked.
#[derive(Clone)]
pub(crate) struct Click {
    pub(crate) conversation: ConversationId,
    pub(crate) message: MessageId,
}

pub(crate) trait Notifier: Send + Sync {
    fn notify(&self, alert: &Alert);

    /// Takes a chat's notification off the desktop.
    fn withdraw(&self, _: &ConversationId) {}

    /// Plays a sound for the owner to hear it.
    fn preview(&self, _: Sound) {}

    /// What was clicked since the last call.
    fn clicks(&self) -> Vec<Click> {
        Vec::new()
    }
}

/// Notifies nobody: for tests, and until the window is given another.
pub(crate) struct Silent;

impl Notifier for Silent {
    fn notify(&self, _: &Alert) {}
}

/// The most notifications that can still be clicked or withdrawn. Each one
/// kept holds resources of the notification client.
const KEPT: usize = 32;

const MESSAGE: &[u8] = include_bytes!("../../../assets/sounds/message.wav");
const MENTION: &[u8] = include_bytes!("../../../assets/sounds/mention.wav");
/// The freedesktop sound theme, installed with most desktops.
const SYSTEM: &str = "/usr/share/sounds/freedesktop/stereo/message-new-instant.oga";

pub(crate) struct Desktop {
    ctx: Context,
    /// Started with the first notification; `None` without a service.
    client: OnceLock<Option<Client>>,
    /// The notifications on the desktop, oldest first.
    shown: Mutex<VecDeque<(ConversationId, Handle)>>,
    clicked: Sender<Click>,
    clicks: Mutex<Receiver<Click>>,
    /// Where the bundled sounds are written for the player.
    sounds: OnceLock<Option<TempDir>>,
}

impl Desktop {
    pub(crate) fn new(ctx: &Context) -> Self {
        let (clicked, clicks) = mpsc::channel();
        Self {
            ctx: ctx.clone(),
            client: OnceLock::new(),
            shown: Mutex::default(),
            clicked,
            clicks: Mutex::new(clicks),
            sounds: OnceLock::new(),
        }
    }

    fn shown(&self) -> MutexGuard<'_, VecDeque<(ConversationId, Handle)>> {
        self.shown.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn file(&self, sound: Sound) -> Option<PathBuf> {
        let Sound::Bundled(cue) = sound else {
            return Some(SYSTEM.into());
        };
        let directory = self.sounds.get_or_init(|| {
            let directory = tempfile::Builder::new().prefix("unichat-").tempdir().ok()?;
            for (name, bytes) in [("message.wav", MESSAGE), ("mention.wav", MENTION)] {
                std::fs::write(directory.path().join(name), bytes).ok()?;
            }
            Some(directory)
        });
        let name = match cue {
            Cue::Message => "message.wav",
            Cue::Mention => "mention.wav",
        };
        Some(directory.as_ref()?.path().join(name))
    }

    /// Plays `sound` here rather than asking the desktop to: KDE Plasma says
    /// nothing for a notification that replaces another.
    fn play(&self, sound: Sound) {
        let Some(file) = self.file(sound) else {
            return;
        };
        thread::spawn(move || {
            // PipeWire's player, or PulseAudio's where it is not installed. A
            // sound that cannot be played is not worth interrupting for.
            for player in ["pw-play", "paplay"] {
                let played = Command::new(player).arg(&file).status();
                if played.is_ok_and(|status| status.success()) {
                    break;
                }
            }
        });
    }
}

impl Notifier for Desktop {
    fn notify(&self, alert: &Alert) {
        if let Some(sound) = alert.sound {
            self.play(sound);
        }
        let client = self
            .client
            .get_or_init(|| Client::new(App::new("unichat", "UniChat")).ok());
        let Some(client) = client else {
            return;
        };
        let notification = &alert.notification;
        let id = notification.conversation_id.clone();
        let mut native = Native::new(&notification.title)
            .body(&notification.body)
            .category("im.received")
            .sound(Os::Silent)
            // One per conversation: the newest replaces the last.
            .key(id.as_str());
        if let Some(picture) = &alert.picture {
            native = native.image(picture);
        }
        let click = Click {
            conversation: id.clone(),
            message: notification.message_id.clone(),
        };
        let (clicked, ctx) = (self.clicked.clone(), self.ctx.clone());
        let handle = client.show_with(native, move |event| {
            // Fails only once the window is gone.
            if matches!(event, Event::Activated { .. }) && clicked.send(click.clone()).is_ok() {
                ctx.request_repaint();
            }
        });
        // One that cannot be shown is not worth interrupting for.
        if let Ok(handle) = handle {
            let mut shown = self.shown();
            shown.retain(|(shown, _)| *shown != id);
            if shown.len() == KEPT {
                // It stays on the desktop, only no longer followed.
                shown.pop_front();
            }
            shown.push_back((id, handle));
        }
    }

    fn withdraw(&self, conversation: &ConversationId) {
        self.shown().retain(|(id, handle)| {
            let gone = id == conversation;
            if gone {
                handle.close();
            }
            !gone
        });
    }

    fn preview(&self, sound: Sound) {
        self.play(sound);
    }

    fn clicks(&self) -> Vec<Click> {
        let clicks = self.clicks.lock().unwrap_or_else(PoisonError::into_inner);
        clicks.try_iter().collect()
    }
}
