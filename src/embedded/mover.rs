use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::{Button, CANCEL, CLOSE, KEYBOARD, NameApp, Purpose};
use crate::files::operation::{Error, Event, Operation, Refusal, State, Task};
use crate::ui::widgets::Icon;
use crate::worker::{Message, SHOW_AFTER, Wake};

const SPEED_WINDOW: Duration = Duration::from_secs(4);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Cancel,
    KeepGoing,
    Stop,
    Extract,
    Reveal,
    Conceal,
    Skip,
    Keyboard,
    Close,
}

impl Control {
    pub fn button(self) -> Button {
        match self {
            Control::Cancel => CANCEL,
            Control::KeepGoing => Button::new(Icon::Check, "Keep going"),
            Control::Stop => Button::new(Icon::Clear, "Stop"),
            Control::Extract => Button::new(Icon::Extract, "Extract"),
            Control::Reveal => Button::new(Icon::Reveal, "Show"),
            Control::Conceal => Button::new(Icon::Conceal, "Hide"),
            Control::Skip => Button::new(Icon::Back, "Skip"),
            Control::Keyboard => KEYBOARD,
            Control::Close => CLOSE,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Stay,
    Focus,
    Close,
    Keyboard,
}

pub enum Phase {
    Running,
    Confirming,
    Asking(NameApp),
    Stopping,
    Ended(String),
}

pub enum Ended {
    Done(String),
    Refused(Refusal),
}

pub struct Mover {
    pub title: String,
    verb: &'static str,
    moves: bool,
    task: Task,
    archives: Vec<PathBuf>,
    pub items: Vec<(String, State)>,
    bytes: (u64, u64),
    samples: VecDeque<(Instant, u64)>,
    started: Instant,
    pub phase: Phase,
}

impl Mover {
    pub fn start(operation: Operation, ctx: &egui::Context, wake: Wake) -> Self {
        let archives = match &operation {
            Operation::Extract { archives, .. } => archives.clone(),
            _ => Vec::new(),
        };
        let title = operation.title();
        let verb = operation.verb();
        let moves = matches!(operation, Operation::Move { .. });
        let items = operation
            .items()
            .into_iter()
            .map(|name| (name, State::Waiting))
            .collect();
        ctx.request_repaint_after(SHOW_AFTER);
        Self {
            title,
            verb,
            moves,
            task: Task::start(operation, wake),
            archives,
            items,
            bytes: (0, 0),
            samples: VecDeque::new(),
            started: Instant::now(),
            phase: Phase::Running,
        }
    }

    pub fn moved_any(&self) -> bool {
        self.moves
            && self.items.iter().any(|(_, state)| {
                matches!(
                    state,
                    State::Done | State::As(_) | State::Partly(_) | State::Interrupted(_)
                )
            })
    }

    pub fn shown(&self) -> bool {
        !matches!(self.phase, Phase::Running) || self.started.elapsed() >= SHOW_AFTER
    }

    pub fn working(&self) -> bool {
        !matches!(self.phase, Phase::Ended(_))
    }

    pub fn poll(&mut self) -> (bool, Option<Ended>) {
        let messages = self.task.poll();
        let took = !messages.is_empty();
        for message in messages {
            match message {
                Message::Progress(Event::Bytes { done, total }) => {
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
                Message::Progress(Event::Item(index, state)) => {
                    if let Some(item) = self.items.get_mut(index) {
                        item.1 = state;
                    }
                }
                Message::Progress(Event::Password { .. })
                    if matches!(self.phase, Phase::Stopping) => {}
                Message::Progress(Event::Password { index, wrong }) => {
                    let archive = self.archives.get(index).cloned().unwrap_or_default();
                    self.phase = Phase::Asking(NameApp::password(archive, wrong));
                }
                Message::Finished(Ok(text)) => return (took, Some(Ended::Done(text))),
                Message::Finished(Err(Error::Refused(refusal))) => {
                    self.phase = Phase::Ended(refusal.to_string());
                    return (took, Some(Ended::Refused(refusal)));
                }
                Message::Finished(Err(err)) => self.phase = Phase::Ended(err.to_string()),
            }
        }
        (took, None)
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

    pub fn run(&mut self, control: Control) -> Outcome {
        match control {
            Control::Cancel | Control::KeepGoing | Control::Skip | Control::Close => self.back(),
            Control::Stop => {
                self.stop();
                Outcome::Stay
            }
            Control::Extract => {
                self.answer(false);
                Outcome::Stay
            }
            Control::Reveal | Control::Conceal => {
                if let Phase::Asking(NameApp {
                    purpose: Purpose::Password { reveal, .. },
                    ..
                }) = &mut self.phase
                {
                    *reveal = control == Control::Reveal;
                }
                Outcome::Stay
            }
            Control::Keyboard => Outcome::Keyboard,
        }
    }

    pub fn back(&mut self) -> Outcome {
        match &self.phase {
            Phase::Running => self.phase = Phase::Confirming,
            Phase::Confirming => self.phase = Phase::Running,
            Phase::Asking(_) => self.answer(true),
            Phase::Stopping => {}
            Phase::Ended(_) => return Outcome::Close,
        }
        Outcome::Focus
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

    fn stop(&mut self) {
        self.task.cancel();
        self.phase = Phase::Stopping;
    }

    fn answer(&mut self, skip: bool) {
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
        fraction(self.bytes, self.items.iter().map(|(_, state)| state))
    }

    fn speed(&self) -> Option<f64> {
        let (first, last) = (self.samples.front()?, self.samples.back()?);
        let seconds = last.0.duration_since(first.0).as_secs_f64();
        (seconds >= 0.5).then(|| last.1.saturating_sub(first.1) as f64 / seconds)
    }

    fn finished(&self) -> usize {
        self.items.iter().filter(|(_, s)| is_finished(s)).count()
    }

    fn rate(&self) -> Option<(f64, Option<f64>)> {
        let speed = self.speed().filter(|_| self.working())?;
        let (done, total) = self.bytes;
        let left = (speed > 0.0 && total > done).then(|| (total - done) as f64 / speed);
        Some((speed, left))
    }
}

fn fraction<'a>((done, total): (u64, u64), states: impl Iterator<Item = &'a State> + Clone) -> f32 {
    let count = states.clone().count().max(1);
    if states
        .clone()
        .all(|state| matches!(state, State::Done | State::As(_)))
    {
        return 1.0;
    }
    if total > 0 {
        return (done as f32 / total as f32).min(1.0);
    }
    states.filter(|state| is_finished(state)).count() as f32 / count as f32
}

fn is_finished(state: &State) -> bool {
    matches!(
        state,
        State::Done
            | State::As(_)
            | State::Partly(_)
            | State::Interrupted(_)
            | State::Skipped(_)
            | State::Failed(_)
    )
}

mod view;

#[cfg(test)]
mod tests;
