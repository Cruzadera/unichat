//! The pictures of the open conversation: asked for when first seen, decoded
//! within limits away from the interface, and forgotten once off screen.

use std::{
    collections::HashMap,
    io::Cursor,
    sync::{
        Arc,
        mpsc::{self, Receiver, Sender},
    },
    thread,
};

use eframe::egui::{ColorImage, Context, TextureHandle, TextureOptions};
use image::{ImageReader, Limits, imageops::FilterType};
use unichat_core::AttachmentId;

/// The longest side a source may declare.
const MAX_SOURCE_SIDE: u32 = 16_384;
/// The most a decoder may allocate.
const MAX_DECODE_BYTES: u64 = 128 * 1024 * 1024;
/// The longest side of what is kept; a bubble never shows more.
const MAX_SIDE: u32 = 720;
/// Pixels kept for pictures that are off screen, in bytes.
const BUDGET: usize = 48 * 1024 * 1024;

/// What there is of a picture.
pub(crate) enum Picture<'a> {
    Loading,
    Ready(&'a TextureHandle),
    Failed,
}

enum State {
    Loading,
    Ready(TextureHandle),
    Failed,
}

struct Entry {
    state: State,
    /// The frame it was last on screen.
    seen: u64,
}

pub(crate) struct Images {
    entries: HashMap<AttachmentId, Entry>,
    frame: u64,
    wanted: Vec<AttachmentId>,
    budget: usize,
    decoded: Receiver<(AttachmentId, Option<ColorImage>)>,
    decoder: Sender<(AttachmentId, Option<ColorImage>)>,
}

impl Default for Images {
    fn default() -> Self {
        let (decoder, decoded) = mpsc::channel();
        Self {
            entries: HashMap::new(),
            frame: 0,
            wanted: Vec::new(),
            budget: BUDGET,
            decoded,
            decoder,
        }
    }
}

impl Images {
    /// The picture of an attachment that is on screen now.
    pub(crate) fn see(&mut self, id: &AttachmentId) -> Picture<'_> {
        let frame = self.frame;
        let wanted = &mut self.wanted;
        let entry = self.entries.entry(id.clone()).or_insert_with(|| {
            wanted.push(id.clone());
            Entry {
                state: State::Loading,
                seen: frame,
            }
        });
        entry.seen = frame;
        match &entry.state {
            State::Loading => Picture::Loading,
            State::Ready(texture) => Picture::Ready(texture),
            State::Failed => Picture::Failed,
        }
    }

    /// The pictures first seen since the last call, to be asked for.
    pub(crate) fn take_wanted(&mut self) -> Vec<AttachmentId> {
        std::mem::take(&mut self.wanted)
    }

    /// Drops what was first seen in a frame that is going to be drawn again
    /// somewhere else.
    pub(crate) fn discard_wanted(&mut self) {
        for id in self.wanted.drain(..) {
            self.entries.remove(&id);
        }
    }

    /// Decodes the bytes of a picture that is still wanted.
    pub(crate) fn loaded(&mut self, ctx: &Context, id: &AttachmentId, bytes: Arc<[u8]>) {
        if !self.entries.contains_key(id) {
            return;
        }
        let (id, sender, ctx) = (id.clone(), self.decoder.clone(), ctx.clone());
        thread::spawn(move || {
            if sender.send((id, decode(&bytes))).is_ok() {
                ctx.request_repaint();
            }
        });
    }

    pub(crate) fn failed(&mut self, id: &AttachmentId) {
        if let Some(entry) = self.entries.get_mut(id) {
            entry.state = State::Failed;
        }
    }

    /// Takes what was decoded; call it before drawing.
    pub(crate) fn begin_frame(&mut self, ctx: &Context) {
        self.frame += 1;
        for (id, picture) in self.decoded.try_iter() {
            if let Some(entry) = self.entries.get_mut(&id) {
                entry.state = match picture {
                    Some(picture) => {
                        State::Ready(ctx.load_texture(id.as_str(), picture, TextureOptions::LINEAR))
                    }
                    None => State::Failed,
                };
            }
        }
    }

    /// Frees the pictures seen longest ago while those off screen hold more
    /// than the budget; call it after drawing.
    pub(crate) fn evict(&mut self) {
        let mut hidden: Vec<(u64, AttachmentId, usize)> = self
            .entries
            .iter()
            .filter(|(_, entry)| entry.seen < self.frame)
            .filter_map(|(id, entry)| match &entry.state {
                State::Ready(texture) => Some((entry.seen, id.clone(), texture.byte_size())),
                State::Loading | State::Failed => None,
            })
            .collect();
        let mut held: usize = hidden.iter().map(|(_, _, bytes)| bytes).sum();
        hidden.sort_by_key(|(seen, _, _)| *seen);
        for (_, id, bytes) in hidden {
            if held <= self.budget {
                break;
            }
            self.entries.remove(&id);
            held -= bytes;
        }
    }
}

/// `None` for what is not a picture, or is past the limits.
fn decode(bytes: &[u8]) -> Option<ColorImage> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SOURCE_SIDE);
    limits.max_image_height = Some(MAX_SOURCE_SIDE);
    limits.max_alloc = Some(MAX_DECODE_BYTES);
    reader.limits(limits);
    let mut picture = reader.decode().ok()?;
    if picture.width().max(picture.height()) > MAX_SIDE {
        picture = picture.resize(MAX_SIDE, MAX_SIDE, FilterType::Triangle);
    }
    let picture = picture.to_rgba8();
    let size = [picture.width() as usize, picture.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, picture.as_raw()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = Cursor::new(Vec::new());
        image::RgbaImage::new(width, height)
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        bytes.into_inner()
    }

    fn id(n: u32) -> AttachmentId {
        AttachmentId::new(format!("mxc://synthetic.test/{n}"))
    }

    fn settle(images: &mut Images, ctx: &Context, n: u32) {
        let started = Instant::now();
        loop {
            images.begin_frame(ctx);
            if !matches!(images.see(&id(n)), Picture::Loading) {
                return;
            }
            assert!(started.elapsed() < Duration::from_secs(20));
            thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn a_large_picture_is_scaled_down_and_a_bomb_refused() {
        let picture = decode(&png(2_000, 1_000)).unwrap();
        assert_eq!(picture.resolution(), [720, 360]);
        assert!(decode(&png(MAX_SOURCE_SIDE + 1, 1)).is_none());
        assert!(decode(b"not a picture").is_none());
    }

    #[test]
    fn a_picture_is_asked_for_once_and_only_when_seen() {
        let mut images = Images::default();
        assert!(images.take_wanted().is_empty());
        images.see(&id(1));
        images.see(&id(1));
        assert_eq!(images.take_wanted(), [id(1)]);
        images.see(&id(1));
        assert!(images.take_wanted().is_empty());
    }

    #[test]
    fn pictures_off_screen_are_freed_past_the_budget_and_asked_for_again() {
        let ctx = Context::default();
        let mut images = Images {
            budget: 100 * 100 * 4,
            ..Images::default()
        };
        for n in 1..=3 {
            images.begin_frame(&ctx);
            images.see(&id(n));
            images.loaded(&ctx, &id(n), png(100, 100).into());
            settle(&mut images, &ctx, n);
            images.evict();
        }
        images.take_wanted();
        // The second fits the budget off screen; the first does not.
        for n in [2, 1] {
            images.see(&id(n));
        }
        assert_eq!(images.take_wanted(), [id(1)]);
    }
}
