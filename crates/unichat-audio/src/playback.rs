//! One sound from a position on, until it ends or is dropped.

use std::{
    io,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use crate::{Audio, Output, stretch::Stretch};

/// How fast it is played.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Speed {
    #[default]
    Normal,
    Faster,
    Double,
}

impl Speed {
    pub fn factor(self) -> f64 {
        match self {
            Self::Normal => 1.0,
            Self::Faster => 1.5,
            Self::Double => 2.0,
        }
    }

    /// The one a single control goes to.
    pub fn next(self) -> Self {
        match self {
            Self::Normal => Self::Faster,
            Self::Faster => Self::Double,
            Self::Double => Self::Normal,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Playing,
    Ended,
    Failed,
}

/// How much is handed over before it is due: little, so that pausing is felt at
/// once.
const AHEAD: Duration = Duration::from_millis(200);

/// How often it looks whether it is still wanted.
const TICK: Duration = Duration::from_millis(10);

#[derive(Default)]
struct Shared {
    stopped: AtomicBool,
    progress: Mutex<Progress>,
}

struct Progress {
    /// When the first samples were handed over.
    started: Option<Instant>,
    state: State,
}

impl Default for Progress {
    fn default() -> Self {
        Self {
            started: None,
            state: State::Playing,
        }
    }
}

impl Shared {
    fn progress(&self) -> MutexGuard<'_, Progress> {
        self.progress.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn stopped(&self) -> bool {
        self.stopped.load(Ordering::Relaxed)
    }
}

/// Dropping it silences it.
pub struct Playback {
    from: Duration,
    speed: Speed,
    duration: Duration,
    shared: Arc<Shared>,
}

impl Playback {
    /// Plays `audio` from `from` on, calling `wake` when it ends by itself.
    pub fn start(
        output: Arc<dyn Output>,
        audio: Arc<Audio>,
        from: Duration,
        speed: Speed,
        wake: impl FnOnce() + Send + 'static,
    ) -> Self {
        let duration = audio.duration();
        let from = from.min(duration);
        let shared = Arc::new(Shared::default());
        let playing = shared.clone();
        thread::spawn(move || {
            let played = play(output.as_ref(), audio, from, speed, &playing);
            if !playing.stopped() {
                playing.progress().state = match played {
                    Ok(()) => State::Ended,
                    Err(_) => State::Failed,
                };
                wake();
            }
        });
        Self {
            from,
            speed,
            duration,
            shared,
        }
    }

    pub fn state(&self) -> State {
        self.shared.progress().state
    }

    /// How far into the audio what is heard is.
    pub fn position(&self) -> Duration {
        let progress = self.shared.progress();
        if progress.state == State::Ended {
            return self.duration;
        }
        let heard = progress.started.map_or(Duration::ZERO, |at| at.elapsed());
        (self.from + heard.mul_f64(self.speed.factor())).min(self.duration)
    }
}

impl Drop for Playback {
    fn drop(&mut self) {
        self.shared.stopped.store(true, Ordering::Relaxed);
    }
}

fn play(
    output: &dyn Output,
    audio: Arc<Audio>,
    from: Duration,
    speed: Speed,
    shared: &Shared,
) -> io::Result<()> {
    let (rate, channels) = (audio.rate(), audio.channels());
    let from = (from.as_secs_f64() * f64::from(rate)) as usize;
    let mut stream = output.open(rate, channels)?;
    let mut stretch = Stretch::new(audio, from, speed.factor());
    let mut block = Vec::new();
    let mut written = Duration::ZERO;
    let started = Instant::now();
    shared.progress().started = Some(started);
    // Waits until `due` has gone by; `false` once it is not wanted any more.
    let wait = |due: Duration| {
        while !shared.stopped() && started.elapsed() < due {
            thread::sleep(TICK);
        }
        !shared.stopped()
    };
    while stretch.next(&mut block) {
        if !wait(written.saturating_sub(AHEAD)) {
            return Ok(());
        }
        stream.write(&block)?;
        let frames = block.len() / usize::from(channels);
        written += Duration::from_secs_f64(frames as f64 / f64::from(rate));
    }
    // Still silenced by dropping it until the last of it has been heard.
    if !wait(written) {
        return Ok(());
    }
    stream.finish()
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use super::*;
    use crate::Stream;

    #[derive(Default)]
    struct Heard {
        samples: usize,
        closed: bool,
    }

    struct Fake {
        heard: Arc<Mutex<Heard>>,
        broken: bool,
    }

    struct FakeStream(Arc<Mutex<Heard>>, bool);

    impl Stream for FakeStream {
        fn write(&mut self, samples: &[i16]) -> io::Result<()> {
            self.0.lock().unwrap().samples += samples.len();
            Ok(())
        }

        fn finish(self: Box<Self>) -> io::Result<()> {
            match self.1 {
                true => Err(io::ErrorKind::BrokenPipe.into()),
                false => Ok(()),
            }
        }
    }

    impl Drop for FakeStream {
        fn drop(&mut self) {
            self.0.lock().unwrap().closed = true;
        }
    }

    impl Output for Fake {
        fn open(&self, _rate: u32, _channels: u16) -> io::Result<Box<dyn Stream>> {
            Ok(Box::new(FakeStream(self.heard.clone(), self.broken)))
        }
    }

    fn output(broken: bool) -> (Arc<Fake>, Arc<Mutex<Heard>>) {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let fake = Fake {
            heard: heard.clone(),
            broken,
        };
        (Arc::new(fake), heard)
    }

    fn silence(seconds: usize) -> Arc<Audio> {
        Arc::new(Audio::new(8_000, 1, vec![0; 8_000 * seconds]))
    }

    const SECOND: Duration = Duration::from_secs(1);

    fn until(mut done: impl FnMut() -> bool) {
        let started = Instant::now();
        while !done() {
            assert!(started.elapsed() < 20 * SECOND);
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn it_plays_from_the_position_at_the_speed_and_says_when_it_ends() {
        let (fake, heard) = output(false);
        let (woken, wakes) = channel();
        let playback = Playback::start(fake, silence(3), 2 * SECOND, Speed::Double, move || {
            woken.send(()).unwrap();
        });
        wakes.recv_timeout(20 * SECOND).unwrap();
        assert_eq!(playback.state(), State::Ended);
        assert_eq!(playback.position(), 3 * SECOND);
        let samples = heard.lock().unwrap().samples;
        assert!((3_800..=4_200).contains(&samples), "{samples}");
    }

    #[test]
    fn it_goes_at_the_pace_of_the_clock_and_dropping_it_silences_it() {
        let (fake, heard) = output(false);
        let playback = Playback::start(fake, silence(60), SECOND, Speed::Normal, || {});
        until(|| playback.position() > SECOND + Duration::from_millis(100));
        assert_eq!(playback.state(), State::Playing);
        assert!(playback.position() < 3 * SECOND);
        // Little more than what has been heard is on its way.
        assert!(heard.lock().unwrap().samples < 8_000 * 2);
        drop(playback);
        until(|| heard.lock().unwrap().closed);
    }

    #[test]
    fn an_output_that_fails_is_reported() {
        let (fake, _) = output(true);
        let playback = Playback::start(fake, silence(1), Duration::ZERO, Speed::Double, || {});
        until(|| playback.state() == State::Failed);
    }

    #[test]
    fn the_speed_control_goes_round() {
        let mut speed = Speed::default();
        for factor in [1.0, 1.5, 2.0, 1.0] {
            assert_eq!(speed.factor(), factor);
            speed = speed.next();
        }
    }
}
