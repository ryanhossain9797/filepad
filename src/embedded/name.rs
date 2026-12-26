use std::io;
use std::path::{Path, PathBuf};
use std::time::Instant;

use egui::{Key, RichText, Ui};

use super::{Button, CANCEL, KEYBOARD};
use crate::files::ops::{self, NameError};
use crate::ui::widgets::Icon;
use crate::worker::{Job, Wake};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Rename,
    Create,
    Compress,
    Cancel,
    Keyboard,
}

pub const BACK: Control = Control::Cancel;

impl Control {
    pub fn button(self) -> Button {
        match self {
            Control::Rename => (Icon::Check, "Rename"),
            Control::Create => (Icon::Check, "Create"),
            Control::Compress => (Icon::Compress, "Compress"),
            Control::Cancel => CANCEL,
            Control::Keyboard => KEYBOARD,
        }
    }
}

pub enum Purpose {
    Rename { from: PathBuf, name: String },
    Label { label: String },
    NewFile,
    NewFolder,
    Compress { items: Vec<PathBuf>, title: String },
    Password { archive: PathBuf, reveal: bool },
}

pub struct NameApp {
    pub purpose: Purpose,
    pub dir: PathBuf,
    pub text: String,
    pub select_chars: Option<usize>,
    pub error: Option<String>,
    creating: Option<Creating>,
}

struct Creating {
    job: Job<(), Result<PathBuf, NameError>>,
    wanted: String,
    since: Instant,
}

impl NameApp {
    pub fn rename(from: PathBuf, name: String, is_file: bool) -> Self {
        let selected = match name.rsplit_once('.') {
            Some((stem, _)) if is_file && !stem.is_empty() => stem,
            _ => &name,
        };
        Self {
            select_chars: Some(selected.chars().count()),
            text: name.clone(),
            dir: from.parent().map_or_default(PathBuf::from),
            purpose: Purpose::Rename { from, name },
            error: None,
            creating: None,
        }
    }

    pub fn label(folder: PathBuf, label: String) -> Self {
        Self {
            select_chars: Some(label.chars().count()),
            text: label.clone(),
            dir: folder,
            purpose: Purpose::Label { label },
            error: None,
            creating: None,
        }
    }

    pub fn create(dir: PathBuf, folder: bool) -> Self {
        let (purpose, text) = if folder {
            (Purpose::NewFolder, "New folder")
        } else {
            (Purpose::NewFile, "New file.txt")
        };
        Self {
            select_chars: Some(selection(text, folder)),
            purpose,
            dir,
            text: text.to_owned(),
            error: None,
            creating: None,
        }
    }

    pub fn start_creating(&mut self, wake: Wake) {
        self.creating_with(wake, ops::create);
    }

    pub fn creating_with(
        &mut self,
        wake: Wake,
        create: impl FnOnce(&Path, &str, bool) -> Result<PathBuf, NameError> + Send + 'static,
    ) {
        if self.creating.is_some() {
            return;
        }
        let folder = matches!(self.purpose, Purpose::NewFolder);
        let (dir, wanted) = (self.dir.clone(), self.text.clone());
        let name = wanted.clone();
        let crashed = format!("Couldn't create {wanted}: creating it crashed");
        let job = Job::spawn(
            "name-create",
            wake,
            move |_, _| create(&dir, &name, folder),
            move || Err(NameError::Io(io::Error::other(crashed))),
        );
        self.error = None;
        self.creating = Some(Creating {
            job,
            wanted,
            since: Instant::now(),
        });
    }

    pub fn creating(&self) -> bool {
        self.creating.is_some()
    }

    pub fn note(&self) -> Option<String> {
        self.creating
            .as_ref()
            .filter(|creating| creating.since.elapsed() >= super::mover::SHOW_AFTER)
            .map(|creating| format!("Creating {}…", creating.wanted))
    }

    pub fn poll(&mut self) -> Option<(String, Result<PathBuf, NameError>)> {
        let result = self.creating.as_ref()?.job.result()?;
        let creating = self.creating.take()?;
        Some((creating.wanted, result))
    }

    pub fn edited(&mut self) {
        self.error = None;
    }

