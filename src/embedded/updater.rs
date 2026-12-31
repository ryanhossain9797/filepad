use std::path::PathBuf;

use egui::{Align, Label, Layout, RichText, Sense, Ui, vec2};

use super::{Button, CANCEL, CLOSE, wake};
use crate::files::entries::format_size;
use crate::ui::widgets::{self, Icon};
use crate::update::install::{self, Install};
use crate::update::{OWN, RELEASES, Release};
use crate::worker::Message;

const COLUMN: f32 = 640.0;
const RING: f32 = 200.0;
const RING_SMALLEST: f32 = 120.0;

pub enum Phase {
    Offer,
    Updating {
        job: Install,
        bytes: (u64, u64),
        stopping: bool,
    },
    Failed(String),
    Installed,
}

pub enum Finished {
    Installed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Update,
    SkipVersion,
    Unskip,
    Close,
    Cancel,
    Restart,
    Later,
}

impl Control {
    pub fn button(self) -> Button {
        match self {
            Control::Update => Button::new(Icon::Extract, "Update"),
            Control::SkipVersion => Button::new(Icon::Clear, "Skip this version"),
            Control::Unskip => Button::new(Icon::Check, "Stop skipping"),
            Control::Close => CLOSE,
            Control::Cancel => CANCEL,
            Control::Restart => Button::new(Icon::Rotate, "Restart"),
            Control::Later => Button::new(Icon::Back, "Later"),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Stay,
    Focus,
    Skip(Option<String>),
    Restart,
    Close,
}

pub struct Updater {
    pub release: Release,
    pub target: Option<PathBuf>,
    pub skipped: bool,
    pub phase: Phase,
}

impl Updater {
    pub fn controls(&self) -> &'static [Control] {
        let target = self.target.is_some();
        match &self.phase {
            Phase::Installed => &[Control::Restart, Control::Later],
            Phase::Updating {
                stopping: false, ..
            } => &[Control::Cancel],
            Phase::Updating { stopping: true, .. } => &[],
            Phase::Offer | Phase::Failed(_) if target && self.skipped => {
                &[Control::Update, Control::Unskip, Control::Close]
            }
            Phase::Offer | Phase::Failed(_) if target => {
                &[Control::Update, Control::SkipVersion, Control::Close]
            }
            _ if self.skipped => &[Control::Unskip, Control::Close],
            _ => &[Control::SkipVersion, Control::Close],
        }
    }

    pub fn title(&self) -> String {
        format!("Updates · Filepad {}", self.release.version)
    }

    pub fn hint(&self) -> &'static str {
        match self.phase {
            Phase::Updating {
                stopping: false, ..
            } => "A  Select    B  Cancel",
            Phase::Updating { stopping: true, .. } => "",
            Phase::Installed => "A  Select    B  Later",
            Phase::Offer | Phase::Failed(_) => "A  Select    B  Close",
        }
    }

    pub fn run(&mut self, control: Control, ctx: &egui::Context) -> Outcome {
        match control {
            Control::Update => {
                self.start(ctx);
                Outcome::Focus
            }
            Control::SkipVersion | Control::Unskip => {
                self.skipped = control == Control::SkipVersion;
                Outcome::Skip(self.skipped.then(|| self.release.version.clone()))
            }
            Control::Close | Control::Cancel => self.back(),
            Control::Restart => Outcome::Restart,
            Control::Later => Outcome::Close,
        }
    }

    pub fn back(&mut self) -> Outcome {
        if self.updating() {
            self.cancel();
            Outcome::Stay
        } else {
            Outcome::Close
        }
    }

    pub fn updating(&self) -> bool {
        matches!(self.phase, Phase::Updating { .. })
    }

    pub(super) fn start(&mut self, ctx: &egui::Context) {
        let Some(target) = self.target.clone() else {
            return;
        };
        self.phase = Phase::Updating {
            job: install::start(self.release.clone(), target, wake(ctx)),
            bytes: (0, 0),
            stopping: false,
        };
    }

    fn cancel(&mut self) {
        if let Phase::Updating { job, stopping, .. } = &mut self.phase {
            job.stop();
            *stopping = true;
        }
    }

    pub fn poll(&mut self) -> (bool, Option<Finished>) {
        let Phase::Updating { job, bytes, .. } = &mut self.phase else {
            return (false, None);
        };
        let messages = job.poll();
        let took = !messages.is_empty();
        for message in messages {
            match message {
                Message::Progress(progress) => *bytes = progress,
                Message::Finished(Ok(())) => {
                    self.phase = Phase::Installed;
                    return (took, Some(Finished::Installed));
                }
                Message::Finished(Err(why)) if why.is_cancelled() => {
                    self.phase = Phase::Offer;
                    break;
                }
                Message::Finished(Err(why)) => {
                    self.phase = Phase::Failed(why.to_string());
                    break;
                }
            }
        }
        (took, None)
    }

