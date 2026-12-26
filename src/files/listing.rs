use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use ::trash::TrashItem;

use crate::files::entries::{Entry, load_dir};
use crate::files::trash;
use crate::files::watch::{Changed, Watch};

pub struct Listed {
    pub id: u64,
    pub result: io::Result<Folder>,
    pub gone: Option<PathBuf>,
}

pub struct Folder {
    pub entries: Vec<Entry>,
    pub resolved: PathBuf,
    pub trashed: Vec<TrashItem>,
}

enum Request {
    Folder(PathBuf),
    Trash,
}

pub struct Lister {
    requests: Sender<(u64, Request)>,
    listed: Receiver<Listed>,
    changed: Changed,
}

impl Lister {
    pub fn spawn(ctx: egui::Context) -> Self {
        Self::spawn_with(ctx, load_dir)
    }

    pub fn spawn_with(
        ctx: egui::Context,
        list: impl Fn(&Path) -> io::Result<Vec<Entry>> + Send + 'static,
    ) -> Self {
        let (requests, queue) = mpsc::channel::<(u64, Request)>();
        let (send, listed) = mpsc::channel();
        let mut watch = Watch::new(ctx.clone());
        let changed = watch.changed();
        thread::Builder::new()
            .name("folder-listing".into())
            .spawn(move || {
                while let Ok(mut request) = queue.recv() {
                    while let Ok(newer) = queue.try_recv() {
                        request = newer;
                    }
                    let (id, request) = request;
                    let mut gone = None;
                    let result = match request {
                        Request::Folder(dir) => {
                            watch.follow(&dir);
                            let listed = list(&dir).map(|entries| Folder {
                                entries,
                                resolved: std::fs::canonicalize(&dir)
                                    .unwrap_or_else(|_| dir.clone()),
                                trashed: Vec::new(),
                            });
                            if listed.is_err() {
                                gone = nearest(&dir);
                            }
                            listed
                        }
                        Request::Trash => {
                            watch.follow(&trash::home().join("info"));
                            trash::list()
                                .map(|(entries, trashed)| Folder {
                                    entries,
                                    resolved: trash::home(),
                                    trashed,
                                })
                                .map_err(io::Error::other)
                        }
                    };
                    if send.send(Listed { id, result, gone }).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
            })
            .expect("failed to spawn folder lister");
        Self {
            requests,
            listed,
            changed,
        }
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

    pub fn take_changed(&self) -> bool {
        self.changed.take()
    }
}

fn nearest(dir: &Path) -> Option<PathBuf> {
    if dir.is_dir() {
        return None;
    }
    let mut up = dir.to_path_buf();
    while up.pop() && !up.is_dir() {}
    Some(up)
}

#[cfg(test)]
mod tests;
