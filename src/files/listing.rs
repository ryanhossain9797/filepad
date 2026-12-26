use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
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

type List = Arc<dyn Fn(&Path) -> io::Result<Vec<Entry>> + Send + Sync>;

struct Worker {
    requests: Sender<(u64, Request)>,
    busy: Arc<AtomicBool>,
    changed: Changed,
}

pub struct Lister {
    worker: Worker,
    list: List,
    ctx: egui::Context,
    send: Sender<Listed>,
    listed: Receiver<Listed>,
    latest: u64,
}

impl Lister {
    pub fn spawn(ctx: egui::Context) -> Self {
        Self::spawn_with(ctx, load_dir)
    }

    pub fn spawn_with(
        ctx: egui::Context,
        list: impl Fn(&Path) -> io::Result<Vec<Entry>> + Send + Sync + 'static,
    ) -> Self {
        let list: List = Arc::new(list);
        let (send, listed) = mpsc::channel();
        Self {
            worker: worker(&ctx, Arc::clone(&list), send.clone()),
            list,
            ctx,
            send,
            listed,
            latest: 0,
        }
    }

    pub fn request(&mut self, id: u64, dir: PathBuf) {
        self.send_request(id, Request::Folder(dir));
    }

    pub fn request_trash(&mut self, id: u64) {
        self.send_request(id, Request::Trash);
    }

    fn send_request(&mut self, id: u64, request: Request) {
        self.latest = id;
        if self.worker.busy.load(Ordering::Acquire) {
            self.worker = worker(&self.ctx, Arc::clone(&self.list), self.send.clone());
        }
        self.worker.busy.store(true, Ordering::Release);
        let _ = self.worker.requests.send((id, request));
    }

    pub fn poll(&self) -> Option<Listed> {
        self.listed
            .try_iter()
            .filter(|listed| listed.id == self.latest)
            .last()
    }

    pub fn take_changed(&self) -> bool {
        self.worker.changed.take()
    }
}

fn worker(ctx: &egui::Context, list: List, send: Sender<Listed>) -> Worker {
    let (requests, queue) = mpsc::channel::<(u64, Request)>();
    let mut watch = Watch::new(ctx.clone());
    let changed = watch.changed();
    let busy = Arc::new(AtomicBool::new(false));
    let done = Arc::clone(&busy);
    let ctx = ctx.clone();
    thread::Builder::new()
        .name("folder-listing".into())
        .spawn(move || {
            while let Ok((id, request)) = queue.recv() {
                let mut gone = None;
                let result = match request {
                    Request::Folder(dir) => {
                        watch.follow(&dir);
                        let listed = list(&dir).map(|entries| Folder {
                            entries,
                            resolved: std::fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone()),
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
                done.store(false, Ordering::Release);
                if send.send(Listed { id, result, gone }).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        })
        .expect("failed to spawn folder lister");
    Worker {
        requests,
        busy,
        changed,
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
