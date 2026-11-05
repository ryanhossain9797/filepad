use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::{Color32, RichText, Ui};

use super::{Control, NameApp};
use crate::files::entries::format_size;
use crate::files::operation::{Event, Operation, State, Task};
use crate::ui::widgets;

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
            Phase::Confirming => &[Control::Stop, Control::KeepGoing],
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
        let (done, total) = self.bytes;
        if total > 0 {
            return (done as f32 / total as f32).min(1.0);
        }
        let finished = self.items.iter().filter(|(_, s)| is_finished(s)).count();
        finished as f32 / self.items.len().max(1) as f32
    }

    fn speed(&self) -> Option<f64> {
        let (first, last) = (self.samples.front()?, self.samples.back()?);
        let seconds = last.0.duration_since(first.0).as_secs_f64();
        (seconds >= 0.5).then(|| last.1.saturating_sub(first.1) as f64 / seconds)
    }

    pub fn summary(&self) -> String {
        let (done, total) = self.bytes;
        let finished = self.items.iter().filter(|(_, s)| is_finished(s)).count();
        let mut parts = Vec::new();
        if total > 0 {
            parts.push(format!("{} of {}", format_size(done), format_size(total)));
        }
        parts.push(format!("{finished} of {} items", self.items.len()));
        if let Some(speed) = self.speed().filter(|_| self.working()) {
            parts.push(format!("{}/s", format_size(speed as u64)));
            if speed > 0.0 && total > done {
                parts.push(time_left((total - done) as f64 / speed));
            }
        }
        parts.join(" · ")
    }

    pub fn show(&self, ui: &mut Ui) {
        widgets::card(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_height(ui.available_height());
            ui.add_space(8.0);
            ui.add(
                egui::ProgressBar::new(self.fraction())
                    .show_percentage()
                    .desired_height(20.0),
            );
            ui.add_space(10.0);
            ui.label(RichText::new(self.summary()).size(18.0));
            if let Some((name, _)) = self.items.iter().find(|(_, s)| *s == State::Working) {
                let weak = ui.visuals().weak_text_color();
                ui.label(RichText::new(format!("Now: {name}")).color(weak));
            }
            ui.add_space(14.0);
            self.list(ui);
        });
    }

    fn list(&self, ui: &mut Ui) {
        let row = ui.text_style_height(&egui::TextStyle::Body) + 8.0;
        let name_width = (ui.available_width() * 0.4).min(420.0);
        egui::ScrollArea::vertical().auto_shrink(false).show_rows(
            ui,
            row,
            self.items.len(),
            |ui, rows| {
                for (name, state) in &self.items[rows] {
                    let (text, color) = self.describe(ui, state);
                    ui.horizontal(|ui| {
                        ui.allocate_ui_with_layout(
                            egui::vec2(name_width, row),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.set_min_width(name_width);
                                ui.add(egui::Label::new(name.as_str()).truncate());
                            },
                        );
                        ui.add_space(12.0);
                        ui.add(egui::Label::new(RichText::new(text).color(color)).truncate());
                    });
                }
            },
        );
    }

    fn describe(&self, ui: &Ui, state: &State) -> (String, Color32) {
        let visuals = ui.visuals();
        let ended = !self.working();
        match state {
            State::Waiting if ended => ("Not done".to_owned(), visuals.weak_text_color()),
            State::Waiting => ("Waiting".to_owned(), visuals.weak_text_color()),
            State::Working => ("In progress".to_owned(), visuals.strong_text_color()),
            State::Done => ("Done".to_owned(), visuals.text_color()),
            State::As(name) => (format!("Done, as {name}"), visuals.text_color()),
            State::Locked => ("Needs a password".to_owned(), visuals.warn_fg_color),
            State::Skipped(why) => (format!("Skipped: {why}"), visuals.warn_fg_color),
            State::Failed(why) => (format!("Failed: {why}"), visuals.error_fg_color),
        }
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
        0..60 => format!("{seconds} s left"),
        60..3600 => format!("about {} min left", seconds.div_ceil(60)),
        _ => format!(
            "about {} h {} min left",
            seconds / 3600,
            seconds % 3600 / 60
        ),
    }
}

#[cfg(test)]
mod tests;
