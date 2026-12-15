use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use crate::platform::watch::Watcher;

const SETTLE: Duration = Duration::from_millis(250);

pub struct Watch {
    watcher: Option<Watcher>,
    folder: Option<PathBuf>,
    changed: Arc<AtomicBool>,
}

impl Watch {
    pub fn new(ctx: egui::Context) -> Self {
        let (tx, rx) = mpsc::channel();
        let watcher = Watcher::new(move || {
            let _ = tx.send(());
        });
        let changed = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&changed);
        thread::Builder::new()
            .name("folder-watch".into())
            .spawn(move || {
                while rx.recv().is_ok() {
                    thread::sleep(SETTLE);
                    while rx.try_recv().is_ok() {}
                    flag.store(true, Ordering::Relaxed);
                    ctx.request_repaint();
                }
            })
            .expect("failed to spawn folder watcher");
        Self {
            watcher,
            folder: None,
            changed,
        }
    }

    pub fn follow(&mut self, folder: &Path) -> bool {
        if self.folder.as_deref() == Some(folder) {
            return false;
        }
        let Some(watcher) = &self.watcher else {
            return false;
        };
        self.folder = watcher.watch(folder).is_ok().then(|| folder.to_path_buf());
        self.changed.store(false, Ordering::Relaxed);
        self.folder.is_some()
    }

    pub fn take_changed(&self) -> bool {
        self.changed.swap(false, Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests;
