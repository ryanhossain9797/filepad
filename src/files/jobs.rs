mod job;

use std::io;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

pub use self::job::{Error, Job, Locked};
use crate::files::ops;

const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

enum Event {
    Claimed(PathBuf),
    Progress { done: u64, total: u64 },
    Finished(Finished),
}

pub struct Finished {
    pub result: Result<String, Error>,
    pub locked: Vec<Locked>,
}

pub struct Status {
    pub text: String,
    pub fraction: Option<f32>,
}

struct Pending {
    paths: Vec<PathBuf>,
    text: String,
    cancel: Arc<AtomicBool>,
}

pub struct Jobs {
    submit: Sender<(Job, Arc<AtomicBool>)>,
    events: Receiver<Event>,
    pending: Vec<Pending>,
    progress: Option<(u64, u64)>,
}

impl Jobs {
    pub fn spawn(ctx: egui::Context) -> Self {
        let (submit, jobs) = mpsc::channel::<(Job, Arc<AtomicBool>)>();
        let (events_tx, events) = mpsc::channel();
        thread::Builder::new()
            .name("file-jobs".into())
            .spawn(move || {
                for (job, cancel) in jobs {
                    let cancelled = || cancel.load(Ordering::Relaxed);
                    let mut locked = Vec::new();
                    let result = if cancelled() {
                        Err(job.cancelled())
                    } else {
                        let mut last_report = Instant::now();
                        let result = guarded(&job.subject(), || {
                            let claim = &mut |path: &Path| {
                                let _ = events_tx.send(Event::Claimed(path.to_path_buf()));
                                ctx.request_repaint();
                            };
                            let report = &mut |done: u64, total: u64| {
                                if cancelled() {
                                    return Err(io::Error::other(ops::Cancelled));
                                }
                                if last_report.elapsed() >= PROGRESS_INTERVAL {
                                    last_report = Instant::now();
                                    let _ = events_tx.send(Event::Progress { done, total });
                                    ctx.request_repaint();
                                }
                                Ok(())
                            };
                            job.run(claim, report, &mut locked)
                        });
                        if cancelled() {
                            locked.clear();
                        }
                        match result {
                            Err(_) if cancelled() => Err(job.cancelled()),
                            result => result,
                        }
                    };
                    let _ = events_tx.send(Event::Finished(Finished { result, locked }));
                    ctx.request_repaint();
                }
            })
            .expect("failed to spawn job worker");
        Self {
            submit,
            events,
            pending: Vec::new(),
            progress: None,
        }
    }

    #[cfg(test)]
    pub fn without_worker() -> Self {
        let (submit, _) = mpsc::channel();
        let (_, events) = mpsc::channel();
        Self {
            submit,
            events,
            pending: Vec::new(),
            progress: None,
        }
    }

    pub fn submit(&mut self, job: Job) {
        let cancel = Arc::new(AtomicBool::new(false));
        self.pending.push(Pending {
            paths: job.paths(),
            text: job.running_text(),
            cancel: Arc::clone(&cancel),
        });
        let _ = self.submit.send((job, cancel));
    }

    pub fn cancel(&self) {
        if let Some(running) = self.pending.first() {
            running.cancel.store(true, Ordering::Relaxed);
        }
    }

    pub fn cancel_all(&self) {
        for job in &self.pending {
            job.cancel.store(true, Ordering::Relaxed);
        }
    }

    pub fn queued(&self) -> usize {
        self.pending.len().saturating_sub(1)
    }

    pub fn poll(&mut self) -> Vec<Finished> {
        let mut finished = Vec::new();
        for event in self.events.try_iter() {
            match event {
                Event::Claimed(path) => {
                    if let Some(running) = self.pending.first_mut() {
                        running.paths.push(path);
                    }
                }
                Event::Progress { done, total } => self.progress = Some((done, total)),
                Event::Finished(done) => {
                    if !self.pending.is_empty() {
                        self.pending.remove(0);
                    }
                    self.progress = None;
                    finished.push(done);
                }
            }
        }
        finished
    }

    pub fn is_busy(&self) -> bool {
        !self.pending.is_empty()
    }

    pub fn is_pending(&self, path: &Path) -> bool {
        self.pending_paths()
            .any(|p| p.starts_with(path) || path.starts_with(p))
    }

    pub fn is_inside_pending(&self, dir: &Path) -> bool {
        self.pending_paths().any(|p| dir.starts_with(p))
    }

    fn pending_paths(&self) -> impl Iterator<Item = &PathBuf> {
        self.pending.iter().flat_map(|job| &job.paths)
    }

    pub fn status(&self) -> Option<Status> {
        let running = self.pending.first()?;
        let text = if running.cancel.load(Ordering::Relaxed) {
            format!("Stopping: {}", running.text)
        } else {
            running.text.clone()
        };
        let text = match self.queued() {
            0 => text,
            queued => format!("{text} (+{queued} queued)"),
        };
        let fraction = self
            .progress
            .filter(|&(_, total)| total > 0)
            .map(|(done, total)| (done as f32 / total as f32).min(1.0));
        Some(Status { text, fraction })
    }
}

fn guarded(subject: &str, run: impl FnOnce() -> Result<String, Error>) -> Result<String, Error> {
    panic::catch_unwind(AssertUnwindSafe(run)).unwrap_or_else(|_| {
        Err(Error::Crashed {
            subject: subject.to_owned(),
        })
    })
}

#[cfg(test)]
mod tests;
