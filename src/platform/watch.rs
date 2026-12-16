#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
use self::linux as os;
#[cfg(windows)]
use self::windows as os;

use std::io;
use std::path::Path;

pub struct Watcher(os::Watcher);

impl Watcher {
    pub fn new(on_change: impl Fn() + Send + 'static) -> Option<Self> {
        os::Watcher::new(on_change).map(Self)
    }

    pub fn watch(&self, folder: &Path) -> io::Result<()> {
        self.0.watch(folder)
    }

    pub fn watching(&self) -> bool {
        self.0.watching()
    }
}
