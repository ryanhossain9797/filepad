use std::path::PathBuf;

use egui::{RichText, Ui};

use super::Control;
use crate::ui::widgets;
use crate::update::{OWN, RELEASES, Release};

pub struct Updater {
    pub release: Release,
    pub target: Option<PathBuf>,
    pub skipped: bool,
    pub installed: bool,
}

impl Updater {
    pub fn controls(&self) -> &'static [Control] {
        match (self.installed, self.target.is_some(), self.skipped) {
            (true, _, _) => &[Control::Restart, Control::Later],
            (false, true, false) => &[Control::Update, Control::SkipVersion, Control::Close],
            (false, true, true) => &[Control::Update, Control::Unskip, Control::Close],
            (false, false, false) => &[Control::SkipVersion, Control::Close],
            (false, false, true) => &[Control::Unskip, Control::Close],
        }
    }

    pub fn title(&self) -> String {
        format!("Updates · Filepad {}", self.release.version)
    }

    pub fn lines(&self) -> (String, String, Vec<String>) {
        let version = &self.release.version;
        if self.installed {
            return (
                format!("Filepad {version} is installed"),
                format!("This is still Filepad {OWN} until it restarts"),
                vec!["Restart closes Filepad and starts the new version".to_owned()],
            );
        }
        let mut notes = Vec::new();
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

    pub fn show(&self, ui: &mut Ui) {
        let (headline, sub, notes) = self.lines();
        widgets::card(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_height(ui.available_height());
            ui.vertical_centered(|ui| {
                ui.add_space((ui.available_height() * 0.25).max(16.0));
                ui.label(RichText::new(headline).size(28.0).strong());
                ui.add_space(6.0);
                ui.label(RichText::new(sub).weak());
                ui.add_space(20.0);
                ui.set_max_width(ui.available_width().min(720.0));
                for note in notes {
                    ui.label(note);
                    ui.add_space(8.0);
                }
            });
        });
    }
}

#[cfg(test)]
mod tests;
