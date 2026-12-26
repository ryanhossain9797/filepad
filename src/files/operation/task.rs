use std::io;
use std::sync::mpsc::{self, Receiver, Sender};

use super::{Error, Operation, Report, State};
use crate::files::ops;
use crate::worker::{Job, Message, Outbox, Stop, Throttle, Wake};

pub enum Event {
    Bytes { done: u64, total: u64 },
    Item(usize, State),
    Password { index: usize, wrong: bool },
}

pub type Finished = Result<String, Error>;

pub struct Task {
    job: Job<Event, Finished>,
    answers: Sender<Option<String>>,
}

impl Task {
    pub fn start(operation: Operation, wake: Wake) -> Self {
        let (answers, asked) = mpsc::channel();
        let crashed = crashed(&operation);
        let job = Job::spawn(
            "file-operation",
            wake,
            move |outbox, stop| {
                let mut worker = Worker {
                    outbox,
                    asked,
                    stop,
                    throttle: Throttle::default(),
                };
                work(&operation, &mut worker)
            },
            crashed,
        );
        Self { job, answers }
    }

    pub fn poll(&self) -> Vec<Message<Event, Finished>> {
        self.job.poll()
    }

    pub fn cancel(&self) {
        self.job.stop();
        let _ = self.answers.send(None);
    }

    pub fn answer(&self, password: Option<String>) {
        let _ = self.answers.send(password);
    }
}

struct Worker<'a> {
    outbox: &'a Outbox<Event, Finished>,
    asked: Receiver<Option<String>>,
    stop: &'a Stop,
    throttle: Throttle,
}

impl Report for Worker<'_> {
    fn bytes(&mut self, done: u64, total: u64) -> io::Result<()> {
        if self.stop.requested() {
            return Err(io::Error::other(ops::Cancelled));
        }
        if self.throttle.due() {
            self.outbox.send(Event::Bytes { done, total });
        }
        Ok(())
    }

    fn item(&mut self, index: usize, state: State) {
        self.outbox.send(Event::Item(index, state));
    }

    fn password(&mut self, index: usize, wrong: bool) -> Option<String> {
        if self.stop.requested() {
            return None;
        }
        self.outbox.send(Event::Password { index, wrong });
        let answer = self.asked.recv().ok().flatten();
        answer.filter(|_| !self.stop.requested())
    }

    fn stopped(&self) -> bool {
        self.stop.requested()
    }
}

fn crashed(operation: &Operation) -> impl FnOnce() -> Finished + Send + 'static {
    let (verb, subject) = (operation.verb(), operation.subject());
    move || {
        log::warn!("{verb} failed: crashed");
        Err(Error::Crashed { subject })
    }
}

fn work(operation: &Operation, worker: &mut Worker) -> Finished {
    let (verb, count) = (operation.verb(), operation.items().len());
    let items = if count == 1 { "item" } else { "items" };
    log::info!("{verb} {count} {items}");
    let result = operation.run(worker);
    match &result {
        Ok(_) => log::info!("{verb} finished"),
        Err(why) => log::warn!("{verb} failed: {}", why.nameless()),
    }
    result
}

#[cfg(test)]
mod tests;
