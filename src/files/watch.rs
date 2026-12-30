use std::fs::{self, Metadata};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use crate::platform::fs::{Identity, identity};
use crate::platform::watch::Watcher;
use crate::worker::Wake;

const SETTLE: Duration = Duration::from_millis(250);

pub struct Watch {
    watcher: Option<Watcher>,
    folder: Option<(PathBuf, Metadata)>,
    changed: Arc<AtomicBool>,
}

#[derive(Default)]
pub struct Changed(Arc<AtomicBool>);

impl Changed {
    pub fn take(&self) -> bool {
        self.0.swap(false, Ordering::Relaxed)
    }
}

impl Watch {
    pub fn new(wake: Wake) -> Self {
        let (tx, rx) = mpsc::channel();
        let changed = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&changed);
        let settling = thread::Builder::new()
            .name("folder-watch".into())
            .spawn(move || {
                while rx.recv().is_ok() {
                    thread::sleep(SETTLE);
                    while rx.try_recv().is_ok() {}
                    flag.store(true, Ordering::Relaxed);
                    wake();
                }
            });
        let watcher = settling.ok().and_then(|_| {
            Watcher::new(move || {
                let _ = tx.send(());
            })
        });
        Self {
            watcher,
            folder: None,
            changed,
        }
    }

    pub fn follow(&mut self, folder: &Path) {
        let Some(watcher) = &self.watcher else {
            return;
        };
        let now = fs::metadata(folder).ok();
        if let (Some((path, was)), Some(now)) = (&self.folder, &now)
            && path == folder
            && identity(was, now) == Identity::Same
            && watcher.watching()
        {
            return;
        }
        self.folder = now
            .filter(|_| watcher.watch(folder).is_ok())
            .map(|now| (folder.to_path_buf(), now));
        self.changed.store(false, Ordering::Relaxed);
    }

    pub fn changed(&self) -> Changed {
        Changed(Arc::clone(&self.changed))
    }
}

#[cfg(test)]
mod tests;
