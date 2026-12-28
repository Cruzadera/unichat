//! What Ctrl+V attaches: the picture in the clipboard, kept in a private file
//! until it is sent or removed, or the image files copied in a file manager.

use std::{
    fs::OpenOptions,
    io::{self, BufWriter},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::Arc,
};

use eframe::egui::{ColorImage, Event, Key, Ui};
use tempfile::TempDir;
use unichat_core::ConversationId;

use super::Attach;

/// The files copied to the clipboard.
pub(crate) type Copied = Arc<dyn Fn() -> Vec<PathBuf> + Send + Sync>;

const IMAGES: [&str; 10] = [
    "avif", "bmp", "gif", "heic", "jpeg", "jpg", "png", "svg", "tiff", "webp",
];

/// Reads the desktop's clipboard, which eframe only does for text and pixels.
pub(super) fn desktop() -> Copied {
    Arc::new(|| {
        arboard::Clipboard::new()
            .and_then(|mut clipboard| clipboard.get().file_list())
            .unwrap_or_default()
    })
}

pub(super) fn is_image(path: &Path) -> bool {
    let extension = path.extension().and_then(|extension| extension.to_str());
    extension.is_some_and(|it| IMAGES.iter().any(|image| it.eq_ignore_ascii_case(image)))
}

/// Writes `image` as a PNG that only the owner can read, in a directory of its
/// own that goes away when dropped.
fn keep(image: &ColorImage) -> io::Result<(TempDir, PathBuf)> {
    // The runtime directory is private and emptied at logout.
    let parent = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute() && path.is_dir())
        .unwrap_or_else(std::env::temp_dir);
    let directory = tempfile::Builder::new()
        .prefix("unichat-paste-")
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir_in(parent)?;
    let now = jiff::Zoned::now().strftime("%Y-%m-%d %H-%M-%S");
    let path = directory.path().join(format!("Pasted image {now}.png"));
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)?;
    let pixels: Vec<u8> = image
        .pixels()
        .iter()
        .flat_map(|pixel| pixel.to_srgba_unmultiplied())
        .collect();
    let [width, height] = image.resolution().map(|side| side as u32);
    image::RgbaImage::from_raw(width, height, pixels)
        .ok_or_else(|| io::Error::other("not a picture"))?
        .write_to(&mut BufWriter::new(file), image::ImageFormat::Png)
        .map_err(io::Error::other)?;
    Ok((directory, path))
}

impl Attach {
    /// Attaches what a paste in the field of `conversation` brought, and takes
    /// it from the input so that the field does not write it too.
    pub(crate) fn paste(&mut self, ui: &Ui, conversation: &ConversationId) {
        let mut images = Vec::new();
        let mut files = Vec::new();
        ui.input_mut(|input| {
            input.events.retain(|event| match event {
                Event::PasteImage(image) => {
                    self.pasting = true;
                    images.push(image.clone());
                    false
                }
                Event::Paste(_) => {
                    self.pasting = true;
                    files = self.copied_images();
                    files.is_empty()
                }
                // eframe says nothing of a Ctrl+V with neither text nor pixels
                // to give, as some file managers leave it: only the release of
                // the key arrives.
                Event::Key {
                    key: Key::V,
                    pressed: false,
                    modifiers,
                    ..
                } => {
                    if !std::mem::take(&mut self.pasting) && modifiers.command_only() {
                        files = self.copied_images();
                    }
                    true
                }
                _ => true,
            });
        });
        if images.is_empty() && files.is_empty() {
            return;
        }
        self.unpasted = None;
        for image in images {
            match keep(&image) {
                Ok((directory, path)) => {
                    self.pasted.push(directory);
                    self.add(conversation, path);
                }
                Err(_) => self.unpasted = Some(conversation.clone()),
            }
        }
        for path in files {
            self.add(conversation, path);
        }
        ui.ctx().request_repaint();
    }

    /// The copied files, if all of them are pictures.
    fn copied_images(&self) -> Vec<PathBuf> {
        let files = (self.clipboard)();
        if files.iter().all(|path| is_image(path) && path.is_file()) {
            files
        } else {
            Vec::new()
        }
    }

    /// Deletes the pasted pictures that are no longer to be sent.
    pub(super) fn prune(&mut self) {
        let chosen = self.chosen.iter().map(|(_, path)| path);
        let sending = self.sending.iter().map(|(_, upload)| &upload.path);
        let failed = self.failed.iter().map(|failed| &failed.upload.path);
        let needed: Vec<_> = chosen.chain(sending).chain(failed).collect();
        self.pasted
            .retain(|directory| needed.iter().any(|path| path.starts_with(directory.path())));
    }
}
