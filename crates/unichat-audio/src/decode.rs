//! From the bytes of a file, whatever it is called, to samples.

use std::{
    error::Error,
    fmt,
    io::Cursor,
    ops::RangeInclusive,
    panic::{self, AssertUnwindSafe},
    sync::OnceLock,
    time::Duration,
};

use symphonia::core::{
    codecs::{
        audio::{AudioDecoderOptions, well_known::CODEC_ID_VORBIS},
        registry::CodecRegistry,
    },
    errors::Error as Damage,
    formats::{FormatOptions, TrackType, probe::Hint},
    io::MediaSourceStream,
    meta::MetadataOptions,
};
use symphonia_adapter_libopus::OpusDecoder;

use crate::vorbis;

/// The most samples kept: an hour of one channel at 48 kHz, some 350 MB. A
/// few kilobytes of silence can claim any length.
const LIMIT: usize = 48_000 * 60 * 60;

/// The sample rates that sound comes in.
const RATES: RangeInclusive<u32> = 4_000..=192_000;

/// Samples ready to be played.
#[derive(Debug)]
pub struct Audio {
    rate: u32,
    channels: u16,
    /// Interleaved.
    samples: Vec<i16>,
}

impl Audio {
    /// `samples` are interleaved; a rate or a channel count of none is one.
    pub fn new(rate: u32, channels: u16, samples: Vec<i16>) -> Self {
        Self {
            rate: rate.max(1),
            channels: channels.max(1),
            samples,
        }
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    pub fn channels(&self) -> u16 {
        self.channels
    }

    pub fn samples(&self) -> &[i16] {
        &self.samples
    }

    /// The samples of one instant make a frame.
    pub(crate) fn frames(&self) -> usize {
        self.samples.len() / usize::from(self.channels)
    }

    pub fn duration(&self) -> Duration {
        Duration::from_secs_f64(self.frames() as f64 / f64::from(self.rate))
    }
}

/// Why a file cannot be played.
#[derive(Debug, PartialEq, Eq)]
pub enum DecodeError {
    /// Not audio of a kind known here, or damaged beyond use.
    Unreadable,
    /// More than is kept in memory.
    TooLong,
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Unreadable => "not audio that can be read",
            Self::TooLong => "too long to play",
        })
    }
}

impl Error for DecodeError {}

/// Reads the audio in `bytes`, which come from someone else.
pub fn decode(bytes: &[u8]) -> Result<Audio, DecodeError> {
    // A decoder that stumbles on a strange file must not take the thread's
    // answer with it.
    panic::catch_unwind(AssertUnwindSafe(|| read(bytes, LIMIT)))
        .unwrap_or(Err(DecodeError::Unreadable))
}

/// The file without the ID3v2 tags in front of it: nothing here needs them,
/// and they are not to be parsed.
fn untagged(mut bytes: &[u8]) -> &[u8] {
    while let [b'I', b'D', b'3', _, _, flags, a, b, c, d, ..] = *bytes {
        let size = [a, b, c, d]
            .iter()
            .fold(0, |size, &byte| (size << 7) | usize::from(byte & 0x7f));
        let footer = if flags & 0x10 == 0 { 0 } else { 10 };
        bytes = bytes.get(10 + size + footer..).unwrap_or_default();
    }
    bytes
}

/// Symphonia's decoders, and libopus for Opus.
fn codecs() -> &'static CodecRegistry {
    static CODECS: OnceLock<CodecRegistry> = OnceLock::new();
    CODECS.get_or_init(|| {
        let mut codecs = CodecRegistry::new();
        symphonia::default::register_enabled_codecs(&mut codecs);
        codecs.register_audio_decoder::<OpusDecoder>();
        codecs
    })
}

