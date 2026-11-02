use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use notify::event::{EventKind, MetadataKind, ModifyKind};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};

const SETTLE: Duration = Duration::from_millis(250);

pub struct Watch {
    watcher: Option<RecommendedWatcher>,
    folder: Option<PathBuf>,
    changed: Arc<AtomicBool>,
}

impl Watch {
    pub fn new(ctx: egui::Context) -> Self {
        let (tx, rx) = mpsc::channel();
        let watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            if event.is_ok_and(|event| counts(event.kind)) {
                let _ = tx.send(());
            }
        })
        .ok();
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

    pub fn follow(&mut self, folder: &Path) {
        if self.folder.as_deref() == Some(folder) {
            return;
        }
        let Some(watcher) = &mut self.watcher else {
            return;
        };
        if let Some(old) = self.folder.take() {
            let _ = watcher.unwatch(&old);
        }
        if watcher.watch(folder, RecursiveMode::NonRecursive).is_ok() {
            self.folder = Some(folder.to_path_buf());
        }
        self.changed.store(false, Ordering::Relaxed);
    }

    pub fn take_changed(&self) -> bool {
        self.changed.swap(false, Ordering::Relaxed)
    }
}

fn counts(kind: EventKind) -> bool {
    !matches!(
        kind,
        EventKind::Access(_) | EventKind::Modify(ModifyKind::Metadata(MetadataKind::AccessTime))
    )
}

#[cfg(test)]
mod tests;
