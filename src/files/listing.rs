use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::SystemTime;

use ::trash::TrashItem;

use crate::files::entries::{Entry, load_dir};
use crate::files::trash;

pub type List = fn(&Path) -> io::Result<Vec<Entry>>;

pub struct Listed {
    pub id: u64,
    pub result: io::Result<Folder>,
}

pub struct Folder {
    pub entries: Vec<Entry>,
    pub resolved: PathBuf,
    pub trashed: Vec<TrashItem>,
    pub stamp: Option<SystemTime>,
}

pub fn stamp(dir: &Path) -> Option<SystemTime> {
    std::fs::metadata(dir).and_then(|meta| meta.modified()).ok()
}

enum Request {
    Folder(PathBuf),
    Trash,
}

pub struct Lister {
    requests: Sender<(u64, Request)>,
    listed: Receiver<Listed>,
}

impl Lister {
    pub fn spawn(ctx: egui::Context) -> Self {
        Self::spawn_with(ctx, load_dir)
    }

    pub fn spawn_with(ctx: egui::Context, list: List) -> Self {
        let (requests, queue) = mpsc::channel::<(u64, Request)>();
        let (send, listed) = mpsc::channel();
        thread::Builder::new()
            .name("folder-listing".into())
            .spawn(move || {
                while let Ok(mut request) = queue.recv() {
                    while let Ok(newer) = queue.try_recv() {
                        request = newer;
                    }
                    let (id, request) = request;
                    let result = match request {
                        Request::Folder(dir) => {
                            let stamp = stamp(&dir);
                            list(&dir).map(|entries| Folder {
                                entries,
                                resolved: std::fs::canonicalize(&dir)
                                    .unwrap_or_else(|_| dir.clone()),
                                trashed: Vec::new(),
                                stamp,
                            })
                        }
                        Request::Trash => trash::list()
                            .map(|(entries, trashed)| Folder {
                                entries,
                                resolved: trash::home(),
                                trashed,
                                stamp: None,
                            })
                            .map_err(io::Error::other),
                    };
                    if send.send(Listed { id, result }).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
            })
            .expect("failed to spawn folder lister");
        Self { requests, listed }
    }

    pub fn request(&self, id: u64, dir: PathBuf) {
        let _ = self.requests.send((id, Request::Folder(dir)));
    }

    pub fn request_trash(&self, id: u64) {
        let _ = self.requests.send((id, Request::Trash));
    }

    pub fn poll(&self) -> Option<Listed> {
        self.listed.try_iter().last()
    }
}

#[cfg(test)]
mod tests;
