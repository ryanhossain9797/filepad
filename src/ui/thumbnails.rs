use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use egui::{ColorImage, TextureHandle, TextureOptions};

use crate::files::entries::{Entry, Kind};
use crate::files::file_type::FileType;
use crate::files::render::Renderer;
use crate::files::thumbnail::{self, Source};

type Key = (PathBuf, SystemTime, Source);

const BUDGET: usize = 256;

struct Ready {
    texture: Option<TextureHandle>,
    used: Cell<u64>,
}

pub struct Thumbnails {
    ctx: egui::Context,
    renderer: Renderer<Key, Option<ColorImage>>,
    ready: HashMap<Key, Ready>,
    budget: usize,
    frame: u64,
    folder: PathBuf,
    wanted: RefCell<Vec<Key>>,
    sent: Vec<Key>,
    decoded: usize,
    landed: usize,
}

impl Thumbnails {
    pub fn new(ctx: &egui::Context, cache: Option<PathBuf>) -> Self {
        Self::with_loader(ctx, BUDGET, move |(path, modified, source): &Key| {
            let image = thumbnail::load_or_make(path, *modified, cache.as_deref(), *source).ok()?;
            let size = [image.width() as usize, image.height() as usize];
            Some(ColorImage::from_rgba_unmultiplied(size, image.as_raw()))
        })
    }

    fn with_loader(
        ctx: &egui::Context,
        budget: usize,
        load: impl Fn(&Key) -> Option<ColorImage> + Send + 'static,
    ) -> Self {
        Self {
            ctx: ctx.clone(),
            renderer: Renderer::spawn("thumbnails", ctx.clone(), load),
            ready: HashMap::new(),
            budget,
            frame: 0,
            folder: PathBuf::new(),
            wanted: RefCell::new(Vec::new()),
            sent: Vec::new(),
            decoded: 0,
            landed: 0,
        }
    }

    #[cfg(test)]
    pub fn with_budget(ctx: &egui::Context, budget: usize) -> Self {
        let mut thumbnails = Self::new(ctx, None);
        thumbnails.budget = budget;
        thumbnails
    }

    #[cfg(test)]
    pub fn held(&self) -> usize {
        self.ready.len()
    }

    #[cfg(test)]
    pub fn decoded(&self) -> usize {
        self.decoded
    }

    #[cfg(test)]
    pub fn waiting(&self) -> usize {
        self.sent.len()
    }

    #[cfg(test)]
    pub fn landed(&self) -> usize {
        self.landed
    }

    pub fn begin(&mut self, folder: &Path) {
        self.frame += 1;
        if self.folder != folder {
            folder.clone_into(&mut self.folder);
            self.ready.clear();
        }
        for (key, image) in self.renderer.poll() {
            self.decoded += 1;
            if key.0.parent() != Some(folder) || !self.sent.contains(&key) {
                continue;
            }
            self.landed += 1;
            self.ready
                .retain(|old, _| old.0 != key.0 || old.2 != key.2 || old.1 == key.1);
            let texture = image.map(|image| {
                self.ctx
                    .load_texture(key.0.to_string_lossy(), image, TextureOptions::LINEAR)
            });
            let used = Cell::new(self.frame);
            self.ready.insert(key, Ready { texture, used });
        }
        self.wanted.borrow_mut().clear();
    }

    pub fn get(&self, entry: &Entry) -> Option<TextureHandle> {
        let source = match (entry.kind, entry.file_type) {
            _ if entry.viewable() => Source::Picture,
            (Kind::File, FileType::Video) => Source::Video,
            _ => return None,
        };
        let key = (entry.path.clone(), entry.modified?, source);
        if let Some(ready) = self.ready.get(&key) {
            ready.used.set(self.frame);
            return ready.texture.clone();
        }
        self.wanted.borrow_mut().push(key);
        None
    }

    pub fn end(&mut self) {
        let wanted = self.wanted.take();
        self.evict();
        if wanted != self.sent {
            self.renderer.want(wanted.clone());
            self.sent = wanted;
        }
    }

    fn evict(&mut self) {
        let over = self.ready.len().saturating_sub(self.budget);
        if over == 0 {
            return;
        }
        let mut idle: Vec<(u64, Key)> = self
            .ready
            .iter()
            .filter(|(_, ready)| ready.used.get() < self.frame)
            .map(|(key, ready)| (ready.used.get(), key.clone()))
            .collect();
        idle.sort_unstable_by_key(|(used, _)| *used);
        for (_, key) in idle.into_iter().take(over) {
            self.ready.remove(&key);
        }
    }
}

#[cfg(test)]
mod tests;
