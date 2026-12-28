//! The pictures of the open conversation: asked for when first seen, decoded
//! within limits away from the interface, and forgotten once off screen.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    io::Cursor,
    path::PathBuf,
    sync::{
        Arc,
        mpsc::{self, Receiver, Sender},
    },
    thread,
};

use eframe::egui::{ColorImage, Context, TextureHandle, TextureOptions};
use image::{ImageReader, Limits, imageops::FilterType};
use unichat_core::{AttachmentId, ConversationId, Message, MessageId};
use unichat_store::{Thumbnail, Thumbnails};

/// The largest download decoded as a picture.
pub(crate) const MAX_SOURCE_BYTES: usize = 20 * 1024 * 1024;
/// The most pixels a source may declare: resizing takes several bytes each.
const MAX_SOURCE_PIXELS: u64 = 40_000_000;
/// The longest side a source may declare.
const MAX_SOURCE_SIDE: u32 = 16_384;
/// The most a decoder may allocate.
const MAX_DECODE_BYTES: u64 = 128 * 1024 * 1024;
/// The longest side of what is kept; a bubble never shows more.
const MAX_SIDE: u32 = 720;
/// The same for a face in the list: twice its size, for dense screens.
const PORTRAIT_SIDE: u32 = 96;
/// Stands for the message of a picture that belongs to none.
const PORTRAIT: &str = "portrait";
/// Pixels kept for pictures that are off screen, in bytes.
const BUDGET: usize = 48 * 1024 * 1024;

/// What there is of a picture.
pub(crate) enum Picture<'a> {
    Loading,
    Ready(&'a TextureHandle),
    Failed,
}

/// Where the bytes of a picture come from.
enum Source {
    Downloaded(Arc<[u8]>),
    Cached,
}

/// What became of decoding.
enum Decoded {
    Picture(ColorImage),
    Unreadable,
    /// The cached copy cannot be used: download it again.
    Stale,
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
    /// Asked for and not answered: not asked for again.
    coming: HashSet<AttachmentId>,
    /// The message each picture was last seen in.
    owners: HashMap<AttachmentId, (ConversationId, MessageId)>,
    /// Downloaded, to be decoded in turn.
    waiting: VecDeque<(AttachmentId, Source)>,
    /// `None` keeps nothing on disk.
    pub(crate) cache: Option<Thumbnails>,
    decoding: bool,
    budget: usize,
    decoded: Receiver<(AttachmentId, Decoded)>,
    decoder: Sender<(AttachmentId, Decoded)>,
}

