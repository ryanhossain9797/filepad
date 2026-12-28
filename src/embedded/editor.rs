use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use egui::Ui;

use super::{Button, CANCEL, CLOSE, KEYBOARD, Quit};
use crate::embedded::typing;
use crate::files::ops;
use crate::platform::clipboard::Clipboard;
use crate::platform::fs as native;
use crate::ui::keyboard::Meta;
use crate::ui::widgets::Icon;
use crate::worker::{Job, Pending, SHOW_AFTER, Wake};

const MAX_SIZE: u64 = 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Save,
    Close,
    Keyboard,
    Discard,
    Cancel,
    Reload,
    Overwrite,
}

impl Control {
    pub fn button(self) -> Button {
        match self {
            Control::Save => (Icon::Save, "Save"),
            Control::Close => CLOSE,
            Control::Keyboard => KEYBOARD,
            Control::Discard => (Icon::Clear, "Discard"),
            Control::Cancel => CANCEL,
            Control::Reload => (Icon::Restore, "Reload"),
            Control::Overwrite => (Icon::Save, "Overwrite"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closing {
    Screen,
    Quit,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Stay,
    Opened,
    Saved(String),
    Failed(String),
    Busy(String),
    Unopened(String),
    Asked,
    Resumed,
    Close {
        closing: Closing,
        saved: Option<String>,
    },
    Keyboard,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0} isn't a file")]
    NotAFile(String),
    #[error("{0} is too large to edit (the limit is 1 MB)")]
    TooLarge(String),
    #[error("{0} isn't a text file")]
    NotText(String),
    #[error("{0} changed on disk since it was opened")]
    Changed(String),
    #[error("{0} is read-only")]
    ReadOnly(String),
    #[error("Couldn't save {name}: {source}")]
    Save { name: String, source: io::Error },
    #[error(transparent)]
    Io(#[from] io::Error),
}

pub struct Loaded {
    text: String,
    crlf: bool,
    read_only: bool,
    baseline: Vec<u8>,
}

pub struct Draft {
    path: PathBuf,
    name: String,
    contents: Vec<u8>,
    baseline: Vec<u8>,
    overwrite: bool,
}

pub trait Disk: Send + Sync {
    fn load(&self, path: &Path, name: &str) -> Result<Loaded, Error>;
    fn write(&self, draft: &Draft) -> Result<(), Error>;
}

pub struct Files;

impl Disk for Files {
    fn load(&self, path: &Path, name: &str) -> Result<Loaded, Error> {
        load(path, name)
    }

    fn write(&self, draft: &Draft) -> Result<(), Error> {
        write(draft)
    }
}

pub fn load(path: &Path, name: &str) -> Result<Loaded, Error> {
    let meta = fs::metadata(path)?;
    if !meta.is_file() {
        return Err(Error::NotAFile(name.to_owned()));
    }
    if meta.len() > MAX_SIZE {
        return Err(Error::TooLarge(name.to_owned()));
    }
    let baseline = fs::read(path)?;
    let Ok(text) = String::from_utf8(baseline.clone()) else {
        return Err(Error::NotText(name.to_owned()));
    };
    let crlf = text.contains("\r\n") && text.matches("\r\n").count() == text.matches('\n').count();
    let text = if crlf {
        text.replace("\r\n", "\n")
    } else {
        text
    };
    Ok(Loaded {
        text,
        crlf,
        read_only: !native::writable(path),
        baseline,
    })
}

/// The bytes a draft is saved as: LF text goes back to CRLF when the file was CRLF.
fn encoded(text: &str, crlf: bool) -> Vec<u8> {
    if crlf {
        text.replace('\n', "\r\n").into_bytes()
    } else {
        text.as_bytes().to_vec()
    }
}

/// Whether the file on disk still holds exactly `baseline`. Reads at most one byte
/// past the baseline, so a larger file is a change without reading it all.
fn unchanged_since(target: &Path, baseline: &[u8]) -> io::Result<bool> {
    let mut current = Vec::with_capacity(baseline.len() + 1);
    fs::File::open(target)?
        .take(baseline.len() as u64 + 1)
        .read_to_end(&mut current)?;
    Ok(current == baseline)
}

pub fn write(draft: &Draft) -> Result<(), Error> {
    if !native::writable(&draft.path) {
        return Err(Error::ReadOnly(draft.name.clone()));
    }
    let target = fs::canonicalize(&draft.path)?;
    let permissions = fs::metadata(&target)?.permissions();
    if !draft.overwrite {
        let same = unchanged_since(&target, &draft.baseline).map_err(|source| Error::Save {
            name: draft.name.clone(),
            source,
        })?;
        if !same {
            return Err(Error::Changed(draft.name.clone()));
        }
    }
    ops::replace_via_part(&target, |part| {
        let mut file = OpenOptions::new().write(true).create_new(true).open(part)?;
        file.write_all(&draft.contents)?;
        file.sync_all()?;
        fs::set_permissions(part, permissions)
    })
    .map_err(|source| Error::Save {
        name: draft.name.clone(),
        source,
    })?;
    ops::sync_folder_of(&target);
    Ok(())
}

struct Saving {
    job: Job<(), Result<(), Error>>,
    text: String,
    bytes: Vec<u8>,
}

pub struct Editor {
    pub path: PathBuf,
    pub name: String,
    text: String,
    saved: String,
    baseline: Vec<u8>,
    conflict: bool,
    crlf: bool,
    read_only: bool,
    loaded: bool,
    closing: Option<Closing>,
    opening: Option<Pending<Result<Loaded, Error>>>,
    saving: Option<Saving>,
    disk: Arc<dyn Disk>,
    wake: Wake,
    top: f32,
    cursor_to_start: bool,
}

impl Editor {
    pub fn open_with(
        path: &Path,
        name: String,
        ctx: &egui::Context,
        disk: Arc<dyn Disk>,
        wake: Wake,
    ) -> Self {
        ctx.request_repaint_after(SHOW_AFTER);
        Self::open_on(path, name, disk, wake)
    }

    fn open_on(path: &Path, name: String, disk: Arc<dyn Disk>, wake: Wake) -> Self {
        let (from, called, reader) = (path.to_path_buf(), name.clone(), Arc::clone(&disk));
        let crashed = format!("Couldn't open {name}: reading it crashed");
        let opening = Pending::spawn(
            "editor-open",
            Arc::clone(&wake),
            move |_| reader.load(&from, &called),
            move || Err(Error::Io(io::Error::other(crashed))),
        );
        Self {
            path: path.to_path_buf(),
            name,
            text: String::new(),
            saved: String::new(),
            baseline: Vec::new(),
            conflict: false,
            crlf: false,
            read_only: false,
            loaded: false,
            closing: None,
            opening: Some(opening),
            saving: None,
            disk,
            wake,
            top: 0.0,
            cursor_to_start: true,
        }
    }

    #[cfg(test)]
    pub fn set_disk(&mut self, disk: Arc<dyn Disk>) {
        self.disk = disk;
    }

    pub fn poll(&mut self) -> Option<Outcome> {
        if let Some(opening) = &self.opening {
            let loaded = opening.result()?;
            self.opening = None;
            let reloading = self.loaded;
            return match loaded {
                Ok(loaded) => {
                    self.saved.clone_from(&loaded.text);
                    self.baseline = loaded.baseline;
                    self.text = loaded.text;
                    self.crlf = loaded.crlf;
                    self.read_only = loaded.read_only;
                    self.loaded = true;
                    if reloading {
                        self.conflict = false;
                        self.closing = None;
                        Some(Outcome::Resumed)
                    } else {
                        self.cursor_to_start = true;
                        Some(Outcome::Opened)
                    }
                }
                Err(why) if reloading => Some(Outcome::Failed(why.to_string())),
                Err(why) => Some(Outcome::Unopened(why.to_string())),
            };
        }
        let saving = self.saving.as_ref()?;
        let result = saving.job.result()?;
        let saving = self.saving.take()?;
        match result {
            Ok(()) => {
                self.saved = saving.text;
                self.baseline = saving.bytes;
                self.conflict = false;
                self.read_only = false;
                let saved = format!("Saved {}", self.name);
                match self.closing {
                    Some(closing) if !self.is_dirty() => {
                        self.closing = None;
                        Some(Outcome::Close {
                            closing,
                            saved: Some(saved),
                        })
                    }
                    Some(closing) => Some(self.ask(closing)),
                    None => Some(Outcome::Saved(saved)),
                }
            }
            Err(Error::Changed(_)) => {
                self.conflict = true;
                Some(Outcome::Asked)
            }
            Err(why) => {
                if matches!(why, Error::ReadOnly(_)) {
                    self.read_only = true;
                }
                Some(Outcome::Failed(why.to_string()))
            }
        }
    }

    pub fn opening(&self) -> bool {
        self.opening.is_some()
    }

    #[cfg(test)]
    pub fn busy(&self) -> bool {
        self.opening.is_some() || self.saving.is_some()
    }

    pub fn shown(&self) -> bool {
        self.opening.as_ref().is_none_or(Pending::shown)
    }

    pub fn is_dirty(&self) -> bool {
        self.text != self.saved
            || self
                .saving
                .as_ref()
                .is_some_and(|saving| saving.text != self.text)
    }

    fn reloading(&self) -> bool {
        self.loaded && self.opening.is_some()
    }

    pub fn typing(&self) -> bool {
        self.loaded && !self.reloading() && self.closing.is_none() && !self.conflict
    }

    pub fn controls(&self) -> &'static [Control] {
        if !self.loaded || self.reloading() {
            &[Control::Close]
        } else if self.conflict {
            &[Control::Cancel, Control::Reload, Control::Overwrite]
        } else if self.closing.is_some() {
            &[Control::Save, Control::Discard, Control::Cancel]
        } else {
            &[Control::Save, Control::Close, Control::Keyboard]
        }
    }

    pub fn question(&self) -> Option<String> {
        if self.conflict {
            return Some(format!(
                "{} changed on disk since it was opened. Reload it, overwrite it with your changes, or cancel",
                self.name
            ));
        }
        self.closing?;
        Some(if self.saving_current() {
            format!("Saving {}…", self.name)
        } else {
            format!("Save the changes to {}?", self.name)
        })
    }

    fn saving_current(&self) -> bool {
        self.saving
            .as_ref()
            .is_some_and(|saving| saving.text == self.text)
    }

    fn still_saving(&self) -> Outcome {
        Outcome::Busy(format!("Still saving {}", self.name))
    }

    pub fn run(&mut self, control: Control) -> Outcome {
        if self.reloading() && control != Control::Keyboard {
            return Outcome::Busy(format!("Still reloading {}", self.name));
        }
        match control {
            Control::Save => self.save(false),
            Control::Overwrite => self.save(true),
            Control::Reload => self.reload(),
            Control::Close if self.saving_current() => {
                self.closing = Some(Closing::Screen);
                Outcome::Asked
            }
            Control::Close => self.ask(Closing::Screen),
            Control::Discard if self.saving.is_some() => self.still_saving(),
            Control::Discard => Outcome::Close {
                closing: self.closing.take().unwrap_or(Closing::Screen),
                saved: None,
            },
            Control::Cancel => {
                self.closing = None;
                self.conflict = false;
                Outcome::Resumed
            }
            Control::Keyboard => Outcome::Keyboard,
        }
    }

    fn save(&mut self, overwrite: bool) -> Outcome {
        if !self.loaded {
            return Outcome::Stay;
        }
        if self.saving.is_some() {
            if !self.saving_current() {
                return self.still_saving();
            }
            return Outcome::Stay;
        }
        if !self.is_dirty() {
            // Nothing local to write, so the file on disk is left as it is.
            return match self.closing.take() {
                Some(closing) => Outcome::Close {
                    closing,
                    saved: None,
                },
                None => Outcome::Stay,
            };
        }
        let bytes = encoded(&self.text, self.crlf);
        let draft = Draft {
            path: self.path.clone(),
            name: self.name.clone(),
            contents: bytes.clone(),
            baseline: self.baseline.clone(),
            overwrite,
        };
        let crashed = format!("Couldn't save {}: saving it crashed", self.name);
        let disk = Arc::clone(&self.disk);
        let job = Job::spawn(
            "editor-save",
            Arc::clone(&self.wake),
            move |_, _| disk.write(&draft),
            move || Err(Error::Io(io::Error::other(crashed))),
        );
        self.saving = Some(Saving {
            job,
            text: self.text.clone(),
            bytes,
        });
        Outcome::Stay
    }

    /// Reads the file again on the worker. The draft is replaced when that finishes.
    fn reload(&mut self) -> Outcome {
        let (from, called, reader) = (self.path.clone(), self.name.clone(), Arc::clone(&self.disk));
        let crashed = format!("Couldn't reload {}: reading it crashed", self.name);
        self.opening = Some(Pending::spawn(
            "editor-reload",
            Arc::clone(&self.wake),
            move |_| reader.load(&from, &called),
            move || Err(Error::Io(io::Error::other(crashed))),
        ));
        Outcome::Stay
    }

    pub fn back(&mut self) -> Outcome {
        self.run(if self.closing.is_some() || self.conflict {
            Control::Cancel
        } else {
            Control::Close
        })
    }

    pub fn quit(&mut self) -> Quit {
        if self.saving_current() {
            self.closing = Some(Closing::Quit);
            return Quit::Asked(format!(
                "Saving {}. Filepad quits once it's saved",
                self.name
            ));
        }
        match self.ask(Closing::Quit) {
            Outcome::Asked => Quit::Asked(format!(
                "Save or discard the changes to {} before quitting",
                self.name
            )),
            _ => Quit::Allowed,
        }
    }

    fn ask(&mut self, closing: Closing) -> Outcome {
        if self.is_dirty() {
            self.closing = Some(closing);
            Outcome::Asked
        } else {
            Outcome::Close {
                closing,
                saved: None,
            }
        }
    }

    pub fn title(&self) -> String {
        let busy = if self.opening.is_some() {
            " · opening"
        } else if self.saving.is_some() {
            " · saving"
        } else {
            ""
        };
        let dirty = if self.is_dirty() { " · unsaved" } else { "" };
        let read_only = if self.read_only { " · read-only" } else { "" };
        format!("Edit · {}{read_only}{busy}{dirty}", self.name)
    }

    pub fn text_id() -> egui::Id {
        egui::Id::unique("editor-text")
    }

    pub fn edit(
        &mut self,
        ctx: &egui::Context,
        meta: Meta,
        clipboard: &mut Clipboard,
    ) -> typing::Edited {
        typing::edit(ctx, Self::text_id(), &mut self.text, meta, clipboard, false)
    }

    pub fn move_cursor(ctx: &egui::Context, up: bool) {
        let key = if up {
            egui::Key::ArrowUp
        } else {
            egui::Key::ArrowDown
        };
        ctx.input_mut(|i| {
            for pressed in [true, false] {
                i.events.push(egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                });
            }
        });
    }

    pub fn show(&mut self, ui: &mut Ui) {
        if self.opening.is_some() {
            ui.centered_and_justified(|ui| ui.add(egui::Spinner::new().size(32.0)));
            return;
        }
        let margin = ui.text_style_height(&egui::TextStyle::Monospace) * 0.5;
        let area = egui::ScrollArea::vertical()
            .id_salt("editor")
            .auto_shrink(false)
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .scroll_source(egui::scroll_area::ScrollSource::NONE)
            .vertical_scroll_offset(self.top);
        let mut cursor = None;
        let window = area.show(ui, |ui| {
            let content_top = ui.min_rect().top();
            let id = Self::text_id();
            let output = egui::TextEdit::multiline(&mut self.text)
                .id(id)
                .code_editor()
                .lock_focus(true)
                .desired_width(f32::INFINITY)
                .desired_rows(40)
                .show(ui);
            output.response.request_focus();
            if self.cursor_to_start
                && let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), id)
            {
                let start = egui::text::CCursor::new(egui::text::CharIndex(0));
                state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::one(start)));
                state.store(ui.ctx(), id);
                self.cursor_to_start = false;
                ui.ctx().request_repaint();
                return;
            }
            if let Some(range) = output.cursor_range {
                let rect = output
                    .galley
                    .pos_from_cursor(range.primary)
                    .translate(output.galley_pos.to_vec2());
                cursor = Some((rect.top() - content_top, rect.bottom() - content_top));
            }
        });
        let height = window.inner_rect.height();
        if let Some((cursor_top, cursor_bottom)) = cursor {
            let top = if cursor_top - margin < self.top {
                (cursor_top - margin).max(0.0)
            } else if cursor_bottom + margin > self.top + height {
                cursor_bottom + margin - height
            } else {
                self.top
            };
            if top != self.top {
                self.top = top;
                ui.ctx().request_discard("editor window follows the cursor");
            }
        }
    }
}

#[cfg(test)]
mod tests;
