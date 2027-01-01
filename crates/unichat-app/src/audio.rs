//! The audio that plays in its message: one at a time, downloaded when asked
//! for and kept in memory only while it is the one.

pub(crate) mod card;

use std::{
    collections::HashSet,
    sync::{
        Arc,
        mpsc::{Receiver, Sender, channel},
    },
    thread,
    time::Duration,
};

use eframe::egui::Context;
use unichat_audio::{Audio, DecodeError, Output, Playback, Speed, State, System};
use unichat_core::{Attachment, AttachmentId, AttachmentKind, ConversationId, Message, MessageId};

/// How often the progress of what plays is drawn.
const TICK: Duration = Duration::from_millis(100);

/// Whether an attachment is played here.
pub(crate) const fn is_audio(kind: AttachmentKind) -> bool {
    matches!(kind, AttachmentKind::Audio | AttachmentKind::Voice(_))
}

/// What is asked of a player in a message.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Ask {
    /// Play, or pause what is playing.
    Toggle,
    /// Go to this part of the whole, from 0 to 1.
    Seek(f32),
    /// The next playback speed.
    Speed,
}

/// Where an attachment stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Status {
    Idle,
    /// Being downloaded or read.
    Loading,
    Ready {
        playing: bool,
        position: Duration,
        duration: Duration,
    },
    /// It could not be downloaded, read or heard.
    Failed,
}

enum Stage {
    /// `from` is the part of the whole to start at.
    Fetching {
        from: f32,
    },
    Decoding {
        from: f32,
    },
    Ready {
        audio: Arc<Audio>,
        /// Where it is while not playing.
        at: Duration,
        playback: Option<Playback>,
    },
}

struct Track {
    /// Tells the answer of this reading from that of an earlier one.
    turn: u64,
    attachment: AttachmentId,
    conversation: ConversationId,
    message: MessageId,
    stage: Stage,
}

type Decoded = (u64, Result<Audio, DecodeError>);

pub(crate) struct Player {
    pub(crate) output: Arc<dyn Output>,
    speed: Speed,
    /// The one audio there is; another one takes its place.
    track: Option<Track>,
    failed: HashSet<AttachmentId>,
    turns: u64,
    decoded: Receiver<Decoded>,
    reporter: Sender<Decoded>,
}

impl Default for Player {
    fn default() -> Self {
        let (reporter, decoded) = channel();
        Self {
            output: Arc::new(System::default()),
            speed: Speed::default(),
            track: None,
            failed: HashSet::new(),
            turns: 0,
            decoded,
            reporter,
        }
    }
}

fn play(
    output: &Arc<dyn Output>,
    ctx: &Context,
    audio: &Arc<Audio>,
    from: Duration,
    speed: Speed,
) -> Playback {
    let ctx = ctx.clone();
    Playback::start(output.clone(), audio.clone(), from, speed, move || {
        ctx.request_repaint();
    })
}

impl Player {
    pub(crate) fn speed(&self) -> Speed {
        self.speed
    }

    pub(crate) fn status(&self, id: &AttachmentId) -> Status {
        let Some(track) = self.track.as_ref().filter(|t| t.attachment == *id) else {
            return match self.failed.contains(id) {
                true => Status::Failed,
                false => Status::Idle,
            };
        };
        match &track.stage {
            Stage::Fetching { .. } | Stage::Decoding { .. } => Status::Loading,
            Stage::Ready {
                audio,
                at,
                playback,
            } => Status::Ready {
                playing: playback.is_some(),
                position: playback.as_ref().map_or(*at, Playback::position),
                duration: audio.duration(),
            },
        }
    }