fn read(bytes: &[u8], limit: usize) -> Result<Audio, DecodeError> {
    let source = Box::new(Cursor::new(untagged(bytes).to_vec()));
    let mut format = symphonia::default::get_probe()
        .probe(
            &Hint::new(),
            MediaSourceStream::new(source, Default::default()),
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|_| DecodeError::Unreadable)?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or(DecodeError::Unreadable)?;
    let params = track.codec_params.as_ref().and_then(|p| p.audio());
    let params = params.ok_or(DecodeError::Unreadable)?;
    // Before anything is set aside for it.
    if params.codec == CODEC_ID_VORBIS && !params.extra_data.as_deref().is_some_and(vorbis::fits) {
        return Err(DecodeError::Unreadable);
    }
    let mut decoder = codecs()
        .make_audio_decoder(params, &AudioDecoderOptions::default())
        .map_err(|_| DecodeError::Unreadable)?;
    let id = track.id;
    let mut samples = Vec::new();
    let mut block: Vec<i16> = Vec::new();
    // The rate and the channels of the first piece that can be read.
    let mut shape = None;
    // Where the file stops making sense, what came before is still worth
    // hearing.
    while let Ok(Some(packet)) = format.next_packet() {
        if packet.track_id != id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(decoded) => decoded,
            Err(Damage::DecodeError(_) | Damage::IoError(_)) => continue,
            Err(_) => break,
        };
        let spec = decoded.spec();
        let (rate, channels) = (spec.rate(), spec.channels().count());
        // A file can claim any rate, and what plays it sizes its buffers by it.
        if !RATES.contains(&rate) || channels == 0 {
            return Err(DecodeError::Unreadable);
        }
        if *shape.get_or_insert((rate, channels)) != (rate, channels) {
            break;
        }
        decoded.copy_to_vec_interleaved(&mut block);
        if channels > 2 {
            // Folded into one, so that it can be played anywhere.
            samples.extend(block.chunks_exact(channels).map(|frame| {
                let sum: i32 = frame.iter().copied().map(i32::from).sum();
                (sum / channels as i32) as i16
            }));
        } else {
            samples.extend_from_slice(&block);
        }
        if samples.len() > limit {
            return Err(DecodeError::TooLong);
        }
    }
    let (rate, channels) = shape.ok_or(DecodeError::Unreadable)?;
    if samples.is_empty() {
        return Err(DecodeError::Unreadable);
    }
    let channels = if channels > 2 { 1 } else { channels as u16 };
    Ok(Audio::new(rate, channels, samples))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// How many times a second the first channel goes up through zero.
    pub(crate) fn pitch(audio: &Audio) -> f64 {
        let first: Vec<i16> = audio
            .samples()
            .iter()
            .step_by(usize::from(audio.channels()))
            .copied()
            .collect();
        let rises = first.windows(2).filter(|w| w[0] < 0 && w[1] >= 0).count();
        rises as f64 / audio.duration().as_secs_f64()
    }

    /// A second of a 440 Hz tone each.
    const TONES: [(&str, &[u8], u32, u16); 7] = [
        (
            "opus music",
            include_bytes!("../tests/fixtures/celt.ogg"),
            48_000,
            1,
        ),
        (
            "opus",
            include_bytes!("../tests/fixtures/voice.ogg"),
            48_000,
            1,
        ),
        (
            "vorbis",
            include_bytes!("../tests/fixtures/vorbis.ogg"),
            48_000,
            2,
        ),
        (
            "mp3",
            include_bytes!("../tests/fixtures/tone.mp3"),
            44_100,
            1,
        ),
        (
            "m4a",
            include_bytes!("../tests/fixtures/tone.m4a"),
            44_100,
            1,
        ),
        (
            "flac",
            include_bytes!("../tests/fixtures/tone.flac"),
            16_000,
            1,
        ),
        (
            "wav",
            include_bytes!("../tests/fixtures/tone.wav"),
            8_000,
            1,
        ),
    ];

    #[test]
    fn voice_notes_and_the_usual_audio_files_are_decoded() {
        for (name, bytes, rate, channels) in TONES {
            let audio = decode(bytes).unwrap_or_else(|error| panic!("{name}: {error}"));
            assert_eq!((audio.rate(), audio.channels()), (rate, channels), "{name}");
            let seconds = audio.duration().as_secs_f64();
            assert!((seconds - 1.0).abs() < 0.1, "{name}: {seconds} s");
            let pitch = pitch(&audio);
            assert!((pitch - 440.0).abs() < 15.0, "{name}: {pitch} Hz");
        }
    }

    const MP3: &[u8] = include_bytes!("../tests/fixtures/tone.mp3");

    fn syncsafe(n: usize) -> [u8; 4] {
        [21, 14, 7, 0].map(|shift| ((n >> shift) & 127) as u8)
    }

    /// `body` as an ID3v2.4 tag in front of the MP3 tone.
    fn tagged(body: &[u8]) -> Vec<u8> {
        [&b"ID3\x04\0\0"[..], &syncsafe(body.len()), body, MP3].concat()
    }

    fn frame(id: &[u8; 4], body: &[u8]) -> Vec<u8> {
        [&id[..], &syncsafe(body.len()), &[0, 0], body].concat()
    }

    #[test]
    fn chapters_nested_deep_in_a_tag_do_not_overflow_the_stack() {
        let mut tag = frame(b"TIT2", b"\0x");
        for _ in 0..3_000 {
            tag = frame(b"CHAP", &[&b"a\0"[..], &[0; 16], &tag].concat());
        }
        let file = tagged(&tag);
        // As small a stack as the app gives it. An abort would end the test run.
        let read = std::thread::spawn(move || decode(&file).map(|_| ()));
        assert_eq!(read.join().unwrap(), Ok(()));
    }

    #[test]
    fn a_large_cover_in_front_of_the_sound_is_skipped() {
        // Bytes that look like the start of MP3 sound are not it.
        let cover = [0xff, 0xfb, 0x90, 0x00].repeat(600_000);
        let audio = decode(&tagged(&frame(b"APIC", &cover))).unwrap();
        assert!((pitch(&audio) - 440.0).abs() < 15.0);
    }

    /// The tone with eight codebooks of 131072 entries added to its header:
    /// 7 KB that took more than 1 GB to get ready to decode.
    #[test]
    fn codebooks_that_would_take_all_the_memory_are_refused() {
        let file = include_bytes!("../tests/fixtures/books.ogg");
        assert_eq!(decode(file).unwrap_err(), DecodeError::Unreadable);
    }

    #[test]
    fn an_absurd_sample_rate_is_refused() {
        let wav: &[u8] = include_bytes!("../tests/fixtures/tone.wav");
        let at = wav.windows(4).position(|w| w == b"fmt ").unwrap() + 12;
        for rate in [0, 1, 400_000, u32::MAX] {
            let mut file = wav.to_vec();
            file[at..at + 4].copy_from_slice(&rate.to_le_bytes());
            assert_eq!(
                decode(&file).unwrap_err(),
                DecodeError::Unreadable,
                "{rate}"
            );
        }
    }

    #[test]
    fn more_than_is_kept_is_refused() {
        for (name, bytes, ..) in TONES {
            let refused = read(bytes, 1_000).unwrap_err();
            assert_eq!(refused, DecodeError::TooLong, "{name}");
        }
    }

    #[test]
    fn what_is_not_audio_is_refused() {
        for bytes in [&b""[..], b"%PDF-1.7 not audio", &[0; 4096], &[0xff; 4096]] {
            assert_eq!(decode(bytes).unwrap_err(), DecodeError::Unreadable);
        }
    }

    #[test]
    fn a_damaged_file_never_brings_the_program_down() {
        for (_, bytes, ..) in TONES {
            let mut seed = 0x2545_f491_u32;
            for round in 0..60 {
                let mut damaged = bytes[..bytes.len() - round * bytes.len() / 80].to_vec();
                for _ in 0..=round {
                    seed ^= seed << 13;
                    seed ^= seed >> 17;
                    seed ^= seed << 5;
                    let at = seed as usize % damaged.len();
                    damaged[at] ^= (seed >> 24) as u8 | 1;
                }
                // Either answer will do; a panic would not.
                let _ = decode(&damaged);
            }
        }
    }
}
