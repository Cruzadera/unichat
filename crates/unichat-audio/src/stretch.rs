//! Faster speech at the same pitch: short pieces of the original are taken
//! further apart than they are laid down, each where it best continues the
//! one before.

use std::sync::Arc;

use crate::Audio;

pub(crate) struct Stretch {
    audio: Arc<Audio>,
    speed: f64,
    /// The frame the next piece would be taken at if nothing were adjusted.
    at: f64,
    /// What followed the last piece in the original: the next one is blended
    /// with it.
    tail: Vec<i16>,
}

impl Stretch {
    /// Reads `audio` from the frame `from`, `speed` times as fast.
    pub(crate) fn new(audio: Arc<Audio>, from: usize, speed: f64) -> Self {
        Self {
            audio,
            speed,
            at: from as f64,
            tail: Vec::new(),
        }
    }

    /// Puts the next piece in `block`; `false` once there is no more.
    pub(crate) fn next(&mut self, block: &mut Vec<i16>) -> bool {
        block.clear();
        let frames = self.audio.frames();
        let channels = usize::from(self.audio.channels());
        let rate = self.audio.rate() as usize;
        // 20 ms a piece, blended over 10, moved by up to 8 to fit.
        let (length, overlap, reach) = ((rate / 50).max(1), rate / 100, rate / 125);
        let base = self.at.round() as usize;
        if base >= frames {
            return false;
        }
        let samples = self.audio.samples();
        if self.speed == 1.0 {
            let end = (base + length).min(frames);
            block.extend_from_slice(&samples[base * channels..end * channels]);
            self.at = end as f64;
            return true;
        }
        let start = if self.tail.is_empty() {
            base
        } else {
            self.best(base.saturating_sub(reach), base + reach)
        };
        let sample = |frame: usize, channel: usize| {
            let at = frame * channels + channel;
            samples.get(at).copied().unwrap_or(0)
        };
        let blended = self.tail.len() / channels;
        for frame in 0..length {
            let weight = (frame as f32 + 0.5) / blended as f32;
            for channel in 0..channels {
                let new = sample(start + frame, channel);
                block.push(match self.tail.get(frame * channels + channel) {
                    Some(&old) => {
                        (f32::from(old) * (1.0 - weight) + f32::from(new) * weight) as i16
                    }
                    None => new,
                });
            }
        }
        let after = start + length;
        self.tail.clear();
        self.tail.extend(
            (after..after + overlap).flat_map(|f| (0..channels).map(move |c| sample(f, c))),
        );
        self.at += length as f64 * self.speed;
        true
    }

    /// The frame between `first` and `last` that sounds most like the tail.
    fn best(&self, first: usize, last: usize) -> usize {
        let channels = usize::from(self.audio.channels());
        let samples = self.audio.samples();
        let likeness = |start: usize| {
            let (mut shared, mut energy) = (0.0_f32, 1.0_f32);
            // Every other frame of the first channel says enough.
            let tail = self.tail.iter().step_by(2 * channels);
            let there = samples.iter().skip(start * channels).step_by(2 * channels);
            for (&old, &new) in tail.zip(there) {
                shared += f32::from(old) * f32::from(new);
                energy += f32::from(new) * f32::from(new);
            }
            shared / energy.sqrt()
        };
        let last = last.min(self.audio.frames().saturating_sub(1));
        (first..=last)
            .map(|start| (start, likeness(start)))
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map_or(last, |(start, _)| start)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::tests::pitch;

    fn tone(channels: u16) -> Arc<Audio> {
        let samples = (0..48_000 * 3)
            .flat_map(|n| {
                let turns = f64::from(n) * 440.0 / 48_000.0;
                let sample = ((turns * std::f64::consts::TAU).sin() * 12_000.0) as i16;
                std::iter::repeat_n(sample, usize::from(channels))
            })
            .collect();
        Arc::new(Audio::new(48_000, channels, samples))
    }

    fn whole(mut stretch: Stretch) -> Vec<i16> {
        let (mut all, mut block) = (Vec::new(), Vec::new());
        while stretch.next(&mut block) {
            all.extend_from_slice(&block);
        }
        all
    }

    #[test]
    fn at_normal_speed_the_samples_are_the_originals() {
        let audio = tone(2);
        let played = whole(Stretch::new(audio.clone(), 100, 1.0));
        assert_eq!(played, audio.samples()[200..]);
    }

    #[test]
    fn faster_takes_less_time_and_keeps_the_pitch() {
        for (speed, channels) in [(1.5, 1), (2.0, 1), (2.0, 2)] {
            let played = whole(Stretch::new(tone(channels), 48_000, speed));
            let played = Audio::new(48_000, channels, played);
            let seconds = played.duration().as_secs_f64();
            assert!(
                (seconds - 2.0 / speed).abs() < 0.05,
                "{speed}x: {seconds} s"
            );
            let pitch = pitch(&played);
            assert!((pitch - 440.0).abs() < 10.0, "{speed}x: {pitch} Hz");
        }
    }
}
