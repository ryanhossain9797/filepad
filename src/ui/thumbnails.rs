use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use egui::{ColorImage, TextureHandle, TextureOptions};

use crate::files::entries::{Entry, Kind};
use crate::files::file_type::FileType;
use crate::files::picture;
use crate::files::render::Renderer;
use crate::files::thumbnail::{self, Source};

type Key = (PathBuf, SystemTime, Source);

pub struct Thumbnails {
    ctx: egui::Context,
    renderer: Renderer<Key, Option<ColorImage>>,
    ready: HashMap<Key, Option<TextureHandle>>,
    folder: PathBuf,
    wanted: RefCell<Vec<Key>>,
    sent: Vec<Key>,
}

impl Thumbnails {
    pub fn new(ctx: &egui::Context, cache: Option<PathBuf>) -> Self {
        let renderer = Renderer::spawn(
            "thumbnails",
            ctx.clone(),
            move |(path, modified, source): &Key| {
                let image =
                    thumbnail::load_or_make(path, *modified, cache.as_deref(), *source).ok()?;
                let size = [image.width() as usize, image.height() as usize];
                Some(ColorImage::from_rgba_unmultiplied(size, image.as_raw()))
            },
        );
        Self {
            ctx: ctx.clone(),
            renderer,
            ready: HashMap::new(),
            folder: PathBuf::new(),
            wanted: RefCell::new(Vec::new()),
            sent: Vec::new(),
        }
    }

    pub fn begin(&mut self, folder: &Path) {
        if self.folder != folder {
            folder.clone_into(&mut self.folder);
            self.ready.clear();
        }
        for (key, image) in self.renderer.poll() {
            if key.0.parent() != Some(folder) {
                continue;
            }
            let texture = image.map(|image| {
                self.ctx
                    .load_texture(key.0.to_string_lossy(), image, TextureOptions::LINEAR)
            });
            self.ready.insert(key, texture);
        }
        self.wanted.borrow_mut().clear();
    }

    pub fn get(&self, entry: &Entry) -> Option<TextureHandle> {
        let source = match (entry.kind, entry.file_type) {
            (Kind::File, FileType::Image) if picture::viewable(&entry.path) => Source::Picture,
            (Kind::File, FileType::Video) => Source::Video,
            _ => return None,
        };
        let key = (entry.path.clone(), entry.modified?, source);
        if let Some(texture) = self.ready.get(&key) {
            return texture.clone();
        }
        self.wanted.borrow_mut().push(key);
        None
    }

    pub fn end(&mut self) {
        let wanted = self.wanted.take();
        if wanted != self.sent {
            self.renderer.want(wanted.clone());
            self.sent = wanted;
        }
    }
}