    pub fn compress(dir: PathBuf, items: Vec<PathBuf>, title: String, single_file: bool) -> Self {
        let base = match items.as_slice() {
            [one] => {
                let name = one
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                match name.rsplit_once('.') {
                    Some((stem, _)) if single_file && !stem.is_empty() => stem.to_owned(),
                    _ => name,
                }
            }
            _ => dir.file_name().map_or_else(
                || "Archive".to_owned(),
                |n| n.to_string_lossy().into_owned(),
            ),
        };
        Self {
            select_chars: Some(base.chars().count()),
            text: format!("{base}.zip"),
            purpose: Purpose::Compress { items, title },
            dir,
            error: None,
            creating: None,
        }
    }

    pub fn password(archive: PathBuf, wrong: bool) -> Self {
        Self {
            select_chars: None,
            text: String::new(),
            dir: archive.parent().map_or_default(PathBuf::from),
            error: wrong.then(|| "Wrong password, try again".to_owned()),
            purpose: Purpose::Password {
                archive,
                reveal: false,
            },
            creating: None,
        }
    }

    pub fn revealed(&self) -> bool {
        matches!(self.purpose, Purpose::Password { reveal: true, .. })
    }

    pub fn title(&self) -> String {
        match &self.purpose {
            Purpose::Rename { name, .. } => format!("Rename · {name}"),
            Purpose::Label { label, .. } => format!("Sidebar name · {label}"),
            Purpose::NewFile => format!("New file · {}", self.dir.display()),
            Purpose::NewFolder => format!("New folder · {}", self.dir.display()),
            Purpose::Compress { title, .. } => format!("Compress · {title}"),
            Purpose::Password { archive, .. } => format!(
                "Password · {}",
                archive.file_name().unwrap_or_default().display()
            ),
        }
    }

    pub fn controls(&self) -> &'static [Control] {
        match self.purpose {
            Purpose::Rename { .. } | Purpose::Label { .. } => {
                &[Control::Rename, Control::Cancel, Control::Keyboard]
            }
            Purpose::NewFile | Purpose::NewFolder => {
                &[Control::Create, Control::Cancel, Control::Keyboard]
            }
            Purpose::Compress { .. } => &[Control::Compress, Control::Cancel, Control::Keyboard],
            Purpose::Password { .. } => &[Control::Cancel],
        }
    }
}

pub fn name_field_id() -> egui::Id {
    egui::Id::unique("name-field")
}

pub fn name_field(ui: &mut Ui, rename: &mut NameApp) -> bool {
    let id = name_field_id();
    let mut cancelled = false;
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() * 0.25);
        let hidden = matches!(rename.purpose, Purpose::Password { reveal: false, .. });
        let response = ui.add(
            egui::TextEdit::singleline(&mut rename.text)
                .id(id)
                .password(hidden)
                .desired_width(ui.available_width().min(800.0))
                .font(egui::FontId::proportional(28.0)),
        );
        response.request_focus();
        if let Some(chars) = rename.select_chars.take()
            && let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), id)
        {
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::new(egui::text::CharIndex(0)),
                    egui::text::CCursor::new(egui::text::CharIndex(chars)),
                )));
            state.store(ui.ctx(), id);
        }
        if response.changed() {
            rename.edited();
        }
        cancelled = ui.input(|i| i.key_pressed(Key::Escape));
        ui.add_space(12.0);
        match &rename.purpose {
            Purpose::Rename { name, .. } => {
                ui.label(RichText::new(format!("Currently {name}")).weak());
            }
            Purpose::Label { .. } => {
                let hint = format!(
                    "The sidebar's name for {}. Leave it empty to use the folder's own name",
                    rename.dir.display()
                );
                ui.label(RichText::new(hint).weak());
            }
            Purpose::Password { archive, .. } => {
                let name = archive.file_name().unwrap_or_default().display();
                ui.label(RichText::new(format!("{name} is password-protected")).weak());
            }
            _ => {}
        }
        if let Some(error) = &rename.error {
            ui.add_space(6.0);
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
    });
    cancelled
}

fn selection(text: &str, folder: bool) -> usize {
    match text.rsplit_once('.') {
        Some((stem, _)) if !folder && !stem.is_empty() => stem,
        _ => text,
    }
    .chars()
    .count()
}

#[cfg(test)]
mod tests;
