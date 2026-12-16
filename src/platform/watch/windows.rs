use std::io;
use std::path::Path;

pub enum Watcher {}

impl Watcher {
    pub fn new(_on_change: impl Fn() + Send + 'static) -> Option<Self> {
        None
    }

    pub fn watch(&self, _folder: &Path) -> io::Result<()> {
        match *self {}
    }

    pub fn watching(&self) -> bool {
        match *self {}
    }
}
