use std::io;
use std::mem::MaybeUninit;
use std::os::fd::OwnedFd;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicI32, Ordering};
use std::thread::{self, JoinHandle};

use rustix::event::{EventfdFlags, PollFd, PollFlags, eventfd, poll};
use rustix::fs::inotify::{self, CreateFlags, ReadFlags, WatchFlags};
use rustix::io::Errno;

const CHANGES: WatchFlags = WatchFlags::ATTRIB
    .union(WatchFlags::CREATE)
    .union(WatchFlags::DELETE)
    .union(WatchFlags::MODIFY)
    .union(WatchFlags::MOVED_FROM)
    .union(WatchFlags::MOVED_TO)
    .union(WatchFlags::DELETE_SELF)
    .union(WatchFlags::MOVE_SELF)
    .union(WatchFlags::ONLYDIR);
const NONE: i32 = -1;
const GONE: ReadFlags = ReadFlags::DELETE_SELF
    .union(ReadFlags::MOVE_SELF)
    .union(ReadFlags::IGNORED);

pub struct Watcher {
    fd: Arc<OwnedFd>,
    stop: Arc<OwnedFd>,
    current: Arc<AtomicI32>,
    reader: Option<JoinHandle<()>>,
}

impl Watcher {
    pub fn new(on_change: impl Fn() + Send + 'static) -> Option<Self> {
        let fd = Arc::new(inotify::init(CreateFlags::CLOEXEC | CreateFlags::NONBLOCK).ok()?);
        let stop = Arc::new(eventfd(0, EventfdFlags::CLOEXEC).ok()?);
        let current = Arc::new(AtomicI32::new(NONE));
        let (events, stopped, watched) = (Arc::clone(&fd), Arc::clone(&stop), Arc::clone(&current));
        let reader = thread::Builder::new()
            .name("folder-events".into())
            .spawn(move || read_events(&events, &stopped, &watched, &on_change))
            .ok()?;
        Some(Self {
            fd,
            stop,
            current,
            reader: Some(reader),
        })
    }

    pub fn watch(&self, folder: &Path) -> io::Result<()> {
        let old = self.current.swap(NONE, Ordering::Relaxed);
        if old != NONE {
            let _ = inotify::remove_watch(&*self.fd, old);
        }
        let wd = inotify::add_watch(&*self.fd, folder, CHANGES)?;
        self.current.store(wd, Ordering::Relaxed);
        Ok(())
    }

    pub fn watching(&self) -> bool {
        self.current.load(Ordering::Relaxed) != NONE
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        let _ = rustix::io::write(&*self.stop, &1u64.to_ne_bytes());
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

fn read_events(events: &OwnedFd, stop: &OwnedFd, watched: &AtomicI32, on_change: &impl Fn()) {
    let mut buffer = [MaybeUninit::uninit(); 4096];
    let mut reader = inotify::Reader::new(events, &mut buffer);
    loop {
        let mut ready = [
            PollFd::new(events, PollFlags::IN),
            PollFd::new(stop, PollFlags::IN),
        ];
        match poll(&mut ready, None) {
            Ok(_) => {}
            Err(Errno::INTR) => continue,
            Err(_) => return,
        }
        if !ready[1].revents().is_empty() {
            return;
        }
        loop {
            match reader.next() {
                Ok(event) => {
                    let current = watched.load(Ordering::Relaxed);
                    if event.wd() == current && event.events().intersects(GONE) {
                        let _ = watched.compare_exchange(
                            current,
                            NONE,
                            Ordering::Relaxed,
                            Ordering::Relaxed,
                        );
                    }
                    if counts(event.wd(), event.events(), current) {
                        on_change();
                    }
                }
                Err(Errno::INTR) => {}
                Err(Errno::AGAIN) => break,
                Err(_) => return,
            }
        }
    }
}

fn counts(wd: i32, flags: ReadFlags, current: i32) -> bool {
    flags.contains(ReadFlags::QUEUE_OVERFLOW)
        || (wd == current && !flags.contains(ReadFlags::IGNORED))
}
