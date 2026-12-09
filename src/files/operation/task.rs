use std::io;
use std::panic::{self, AssertUnwindSafe};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use super::{Error, Operation, Report, State};
use crate::files::ops;

const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

pub enum Event {
    Bytes { done: u64, total: u64 },
    Item(usize, State),
    Password { index: usize, wrong: bool },
    Finished(Result<String, Error>),
}

pub struct Task {
    events: Receiver<Event>,
    cancel: Arc<AtomicBool>,
    answers: Sender<Option<String>>,
}

impl Task {
    pub fn start(operation: Operation, ctx: egui::Context) -> Self {
        let (events_tx, events) = mpsc::channel();
        let (answers, asked) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let mut worker = Worker {
            events: events_tx,
            asked,
            cancel: Arc::clone(&cancel),
            ctx,
            last: None,
        };
        thread::Builder::new()
            .name("file-operation".into())
            .spawn(move || {
                let (verb, count) = (operation.verb(), operation.items().len());
                let items = if count == 1 { "item" } else { "items" };
                log::info!("{verb} {count} {items}");
                let result = guarded(&operation.subject(), || operation.run(&mut worker));
                let result = match result {
                    Err(_) if worker.cancelled() => Err(operation.cancelled()),
                    result => result,
                };
                match &result {
                    Ok(_) => log::info!("{verb} finished"),
                    Err(why) => log::warn!("{verb} failed: {}", why.nameless()),
                }
                worker.send(Event::Finished(result));
            })
            .expect("failed to spawn the file operation thread");
        Self {
            events,
            cancel,
            answers,
        }
    }

    pub fn poll(&self) -> Vec<Event> {
        self.events.try_iter().collect()
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
        let _ = self.answers.send(None);
    }

    pub fn answer(&self, password: Option<String>) {
        let _ = self.answers.send(password);
    }
}

struct Worker {
    events: Sender<Event>,
    asked: Receiver<Option<String>>,
    cancel: Arc<AtomicBool>,
    ctx: egui::Context,
    last: Option<Instant>,
}

impl Worker {
    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    fn send(&self, event: Event) {
        let _ = self.events.send(event);
        self.ctx.request_repaint();
    }
}

impl Report for Worker {
    fn bytes(&mut self, done: u64, total: u64) -> io::Result<()> {
        if self.cancelled() {
            return Err(io::Error::other(ops::Cancelled));
        }
        if self
            .last
            .is_none_or(|last| last.elapsed() >= PROGRESS_INTERVAL)
        {
            self.last = Some(Instant::now());
            self.send(Event::Bytes { done, total });
        }
        Ok(())
    }

    fn item(&mut self, index: usize, state: State) {
        let state = match state {
            State::Failed(_) if self.cancelled() => State::Waiting,
            state => state,
        };
        self.send(Event::Item(index, state));
    }

    fn password(&mut self, index: usize, wrong: bool) -> Option<String> {
        if self.cancelled() {
            return None;
        }
        self.send(Event::Password { index, wrong });
        let answer = self.asked.recv().ok().flatten();
        answer.filter(|_| !self.cancelled())
    }

    fn stopped(&self) -> bool {
        self.cancelled()
    }
}

pub(super) fn guarded(
    subject: &str,
    run: impl FnOnce() -> Result<String, Error>,
) -> Result<String, Error> {
    panic::catch_unwind(AssertUnwindSafe(run)).unwrap_or_else(|_| {
        Err(Error::Crashed {
            subject: subject.to_owned(),
        })
    })
}
