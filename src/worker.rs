use std::panic::{self, AssertUnwindSafe};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

pub type Wake = Arc<dyn Fn() + Send + Sync>;

const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

pub enum Message<P, R> {
    Progress(P),
    Finished(R),
}

#[derive(Clone, Default)]
pub struct Stop(Arc<AtomicBool>);

impl Stop {
    pub fn request(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn requested(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

pub struct Outbox<P, R> {
    messages: Sender<Message<P, R>>,
    wake: Wake,
}

impl<P, R> Outbox<P, R> {
    #[cfg(test)]
    pub fn channel(wake: Wake) -> (Self, Receiver<Message<P, R>>) {
        let (messages, received) = mpsc::channel();
        (Self { messages, wake }, received)
    }

    pub fn send(&self, progress: P) {
        self.deliver(Message::Progress(progress));
    }

    fn deliver(&self, message: Message<P, R>) {
        let _ = self.messages.send(message);
        (self.wake)();
    }
}

pub struct Job<P, R> {
    messages: Receiver<Message<P, R>>,
    stop: Stop,
}

impl<P: Send + 'static, R: Send + 'static> Job<P, R> {
    pub fn spawn(
        name: &str,
        wake: Wake,
        work: impl FnOnce(&Outbox<P, R>, &Stop) -> R + Send + 'static,
        crashed: impl FnOnce() -> R + Send + 'static,
    ) -> Self {
        let (messages, received) = mpsc::channel();
        let stop = Stop::default();
        let outbox = Outbox { messages, wake };
        let asked = stop.clone();
        thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                let result = panic::catch_unwind(AssertUnwindSafe(|| work(&outbox, &asked)))
                    .unwrap_or_else(|_| crashed());
                outbox.deliver(Message::Finished(result));
            })
            .expect("failed to spawn a worker thread");
        Self {
            messages: received,
            stop,
        }
    }
}

impl<R> Job<(), R> {
    pub fn result(&self) -> Option<R> {
        self.poll().into_iter().find_map(|message| match message {
            Message::Finished(result) => Some(result),
            Message::Progress(()) => None,
        })
    }
}

impl<P, R> Job<P, R> {
    pub fn poll(&self) -> Vec<Message<P, R>> {
        self.messages.try_iter().collect()
    }

    pub fn stop(&self) {
        self.stop.request();
    }
}

pub const SHOW_AFTER: Duration = Duration::from_millis(150);

pub struct Pending<R> {
    job: Job<(), R>,
    since: Instant,
}

impl<R: Send + 'static> Pending<R> {
    pub fn spawn(
        name: &str,
        wake: Wake,
        work: impl FnOnce(&Stop) -> R + Send + 'static,
        crashed: impl FnOnce() -> R + Send + 'static,
    ) -> Self {
        Self {
            job: Job::spawn(name, wake, move |_, stop| work(stop), crashed),
            since: Instant::now(),
        }
    }
}

impl<R> Pending<R> {
    pub fn result(&self) -> Option<R> {
        self.job.result()
    }

    pub fn shown(&self) -> bool {
        self.since.elapsed() >= SHOW_AFTER
    }

    pub fn stop(&self) {
        self.job.stop();
    }
}

#[derive(Default)]
pub struct Throttle {
    last: Option<Instant>,
}

impl Throttle {
    pub fn due(&mut self) -> bool {
        if self
            .last
            .is_some_and(|last| last.elapsed() < PROGRESS_INTERVAL)
        {
            return false;
        }
        self.last = Some(Instant::now());
        true
    }
}

#[cfg(test)]
mod tests;
