//! Small pictures of the images about to be sent, decoded one at a time off
//! the window's thread.

use std::{
    collections::HashMap,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, Sender, channel},
    thread,
};

use eframe::egui::{ColorImage, Context, TextureHandle, TextureOptions};

use crate::images::{MAX_SOURCE_BYTES, decode_source};

const SIDE: u32 = 96;

pub(super) struct Previews {
    /// `None` while on its way, or if it cannot be shown.
    textures: HashMap<PathBuf, Option<TextureHandle>>,
    decoding: bool,
    decoded: Receiver<(PathBuf, Option<ColorImage>)>,
    decoder: Sender<(PathBuf, Option<ColorImage>)>,
}

impl Default for Previews {
    fn default() -> Self {
        let (decoder, decoded) = channel();
        Self {
            textures: HashMap::new(),
            decoding: false,
            decoded,
            decoder,
        }
    }
}

fn read(path: &Path) -> Option<ColorImage> {
    let mut bytes = Vec::new();
    let limit = MAX_SOURCE_BYTES as u64 + 1;
    let file = File::open(path).ok()?;
    file.take(limit).read_to_end(&mut bytes).ok()?;
    decode_source(&bytes, SIDE)
}

impl Previews {
    /// Keeps those of `wanted` only, and starts on the next one missing.
    pub(super) fn update(&mut self, ctx: &Context, wanted: &[&PathBuf]) {
        while let Ok((path, picture)) = self.decoded.try_recv() {
            self.decoding = false;
            if let Some(texture) = self.textures.get_mut(&path) {
                *texture = picture
                    .map(|picture| ctx.load_texture("attachment", picture, TextureOptions::LINEAR));
            }
        }
        self.textures.retain(|path, _| wanted.contains(&path));
        let next = wanted
            .iter()
            .find(|path| !self.textures.contains_key(**path));
        if let Some(path) = next
            && !self.decoding
        {
            self.decoding = true;
            let path = (*path).clone();
            self.textures.insert(path.clone(), None);
            let (decoder, ctx) = (self.decoder.clone(), ctx.clone());
            thread::spawn(move || {
                let picture = read(&path);
                if decoder.send((path, picture)).is_ok() {
                    ctx.request_repaint();
                }
            });
        }
    }

    pub(super) fn get(&self, path: &Path) -> Option<&TextureHandle> {
        self.textures.get(path)?.as_ref()
    }
}
