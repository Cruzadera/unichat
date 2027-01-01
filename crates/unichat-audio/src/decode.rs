//! From the bytes of a file, whatever it is called, to samples.

use std::{
    error::Error,
    fmt,
    io::Cursor,
    panic::{self, AssertUnwindSafe},
    time::Duration,
};

use opus_decoder::OpusDecoder;
use symphonia::core::{
    codecs::audio::{AudioCodecParameters, AudioDecoderOptions, well_known::CODEC_ID_OPUS},
    errors::Error as Damage,
    formats::{FormatOptions, FormatReader, TrackType, probe::Hint},
    io::MediaSourceStream,
    meta::MetadataOptions,
};

/// The most samples kept: an hour of one channel at 48 kHz, some 350 MB. A
/// few kilobytes of silence can claim any length.
const LIMIT: usize = 48_000 * 60 * 60;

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

fn read(bytes: &[u8], limit: usize) -> Result<Audio, DecodeError> {
    let source = Box::new(Cursor::new(bytes.to_vec()));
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
    let params = params.ok_or(DecodeError::Unreadable)?.clone();
    let (id, delay) = (track.id, track.delay.unwrap_or(0));
    let audio = if params.codec == CODEC_ID_OPUS {
        opus(format.as_mut(), id, delay as usize, &params, limit)?
    } else {
        other(format.as_mut(), id, &params, limit)?
    };
    if audio.frames() == 0 {
        return Err(DecodeError::Unreadable);
    }
    Ok(audio)
}

/// The next packet of the track; `None` at the end, or where the file stops
/// making sense: what came before is still worth hearing.
fn packet(format: &mut dyn FormatReader, id: u32) -> Option<symphonia::core::packet::Packet> {
    loop {
        match format.next_packet() {
            Ok(Some(packet)) if packet.track_id == id => return Some(packet),
            Ok(Some(_)) => {}
            Ok(None) | Err(_) => return None,
        }
    }
}

fn opus(
    format: &mut dyn FormatReader,
    id: u32,
    delay: usize,
    params: &AudioCodecParameters,
    limit: usize,
) -> Result<Audio, DecodeError> {
    const RATE: u32 = 48_000;
    /// The longest a packet can be, 120 ms.
    const LONGEST: usize = 5_760;
    let channels = params.channels.as_ref().map_or(1, |c| c.count());
    // Refuses what is neither mono nor stereo.
    let mut decoder = OpusDecoder::new(RATE, channels).map_err(|_| DecodeError::Unreadable)?;
    let mut block = vec![0; LONGEST * channels];
    let mut samples = Vec::new();
    // What the encoder put in front of the sound.
    let mut skip = delay;
    while let Some(packet) = packet(format, id) {
        let Ok(frames) = decoder.decode(&packet.data, &mut block, false) else {
            continue;
        };
        let end = frames.saturating_sub(packet.trim_end.get() as usize);
        let start = skip.min(end);
        skip -= start;
        samples.extend_from_slice(&block[start * channels..end * channels]);
        if samples.len() > limit {
            return Err(DecodeError::TooLong);
        }
    }
    Ok(Audio::new(RATE, channels as u16, samples))
}

fn other(
    format: &mut dyn FormatReader,
    id: u32,
    params: &AudioCodecParameters,
    limit: usize,
) -> Result<Audio, DecodeError> {
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(params, &AudioDecoderOptions::default())
        .map_err(|_| DecodeError::Unreadable)?;
    let mut samples = Vec::new();
    let mut block: Vec<i16> = Vec::new();
    // The rate and the channels of the first piece that can be read.
    let mut shape = None;
    while let Some(packet) = packet(format, id) {
        let decoded = match decoder.decode(&packet) {
            Ok(decoded) => decoded,
            Err(Damage::DecodeError(_) | Damage::IoError(_)) => continue,
            Err(_) => break,
        };
        let spec = decoded.spec();
        let (rate, channels) = (spec.rate(), spec.channels().count());
        if channels == 0 || *shape.get_or_insert((rate, channels)) != (rate, channels) {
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
    const TONES: [(&str, &[u8], u32, u16); 6] = [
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
