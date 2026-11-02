use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use crate::files::entries::{Entry, load_dir};

pub type List = fn(&Path) -> io::Result<Vec<Entry>>;

pub struct Listed {
    pub id: u64,
    pub result: io::Result<Folder>,
}

pub struct Folder {
    pub entries: Vec<Entry>,
    pub resolved: PathBuf,
}

pub struct Lister {
    requests: Sender<(u64, PathBuf)>,
    listed: Receiver<Listed>,
}

impl Lister {
    pub fn spawn(ctx: egui::Context) -> Self {
        Self::spawn_with(ctx, load_dir)
    }

    pub fn spawn_with(ctx: egui::Context, list: List) -> Self {
        let (requests, queue) = mpsc::channel::<(u64, PathBuf)>();
        let (send, listed) = mpsc::channel();
        thread::Builder::new()
            .name("folder-listing".into())
            .spawn(move || {
                while let Ok(mut request) = queue.recv() {
                    while let Ok(newer) = queue.try_recv() {
                        request = newer;
                    }
                    let (id, dir) = request;
                    let result = list(&dir).map(|entries| Folder {
                        entries,
                        resolved: std::fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone()),
                    });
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
        let _ = self.requests.send((id, dir));
    }

    pub fn poll(&self) -> Option<Listed> {
        self.listed.try_iter().last()
    }
}

#[cfg(test)]
mod tests;
