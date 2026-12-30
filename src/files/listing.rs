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
use crate::worker::Wake;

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

type Spawn = fn(Box<dyn FnOnce() + Send>) -> io::Result<()>;

fn spawn_thread(work: Box<dyn FnOnce() + Send>) -> io::Result<()> {
    thread::Builder::new()
        .name("folder-listing".into())
        .spawn(work)
        .map(drop)
}

struct Worker {
    requests: Sender<(u64, Request)>,
    busy: Arc<AtomicBool>,
    changed: Changed,
}

pub struct Lister {
    worker: Worker,
    list: List,
    wake: Wake,
    send: Sender<Listed>,
    listed: Receiver<Listed>,
    latest: u64,
    spawn: Spawn,
}

impl Lister {
    pub fn spawn(ctx: egui::Context) -> Self {
        Self::spawn_with(ctx, load_dir)
    }

    pub fn spawn_with(
        ctx: egui::Context,
        list: impl Fn(&Path) -> io::Result<Vec<Entry>> + Send + Sync + 'static,
    ) -> Self {
        Self::waking(Arc::new(move || ctx.request_repaint()), list)
    }

    pub fn waking(
        wake: Wake,
        list: impl Fn(&Path) -> io::Result<Vec<Entry>> + Send + Sync + 'static,
    ) -> Self {
        Self::spawning(wake, list, spawn_thread)
    }

    fn spawning(
        wake: Wake,
        list: impl Fn(&Path) -> io::Result<Vec<Entry>> + Send + Sync + 'static,
        spawn: Spawn,
    ) -> Self {
        let list: List = Arc::new(list);
        let (send, listed) = mpsc::channel();
        Self {
            worker: worker(&wake, Arc::clone(&list), send.clone(), spawn)
                .unwrap_or_else(|_| Worker::unstarted()),
            list,
            wake,
            send,
            listed,
            latest: 0,
            spawn,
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
            match worker(
                &self.wake,
                Arc::clone(&self.list),
                self.send.clone(),
                self.spawn,
            ) {
                Ok(worker) => self.worker = worker,
                Err(err) => {
                    log::warn!("Couldn't start a folder listing: {:?}", err.kind());
                    let _ = self.send.send(Listed {
                        id,
                        result: Err(err),
                        gone: None,
                    });
                    (self.wake)();
                    return;
                }
            }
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

impl Worker {
    fn unstarted() -> Self {
        Self {
            requests: mpsc::channel().0,
            busy: Arc::new(AtomicBool::new(true)),
            changed: Changed::default(),
        }
    }
}

fn worker(wake: &Wake, list: List, send: Sender<Listed>, spawn: Spawn) -> io::Result<Worker> {
    let (requests, queue) = mpsc::channel::<(u64, Request)>();
    let mut watch = Watch::new(Arc::clone(wake));
    let changed = watch.changed();
    let busy = Arc::new(AtomicBool::new(false));
    let done = Arc::clone(&busy);
    let wake = Arc::clone(wake);
    spawn(Box::new(move || {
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
            wake();
        }
    }))?;
    Ok(Worker {
        requests,
        busy,
        changed,
    })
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