impl Default for Images {
    fn default() -> Self {
        let (decoder, decoded) = mpsc::channel();
        Self {
            entries: HashMap::new(),
            frame: 0,
            wanted: Vec::new(),
            coming: HashSet::new(),
            owners: HashMap::new(),
            waiting: VecDeque::new(),
            cache: None,
            decoding: false,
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
        let (wanted, coming) = (&mut self.wanted, &mut self.coming);
        let entry = self.entries.entry(id.clone()).or_insert_with(|| {
            if coming.insert(id.clone()) {
                wanted.push(id.clone());
            }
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
            self.coming.remove(&id);
        }
    }

    /// Decodes the bytes of a picture that is still wanted.
    pub(crate) fn loaded(&mut self, ctx: &Context, id: &AttachmentId, bytes: Arc<[u8]>) {
        self.coming.remove(id);
        // One already shown stays: the preview asks for its original again.
        let Some(State::Loading | State::Failed) = self.entries.get(id).map(|e| &e.state) else {
            return;
        };
        if bytes.len() > MAX_SOURCE_BYTES {
            self.failed(id);
        } else {
            self.waiting
                .push_back((id.clone(), Source::Downloaded(bytes)));
            self.decode_next(ctx);
        }
    }

    /// Takes the picture from disk, when it is there.
    pub(crate) fn load_cached(&mut self, ctx: &Context, id: &AttachmentId) -> bool {
        let thumbnail = self.thumbnail(id);
        let cache = self.cache.as_ref().zip(thumbnail);
        if !cache.is_some_and(|(cache, thumbnail)| cache.has(&thumbnail)) {
            return false;
        }
        self.coming.remove(id);
        self.waiting.push_back((id.clone(), Source::Cached));
        self.decode_next(ctx);
        true
    }

    /// Notes where the picture of `id` is being shown.
    pub(crate) fn belongs(&mut self, id: &AttachmentId, message: &Message) {
        let owner = (message.conversation_id.clone(), message.id.clone());
        self.owners.insert(id.clone(), owner);
    }

    /// Notes that `id` is the face of a conversation: kept small, and on disk.
    pub(crate) fn portrait(&mut self, id: &AttachmentId, conversation: &ConversationId) {
        let owner = (conversation.clone(), MessageId::new(PORTRAIT));
        self.owners.insert(id.clone(), owner);
    }

    /// The file holding the picture, when it is on disk.
    pub(crate) fn file(&self, id: &AttachmentId) -> Option<PathBuf> {
        let thumbnail = self.thumbnail(id)?;
        self.cache.as_ref()?.file(&thumbnail)
    }

    fn is_portrait(&self, id: &AttachmentId) -> bool {
        let owner = self.owners.get(id);
        owner.is_some_and(|(_, message)| message.as_str() == PORTRAIT)
    }

    fn thumbnail(&self, id: &AttachmentId) -> Option<Thumbnail> {
        let (conversation, message) = self.owners.get(id)?;
        Some(Thumbnail::new(conversation, message, id))
    }

    /// Removes the pictures of a deleted message.
    pub(crate) fn forget(&mut self, conversation: &ConversationId, message: &MessageId) {
        let (entries, coming) = (&mut self.entries, &mut self.coming);
        self.owners.retain(|id, (c, m)| {
            let deleted = c == conversation && m == message;
            if deleted {
                entries.remove(id);
                coming.remove(id);
            }
            !deleted
        });
        self.waiting.retain(|(id, _)| entries.contains_key(id));
        if let Some(cache) = &self.cache {
            // What stays is private to the owner; there is nobody to tell.
            let _ = cache.remove_message(conversation, message);
        }
    }

    /// Decodes one at a time, so that the memory it takes stays bounded.
    fn decode_next(&mut self, ctx: &Context) {
        if self.decoding {
            return;
        }
        let Some((id, source)) = self.waiting.pop_front() else {
            return;
        };
        self.decoding = true;
        let (sender, ctx) = (self.decoder.clone(), ctx.clone());
        let cache = self.cache.clone().zip(self.thumbnail(&id));
        let side = if self.is_portrait(&id) {
            PORTRAIT_SIDE
        } else {
            MAX_SIDE
        };
        thread::spawn(move || {
            let decoded = read(source, cache.as_ref(), side);
            if sender.send((id, decoded)).is_ok() {
                ctx.request_repaint();
            }
        });
    }

    pub(crate) fn failed(&mut self, id: &AttachmentId) {
        self.coming.remove(id);
        if let Some(entry) = self.entries.get_mut(id)
            && !matches!(entry.state, State::Ready(_))
        {
            entry.state = State::Failed;
        }
    }

    /// Asks again for what failed, once it is seen.
    pub(crate) fn retry_failed(&mut self) {
        self.entries
            .retain(|_, entry| !matches!(entry.state, State::Failed));
    }

    /// Takes what was decoded; call it before drawing.
    pub(crate) fn begin_frame(&mut self, ctx: &Context) {
        self.frame += 1;
        while let Ok((id, picture)) = self.decoded.try_recv() {
            self.decoding = false;
            if let Some(entry) = self.entries.get_mut(&id) {
                entry.state = match picture {
                    Decoded::Picture(picture) => {
                        State::Ready(ctx.load_texture(id.as_str(), picture, TextureOptions::LINEAR))
                    }
                    Decoded::Unreadable => State::Failed,
                    Decoded::Stale => {
                        self.entries.remove(&id);
                        continue;
                    }
                };
            }
        }
        self.decode_next(ctx);
    }

    /// Frees the pictures seen longest ago while those off screen hold more
    /// than the budget; call it after drawing.
    pub(crate) fn evict(&mut self) {
        // What left the screen before arriving, or failed, is forgotten: it is
        // asked for again when seen.
        // A face stays wanted: it is small, and scrolling would ask for it
        // over and over.
        let frame = self.frame;
        let faces: HashSet<AttachmentId> = self
            .entries
            .keys()
            .filter(|id| self.is_portrait(id))
            .cloned()
            .collect();
        self.entries.retain(|id, entry| {
            entry.seen == frame || matches!(entry.state, State::Ready(_)) || faces.contains(id)
        });
        let entries = &self.entries;
        self.waiting.retain(|(id, _)| entries.contains_key(id));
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

/// Decodes, and keeps a copy of what was downloaded.
fn read(source: Source, cache: Option<&(Thumbnails, Thumbnail)>, side: u32) -> Decoded {
    match source {
        Source::Downloaded(bytes) => {
            let Some(picture) = decode(&bytes, side) else {
                return Decoded::Unreadable;
            };
            if let Some((cache, thumbnail)) = cache {
                // Without it the picture is only downloaded again.
                let _ = encode(&picture).map(|png| cache.write(thumbnail, &png));
            }
            Decoded::Picture(picture)
        }
        Source::Cached => {
            let cached = cache.and_then(|(cache, thumbnail)| decode(&cache.read(thumbnail)?, side));
            cached.map_or_else(
                || {
                    if let Some((cache, thumbnail)) = cache {
                        cache.remove(thumbnail);
                    }
                    Decoded::Stale
                },
                Decoded::Picture,
            )
        }
    }
}

fn encode(picture: &ColorImage) -> Option<Vec<u8>> {
    let [width, height] = picture.resolution().map(|side| u32::try_from(side).ok());
    let pixels: Vec<u8> = picture
        .pixels()
        .iter()
        .flat_map(|pixel| pixel.to_srgba_unmultiplied())
        .collect();
    let mut bytes = Cursor::new(Vec::new());
    image::RgbaImage::from_raw(width?, height?, pixels)?
        .write_to(&mut bytes, image::ImageFormat::Png)
        .ok()?;
    Some(bytes.into_inner())
}

/// Decodes a downloaded original, within every limit on what is shown.
pub(crate) fn decode_source(bytes: &[u8], side: u32) -> Option<ColorImage> {
    if bytes.len() > MAX_SOURCE_BYTES {
        return None;
    }
    decode(bytes, side)
}

/// `None` for what is not a picture, or is past the limits.
fn decode(bytes: &[u8], side: u32) -> Option<ColorImage> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SOURCE_SIDE);
    limits.max_image_height = Some(MAX_SOURCE_SIDE);
    limits.max_alloc = Some(MAX_DECODE_BYTES);
    reader.limits(limits);
    let (width, height) = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()?;
    let pixels = u64::from(width) * u64::from(height);
    if pixels == 0 || pixels > MAX_SOURCE_PIXELS {
        return None;
    }
    let mut picture = reader.decode().ok()?;
    if picture.width() == 0 || picture.height() == 0 {
        return None;
    }
    if picture.width().max(picture.height()) > side {
        picture = picture.resize(side, side, FilterType::Triangle);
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
        let picture = decode(&png(2_000, 1_000), MAX_SIDE).unwrap();
        assert_eq!(picture.resolution(), [720, 360]);
        assert!(decode(&png(MAX_SOURCE_SIDE + 1, 1), MAX_SIDE).is_none());
        assert!(decode(b"not a picture", MAX_SIDE).is_none());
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

    /// One frame with the pictures of `ids` on screen.
    fn frame(images: &mut Images, ctx: &Context, ids: &[u32]) {
        images.begin_frame(ctx);
        for n in ids {
            images.see(&id(*n));
        }
        images.evict();
    }

    #[test]
    fn one_picture_is_decoded_at_a_time_and_none_that_left_the_screen() {
        let ctx = Context::default();
        let mut images = Images::default();
        frame(&mut images, &ctx, &[1, 2, 3]);
        for n in 1..=3 {
            images.loaded(&ctx, &id(n), png(10, 10).into());
        }
        assert_eq!(images.waiting.len(), 2);
        frame(&mut images, &ctx, &[1]);
        assert!(images.waiting.is_empty());
        assert_eq!(images.entries.len(), 1);
    }

    #[test]
    fn a_picture_on_its_way_is_not_asked_for_again() {
        let ctx = Context::default();
        let mut images = Images::default();
        frame(&mut images, &ctx, &[1]);
        assert_eq!(images.take_wanted(), [id(1)]);
        for _ in 0..3 {
            frame(&mut images, &ctx, &[]);
            frame(&mut images, &ctx, &[1]);
        }
        assert!(images.take_wanted().is_empty());
        // It arrives while off screen: asked for again when seen.
        frame(&mut images, &ctx, &[]);
        images.loaded(&ctx, &id(1), png(10, 10).into());
        frame(&mut images, &ctx, &[1]);
        assert_eq!(images.take_wanted(), [id(1)]);
    }

    #[test]
    fn a_failed_picture_is_tried_again_after_leaving_the_screen_or_reconnecting() {
        let ctx = Context::default();
        let mut images = Images::default();
        frame(&mut images, &ctx, &[1]);
        images.failed(&id(1));
        images.take_wanted();
        frame(&mut images, &ctx, &[1]);
        assert!(images.take_wanted().is_empty());
        frame(&mut images, &ctx, &[]);
        frame(&mut images, &ctx, &[1]);
        assert_eq!(images.take_wanted(), [id(1)]);
        images.failed(&id(1));
        images.retry_failed();
        frame(&mut images, &ctx, &[1]);
        assert_eq!(images.take_wanted(), [id(1)]);
    }

    #[test]
    fn a_picture_without_size_or_with_too_many_pixels_is_refused() {
        // A GIF of one empty frame.
        let empty = b"GIF89a\0\0\0\0\x80\0\0\0\0\0\xff\xff\xff,\0\0\0\0\0\0\0\0\0\x02\x02D\x01\0;";
        assert!(decode(empty, MAX_SIDE).is_none());
        assert!(decode(&png(8_000, 6_000), MAX_SIDE).is_none());
    }

    #[test]
    fn a_face_is_kept_small_and_asked_for_once_however_the_list_scrolls() {
        let ctx = Context::default();
        let mut images = Images::default();
        let conversation = ConversationId::new("1");
        images.portrait(&id(1), &conversation);
        assert!(images.thumbnail(&id(1)).is_some(), "kept on disk");
        frame(&mut images, &ctx, &[1]);
        assert_eq!(images.take_wanted(), [id(1)]);
        // Its row leaves before the picture arrives, and comes back.
        frame(&mut images, &ctx, &[]);
        images.loaded(&ctx, &id(1), png(640, 640).into());
        settle(&mut images, &ctx, 1);
        let Picture::Ready(texture) = images.see(&id(1)) else {
            panic!("the face");
        };
        assert_eq!(texture.resolution(), [96, 96]);
        assert!(images.take_wanted().is_empty());
        // One that failed waits for a reconnection, not for the next scroll.
        images.portrait(&id(2), &conversation);
        frame(&mut images, &ctx, &[2]);
        images.failed(&id(2));
        images.take_wanted();
        frame(&mut images, &ctx, &[]);
        frame(&mut images, &ctx, &[2]);
        assert!(images.take_wanted().is_empty());
    }
}
