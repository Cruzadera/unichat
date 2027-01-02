//! One video from a position on, until it ends or is dropped: an ffmpeg for its
//! pictures and another for its sound, both paced by the same clock.

use std::{
    io::{self, BufRead, BufReader, Read},
    path::PathBuf,
    process::{Child, ChildStdout, Command, Stdio},
    sync::{
        Arc, Mutex, MutexGuard, OnceLock, PoisonError,
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc::{Receiver, SyncSender, TryRecvError, sync_channel},
    },
    thread,
    time::{Duration, Instant},
};

use unichat_audio::Output;

use crate::{Info, Programs, input, reading};

/// Pictures a second, whatever the video has.
const RATE: u32 = 30;
/// How long each picture is shown.
pub const FRAME: Duration = Duration::from_nanos(1_000_000_000 / RATE as u64);
/// The longest side of a picture; a larger video is scaled down.
const SIDE: usize = 1280;
/// Pictures read before they are due: little, as each is a few megabytes.
const WAITING: usize = 3;

const SAMPLE_RATE: u32 = 48_000;
const CHANNELS: u16 = 2;
/// 50 ms of sound, in bytes.
const BLOCK: usize = 9_600;
/// How much sound is handed over before it is due: little, so that the volume
/// is felt at once.
const AHEAD: Duration = Duration::from_millis(200);
/// How often it looks whether it is still wanted.
const TICK: Duration = Duration::from_millis(5);

/// A video that was probed.
#[derive(Clone, Debug)]
pub struct Source {
    pub programs: Programs,
    pub path: PathBuf,
    pub info: Info,
}

/// How loud it is, from 0 to 1. Its clones are the same control.
#[derive(Clone, Debug)]
pub struct Volume(Arc<AtomicU32>);

impl Default for Volume {
    fn default() -> Self {
        Self(Arc::new(AtomicU32::new(1.0_f32.to_bits())))
    }
}

impl Volume {
    pub fn set(&self, to: f32) {
        let to = to.clamp(0.0, 1.0);
        self.0.store(to.to_bits(), Ordering::Relaxed);
    }

    pub fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }
}

/// One picture, three bytes to a pixel: red, green and blue.
pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// No picture yet.
    Loading,
    Playing,
    /// It got to the end, or the one picture asked for was given.
    Ended,
    Failed,
}

enum Decoded {
    Picture(Frame),
    Failed,
}

#[derive(Default)]
struct Shared {
    stopped: AtomicBool,
    /// The programs started, to be killed when they are not wanted.
    children: Mutex<Vec<Child>>,
    /// When the first picture was there.
    started: OnceLock<Instant>,
    /// The sound could not be heard.
    silent: AtomicBool,
    sound_over: AtomicBool,
}

impl Shared {
    fn children(&self) -> MutexGuard<'_, Vec<Child>> {
        self.children.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn stopped(&self) -> bool {
        self.stopped.load(Ordering::Relaxed)
    }

    /// Starts a program that can be killed from outside, and gives its output.
    fn spawn(&self, mut command: Command) -> io::Result<(usize, ChildStdout)> {
        let mut children = self.children();
        if self.stopped() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        command.stdin(Stdio::null()).stdout(Stdio::piped());
        command.stderr(Stdio::null());
        let mut child = command.spawn()?;
        let output = child.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
        children.push(child);
        Ok((children.len() - 1, output))
    }

    /// Waits for one of them, without keeping others from killing it.
    fn succeeded(&self, child: usize) -> bool {
        loop {
            match self.children()[child].try_wait() {
                Ok(Some(status)) => return status.success(),
                Ok(None) => thread::sleep(TICK),
                Err(_) => return false,
            }
        }
    }

    /// Waits until `due` has gone by since `started`; `false` once it is not
    /// wanted any more.
    fn wait(&self, started: Instant, due: Duration) -> bool {
        while !self.stopped() && started.elapsed() < due {
            thread::sleep(TICK);
        }
        !self.stopped()
    }
}

/// Dropping it ends its programs.
pub struct Playback {
    shared: Arc<Shared>,
    pictures: Receiver<Decoded>,
    /// Read, and not due yet.
    next: Option<Frame>,
    /// How many have been shown.
    shown: u32,
    from: Duration,
    duration: Duration,
    /// `false` for the one picture of a position.
    moving: bool,
    state: State,
}

