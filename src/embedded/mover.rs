use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::{Control, NameApp};
use crate::files::operation::{Event, Operation, State, Task};

pub const SHOW_AFTER: Duration = Duration::from_millis(150);
const SPEED_WINDOW: Duration = Duration::from_secs(4);

pub enum Phase {
    Running,
    Confirming,
    Asking(NameApp),
    Stopping,
    Ended(String),
}

pub struct Mover {
    pub title: String,
    verb: &'static str,
    task: Task,
    archives: Vec<PathBuf>,
    pub items: Vec<(String, State)>,
    bytes: (u64, u64),
    samples: VecDeque<(Instant, u64)>,
    started: Instant,
    pub phase: Phase,
}

impl Mover {
    pub fn start(operation: Operation, ctx: &egui::Context) -> Self {
        let archives = match &operation {
            Operation::Extract { archives, .. } => archives.clone(),
            _ => Vec::new(),
        };
        let title = operation.title();
        let verb = operation.verb();
        let items = operation
            .items()
            .into_iter()
            .map(|name| (name, State::Waiting))
            .collect();
        ctx.request_repaint_after(SHOW_AFTER);
        Self {
            title,
            verb,
            task: Task::start(operation, ctx.clone()),
            archives,
            items,
            bytes: (0, 0),
            samples: VecDeque::new(),
            started: Instant::now(),
            phase: Phase::Running,
        }
    }

    pub fn shown(&self) -> bool {
        !matches!(self.phase, Phase::Running) || self.started.elapsed() >= SHOW_AFTER
    }

    pub fn working(&self) -> bool {
        !matches!(self.phase, Phase::Ended(_))
    }

    pub fn poll(&mut self) -> Option<String> {
        for event in self.task.poll() {
            match event {
                Event::Bytes { done, total } => {
                    let now = Instant::now();
                    self.bytes = (done, total);
                    self.samples.push_back((now, done));
                    while self
                        .samples
                        .front()
                        .is_some_and(|(at, _)| now.duration_since(*at) > SPEED_WINDOW)
                    {
                        self.samples.pop_front();
                    }
                }
                Event::Item(index, state) => {
                    if let Some(item) = self.items.get_mut(index) {
                        item.1 = state;
                    }
                }
                Event::Password { .. } if matches!(self.phase, Phase::Stopping) => {}
                Event::Password { index, wrong } => {
                    let archive = self.archives.get(index).cloned().unwrap_or_default();
                    self.phase = Phase::Asking(NameApp::password(archive, wrong));
                }
                Event::Finished(Ok(text)) => return Some(text),
                Event::Finished(Err(err)) => self.phase = Phase::Ended(err.to_string()),
            }
        }
        None
    }

    pub fn controls(&self) -> &'static [Control] {
        match &self.phase {
            Phase::Running => &[Control::Cancel],
            Phase::Confirming => &[Control::KeepGoing, Control::Stop],
            Phase::Asking(name) if name.revealed() => &[
                Control::Extract,
                Control::Conceal,
                Control::Skip,
                Control::Keyboard,
            ],
            Phase::Asking(_) => &[
                Control::Extract,
                Control::Reveal,
                Control::Skip,
                Control::Keyboard,
            ],
            Phase::Stopping => &[],
            Phase::Ended(_) => &[Control::Close],
        }
    }

    pub fn question(&self) -> Option<String> {
        match &self.phase {
            Phase::Confirming => Some(format!(
                "Stop {}? What's already done stays done",
                self.verb
            )),
            Phase::Stopping => Some(format!("Stopping {}…", self.verb)),
            Phase::Ended(why) => Some(why.clone()),
            _ => None,
        }
    }

    pub fn ask_to_cancel(&mut self) {
        if matches!(self.phase, Phase::Running) {
            self.phase = Phase::Confirming;
        }
    }

    pub fn keep_going(&mut self) {
        if matches!(self.phase, Phase::Confirming) {
            self.phase = Phase::Running;
        }
    }

    pub fn stop(&mut self) {
        self.task.cancel();
        self.phase = Phase::Stopping;
    }

    pub fn answer(&mut self, skip: bool) {
        if let Phase::Asking(name) = &self.phase {
            let password = (!skip).then(|| name.text.clone());
            self.task.answer(password);
            self.phase = Phase::Running;
        }
    }

    pub fn is_asking(&self) -> bool {
        matches!(self.phase, Phase::Asking(_))
    }

    pub fn asking(&mut self) -> Option<&mut NameApp> {
        match &mut self.phase {
            Phase::Asking(name) => Some(name),
            _ => None,
        }
    }

    pub fn fraction(&self) -> f32 {
        if self.finished() == self.items.len() {
            return 1.0;
        }
        let (done, total) = self.bytes;
        if total > 0 {
            return (done as f32 / total as f32).min(1.0);
        }
        self.finished() as f32 / self.items.len().max(1) as f32
    }

    fn speed(&self) -> Option<f64> {
        let (first, last) = (self.samples.front()?, self.samples.back()?);
        let seconds = last.0.duration_since(first.0).as_secs_f64();
        (seconds >= 0.5).then(|| last.1.saturating_sub(first.1) as f64 / seconds)
    }

    fn finished(&self) -> usize {
        self.items.iter().filter(|(_, s)| is_finished(s)).count()
    }

    fn rate(&self) -> Option<(f64, Option<String>)> {
        let speed = self.speed().filter(|_| self.working())?;
        let (done, total) = self.bytes;
        let left = (speed > 0.0 && total > done).then(|| time_left((total - done) as f64 / speed));
        Some((speed, left))
    }
}

fn is_finished(state: &State) -> bool {
    matches!(
        state,
        State::Done | State::As(_) | State::Skipped(_) | State::Failed(_)
    )
}

fn time_left(seconds: f64) -> String {
    let seconds = seconds.ceil() as u64;
    match seconds {
        0..60 => format!("{seconds} s"),
        60..3600 => format!("about {} min", seconds.div_ceil(60)),
        _ => format!("about {} h {} min", seconds / 3600, seconds % 3600 / 60),
    }
}

mod view;

#[cfg(test)]
mod tests;