    /// Does what a player of `message` asks; `true` when its bytes have to be
    /// downloaded first.
    pub(crate) fn ask(
        &mut self,
        ctx: &Context,
        message: &Message,
        attachment: &Attachment,
        ask: Ask,
    ) -> bool {
        if ask == Ask::Speed {
            self.change_speed(ctx);
            return false;
        }
        let id = &attachment.id;
        let (output, speed) = (&self.output, self.speed);
        if let Some(track) = self.track.as_mut().filter(|t| t.attachment == *id) {
            match (&mut track.stage, ask) {
                (Stage::Fetching { from } | Stage::Decoding { from }, Ask::Seek(part)) => {
                    *from = part
                }
                (
                    Stage::Ready {
                        audio,
                        at,
                        playback,
                    },
                    Ask::Toggle,
                ) => match playback.take() {
                    Some(playing) => *at = playing.position(),
                    None => {
                        // Dragged to the end: from the start, not silence.
                        if *at >= audio.duration() {
                            *at = Duration::ZERO;
                        }
                        *playback = Some(play(output, ctx, audio, *at, speed));
                    }
                },
                (
                    Stage::Ready {
                        audio,
                        at,
                        playback,
                    },
                    Ask::Seek(part),
                ) => {
                    *at = audio.duration().mul_f32(part.clamp(0.0, 1.0));
                    if playback.take().is_some() {
                        *playback = Some(play(output, ctx, audio, *at, speed));
                    }
                }
                _ => {}
            }
            return false;
        }
        let from = match ask {
            Ask::Seek(part) => part,
            _ => 0.0,
        };
        self.failed.remove(id);
        self.turns += 1;
        // What was playing falls silent as it is dropped.
        self.track = Some(Track {
            turn: self.turns,
            attachment: id.clone(),
            conversation: message.conversation_id.clone(),
            message: message.id.clone(),
            stage: Stage::Fetching { from },
        });
        true
    }

    fn change_speed(&mut self, ctx: &Context) {
        self.speed = self.speed.next();
        if let Some(Track {
            stage: Stage::Ready {
                audio, playback, ..
            },
            ..
        }) = &mut self.track
            && let Some(playing) = playback.take()
        {
            let at = playing.position();
            drop(playing);
            *playback = Some(play(&self.output, ctx, audio, at, self.speed));
        }
    }

    /// Reads what was downloaded; bytes of anything else are not for here.
    pub(crate) fn loaded(&mut self, ctx: &Context, id: &AttachmentId, bytes: &Arc<[u8]>) {
        let Some(track) = self.track.as_mut().filter(|t| t.attachment == *id) else {
            return;
        };
        let Stage::Fetching { from } = track.stage else {
            return;
        };
        track.stage = Stage::Decoding { from };
        let (turn, reporter) = (track.turn, self.reporter.clone());
        let (bytes, ctx) = (bytes.clone(), ctx.clone());
        thread::spawn(move || {
            if reporter.send((turn, unichat_audio::decode(&bytes))).is_ok() {
                ctx.request_repaint();
            }
        });
    }

    /// The bytes could not be brought.
    pub(crate) fn failed(&mut self, id: &AttachmentId) {
        if let Some(track) = &self.track
            && track.attachment == *id
            && matches!(track.stage, Stage::Fetching { .. })
        {
            self.give_up();
        }
    }

    fn give_up(&mut self) {
        if let Some(track) = self.track.take() {
            self.failed.insert(track.attachment);
        }
    }

    /// Takes in what was read and what ended; call it before drawing.
    pub(crate) fn begin_frame(&mut self, ctx: &Context) {
        while let Ok((turn, result)) = self.decoded.try_recv() {
            let Some(track) = self.track.as_mut().filter(|t| t.turn == turn) else {
                continue;
            };
            let Stage::Decoding { from } = track.stage else {
                continue;
            };
            let Ok(audio) = result else {
                self.give_up();
                continue;
            };
            let audio = Arc::new(audio);
            let at = audio.duration().mul_f32(from.clamp(0.0, 1.0));
            track.stage = Stage::Ready {
                playback: Some(play(&self.output, ctx, &audio, at, self.speed)),
                audio,
                at,
            };
        }
        let Some(Track {
            stage: Stage::Ready { at, playback, .. },
            ..
        }) = &mut self.track
        else {
            return;
        };
        match playback.as_ref().map(Playback::state) {
            Some(State::Playing) => ctx.request_repaint_after(TICK),
            // Back to the start, to be heard again.
            Some(State::Ended) => {
                *at = Duration::ZERO;
                *playback = None;
            }
            Some(State::Failed) => self.give_up(),
            None => {}
        }
    }

    /// The conversation of the audio there is.
    pub(crate) fn conversation(&self) -> Option<&ConversationId> {
        self.track.as_ref().map(|track| &track.conversation)
    }

    /// Silences a deleted message.
    pub(crate) fn forget(&mut self, conversation: &ConversationId, message: &MessageId) {
        if self
            .track
            .as_ref()
            .is_some_and(|t| t.conversation == *conversation && t.message == *message)
        {
            self.stop();
        }
    }

    pub(crate) fn stop(&mut self) {
        self.track = None;
    }
}