impl Playback {
    /// Plays `source` from `from` on. `wake` is called when the first picture
    /// is there and when there are no more.
    pub fn play(
        source: &Source,
        from: Duration,
        volume: Volume,
        output: Arc<dyn Output>,
        wake: impl Fn() + Send + 'static,
    ) -> Self {
        let playback = Self::start(source, from, true, wake);
        if !source.info.sound {
            playback.shared.sound_over.store(true, Ordering::Release);
            return playback;
        }
        let mut command = decoding(source, from);
        command.args(["-map", "0:a:0", "-vn", "-sn", "-dn"]);
        command.args(["-f", "s16le", "-ar"]);
        command.arg(SAMPLE_RATE.to_string());
        command.arg("-ac").arg(CHANNELS.to_string()).arg("pipe:1");
        let shared = playback.shared.clone();
        thread::spawn(move || {
            if sound(&shared, command, output.as_ref(), &volume).is_err() && !shared.stopped() {
                shared.silent.store(true, Ordering::Relaxed);
            }
            shared.sound_over.store(true, Ordering::Release);
        });
        playback
    }

    /// Reads the picture at `from` alone, to show where a paused video is.
    pub fn still(source: &Source, from: Duration, wake: impl Fn() + Send + 'static) -> Self {
        let playback = Self::start(source, from, false, wake);
        playback.shared.sound_over.store(true, Ordering::Release);
        playback
    }

    fn start(
        source: &Source,
        from: Duration,
        moving: bool,
        wake: impl Fn() + Send + 'static,
    ) -> Self {
        let mut command = decoding(source, from);
        command.args(["-map", "0:V:0", "-an", "-sn", "-dn"]);
        // Square pixels, no larger than `SIDE`, at a steady rate.
        command.arg("-vf").arg(format!(
            "scale=w='if(gt(sar,0),iw*sar,iw)':h=ih,\
             scale=w='min({SIDE},iw)':h='min({SIDE},ih)':force_original_aspect_ratio=decrease,\
             fps={RATE},format=rgb24"
        ));
        if !moving {
            command.args(["-frames:v", "1"]);
        }
        // Each picture says its size, which turning a video changes.
        command.args(["-f", "image2pipe", "-c:v", "ppm", "pipe:1"]);
        let shared = Arc::new(Shared::default());
        let (sender, pictures) = sync_channel(WAITING);
        let reader = shared.clone();
        thread::spawn(move || {
            read_pictures(&reader, command, &sender, from, &wake);
            drop(sender);
            wake();
        });
        Self {
            shared,
            pictures,
            next: None,
            shown: 0,
            from,
            duration: source.info.duration,
            moving,
            state: State::Loading,
        }
    }

    /// The picture to show now, when it is another than the last one given.
    pub fn poll(&mut self) -> Option<Frame> {
        if matches!(self.state, State::Ended | State::Failed) {
            return None;
        }
        let now = self.position();
        let mut newest = None;
        let mut over = false;
        loop {
            if self.next.is_none() {
                match self.pictures.try_recv() {
                    Ok(Decoded::Picture(picture)) => self.next = Some(picture),
                    Ok(Decoded::Failed) => {
                        self.state = State::Failed;
                        return None;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        over = true;
                        break;
                    }
                }
            }
            let due = self.from + FRAME * self.shown;
            if self.moving && due > now {
                break;
            }
            newest = self.next.take();
            self.shown += 1;
        }
        if newest.is_some() {
            self.state = State::Playing;
        }
        // The sound may go on after the last picture.
        if over && self.shared.sound_over.load(Ordering::Acquire) {
            self.state = State::Ended;
        }
        newest
    }

    pub fn state(&self) -> State {
        self.state
    }

    /// How far into the video it is.
    pub fn position(&self) -> Duration {
        if !self.moving {
            return self.from;
        }
        let known = !self.duration.is_zero();
        if self.state == State::Ended && known {
            return self.duration;
        }
        let gone = self
            .shared
            .started
            .get()
            .map_or(Duration::ZERO, Instant::elapsed);
        let position = self.from + gone;
        match known {
            true => position.min(self.duration),
            false => position,
        }
    }

    /// Whether its sound could not be heard.
    pub fn silent(&self) -> bool {
        self.shared.silent.load(Ordering::Relaxed)
    }
}