    pub fn lines(&self) -> (String, String, Vec<String>) {
        let version = &self.release.version;
        match &self.phase {
            Phase::Installed => (
                format!("Filepad {version} is installed"),
                format!("This is still Filepad {OWN} until it restarts"),
                vec!["Restart closes Filepad and starts the new version".to_owned()],
            ),
            Phase::Updating { stopping: true, .. } => (
                format!("Stopping the update to {version}…"),
                format!("Filepad {OWN} stays unless the download was already checked"),
                Vec::new(),
            ),
            Phase::Updating { bytes, .. } => (
                format!("Updating to Filepad {version}"),
                progress(*bytes),
                vec![
                    "Filepad stays as it is if you cancel before the download is checked"
                        .to_owned(),
                ],
            ),
            Phase::Offer | Phase::Failed(_) => {
                let mut notes = Vec::new();
                if let Phase::Failed(why) = &self.phase {
                    notes.push(format!("Couldn't update: {why}"));
                }
                match &self.target {
                    Some(target) => notes.push(format!(
                        "Update downloads it from GitHub, checks its signature and that it starts, then replaces {}. Settings and sidebar folders stay",
                        target.file_name().unwrap_or_default().display()
                    )),
                    None => notes.push(format!(
                        "Filepad isn't running from an AppImage, so it can't replace itself. Download it from {RELEASES}"
                    )),
                }
                if self.skipped {
                    notes.push("You skipped this version, so it shows no dot".to_owned());
                }
                (
                    format!("Filepad {version} is out"),
                    format!("You have {OWN}"),
                    notes,
                )
            }
        }
    }

    pub fn show(&self, ui: &mut Ui) {
        let (headline, sub, notes) = self.lines();
        let failed = matches!(self.phase, Phase::Failed(_));
        widgets::card(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_height(ui.available_height());
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space((ui.available_height() * 0.12).max(16.0));
                        ui.label(RichText::new(headline).size(28.0).strong());
                        ui.add_space(6.0);
                        ui.label(RichText::new(sub).weak());
                        ui.add_space(20.0);
                        let width = ui.available_width().min(COLUMN);
                        column(ui, width, Align::Center, |ui| {
                            if let Phase::Updating {
                                bytes, stopping, ..
                            } = &self.phase
                            {
                                ring(ui, *bytes, *stopping);
                                ui.add_space(20.0);
                            }
                            for (i, note) in notes.into_iter().enumerate() {
                                let text = RichText::new(note);
                                let text = if failed && i == 0 {
                                    text.color(widgets::CORAL)
                                } else {
                                    text
                                };
                                ui.add(Label::new(text).wrap());
                                ui.add_space(8.0);
                            }
                        });
                        if self.release.highlights.is_empty() {
                            return;
                        }
                        ui.add_space(16.0);
                        column(ui, width, Align::Min, |ui| {
                            ui.label(RichText::new("What's new").strong());
                            ui.add_space(6.0);
                            for highlight in &self.release.highlights {
                                ui.add(Label::new(format!("•  {highlight}")).wrap());
                                ui.add_space(6.0);
                            }
                        });
                    });
                });
        });
    }
}

fn column(ui: &mut Ui, width: f32, align: Align, contents: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(align), |ui| {
        ui.set_width(width);
        contents(ui);
    });
}

fn fraction((done, total): (u64, u64)) -> f32 {
    if total == 0 {
        0.0
    } else {
        (done as f32 / total as f32).min(1.0)
    }
}

fn ring(ui: &mut Ui, bytes: (u64, u64), stopping: bool) {
    let size = (ui.ctx().content_rect().height() * 0.25).clamp(RING_SMALLEST, RING);
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    let color = if stopping {
        ui.visuals().weak_text_color()
    } else {
        widgets::ring_accent(ui.visuals())
    };
    widgets::progress_ring(ui, rect, fraction(bytes), color, amount(bytes).as_deref());
}

fn amount((done, total): (u64, u64)) -> Option<String> {
    (total > 0).then(|| format!("{} of {}", format_size(done), format_size(total)))
}

fn progress((done, total): (u64, u64)) -> String {
    if total == 0 {
        "Starting…".to_owned()
    } else if done >= total {
        "Checking the download…".to_owned()
    } else {
        "Downloading…".to_owned()
    }
}

#[cfg(test)]
mod tests;