impl Drop for Playback {
    fn drop(&mut self) {
        let mut children = self.shared.children();
        self.shared.stopped.store(true, Ordering::Relaxed);
        for child in children.iter_mut() {
            // Their threads wait for them. One that ended is not there to kill.
            let _ = child.kill();
        }
    }
}

fn decoding(source: &Source, from: Duration) -> Command {
    let mut command = reading(&source.programs.ffmpeg);
    command.arg("-nostdin");
    command.arg("-ss").arg(format!("{:.3}", from.as_secs_f64()));
    command.arg("-i").arg(input(&source.path));
    command
}

fn read_pictures(
    shared: &Shared,
    command: Command,
    sender: &SyncSender<Decoded>,
    from: Duration,
    wake: &impl Fn(),
) {
    let Ok((child, output)) = shared.spawn(command) else {
        let _ = sender.send(Decoded::Failed);
        return;
    };
    let mut output = BufReader::new(output);
    let mut count = 0_u32;
    while let Ok(Some(picture)) = read_picture(&mut output) {
        shared.started.get_or_init(Instant::now);
        if sender.send(Decoded::Picture(picture)).is_err() {
            break;
        }
        if count == 0 {
            wake();
        }
        count += 1;
    }
    drop(output);
    let succeeded = shared.succeeded(child);
    if count > 0 {
        return;
    }
    // None at all: it could not be decoded, unless `from` is past the last one.
    if !succeeded || from.is_zero() {
        let _ = sender.send(Decoded::Failed);
    } else {
        shared.started.get_or_init(Instant::now);
    }
}

/// The next picture of a stream of PPM images; `None` at its end.
fn read_picture(input: &mut impl BufRead) -> io::Result<Option<Frame>> {
    let mut line = || -> io::Result<String> {
        let mut line = String::new();
        input.by_ref().take(32).read_line(&mut line)?;
        Ok(line)
    };
    let odd = || io::Error::from(io::ErrorKind::InvalidData);
    match line()?.as_str() {
        "" => return Ok(None),
        "P6\n" => {}
        _ => return Err(odd()),
    }
    let size = line()?;
    let mut sides = size.split_whitespace().map(str::parse::<usize>);
    let (Some(Ok(width)), Some(Ok(height))) = (sides.next(), sides.next()) else {
        return Err(odd());
    };
    let sides = 1..=SIDE;
    if !sides.contains(&width) || !sides.contains(&height) || line()? != "255\n" {
        return Err(odd());
    }
    let mut rgb = vec![0; width * height * 3];
    input.read_exact(&mut rgb)?;
    Ok(Some(Frame { width, height, rgb }))
}

fn sound(
    shared: &Shared,
    command: Command,
    output: &dyn Output,
    volume: &Volume,
) -> io::Result<()> {
    let (child, decoded) = shared.spawn(command)?;
    // Its output is closed by the end of this, so that it ends too.
    let heard = hear(shared, decoded, output, volume);
    let succeeded = shared.succeeded(child);
    heard?;
    match succeeded {
        true => Ok(()),
        false => Err(io::Error::other("the sound could not be decoded")),
    }
}

fn hear(
    shared: &Shared,
    mut decoded: impl Read,
    output: &dyn Output,
    volume: &Volume,
) -> io::Result<()> {
    // With the first picture.
    let started = loop {
        if shared.stopped() {
            return Ok(());
        }
        match shared.started.get() {
            Some(started) => break *started,
            None => thread::sleep(TICK),
        }
    };
    let mut stream = output.open(SAMPLE_RATE, CHANNELS)?;
    let mut block = Vec::with_capacity(BLOCK);
    let mut written = Duration::ZERO;
    loop {
        block.clear();
        decoded
            .by_ref()
            .take(BLOCK as u64)
            .read_to_end(&mut block)?;
        if block.is_empty() {
            break;
        }
        if !shared.wait(started, written.saturating_sub(AHEAD)) {
            return Ok(());
        }
        let gain = volume.get();
        let (pairs, _) = block.as_chunks::<2>();
        let samples: Vec<i16> = pairs
            .iter()
            .map(|&pair| (f32::from(i16::from_le_bytes(pair)) * gain) as i16)
            .collect();
        stream.write(&samples)?;
        let frames = samples.len() / usize::from(CHANNELS);
        written += Duration::from_secs_f64(frames as f64 / f64::from(SAMPLE_RATE));
    }
    // Still silenced by dropping it until the last of it has been heard.
    if !shared.wait(started, written) {
        return Ok(());
    }
    stream.finish()
}
