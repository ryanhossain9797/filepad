use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use egui::Ui;

use super::mover::SHOW_AFTER;
use super::{Button, CANCEL, CLOSE, KEYBOARD, Quit};
use crate::embedded::typing;
use crate::files::ops;
use crate::platform::clipboard::Clipboard;
use crate::platform::fs as native;
use crate::ui::keyboard::Meta;
use crate::ui::widgets::Icon;
use crate::worker::{Job, Message, Wake};

const MAX_SIZE: u64 = 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Save,
    Close,
    Keyboard,
    Discard,
    Cancel,
}

impl Control {
    pub fn button(self) -> Button {
        match self {
            Control::Save => (Icon::Save, "Save"),
            Control::Close => CLOSE,
            Control::Keyboard => KEYBOARD,
            Control::Discard => (Icon::Clear, "Discard"),
            Control::Cancel => CANCEL,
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
}

pub struct Draft {
    path: PathBuf,
    name: String,
    text: String,
    crlf: bool,
}

pub trait Disk: Send + Sync {
    fn load(&self, path: &Path, name: &str) -> Result<Loaded, Error>;
    fn write(&self, draft: &Draft) -> Result<(), Error>;
}

struct Files;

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
    let bytes = fs::read(path)?;
    let Ok(text) = String::from_utf8(bytes) else {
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
    })
}

pub fn write(draft: &Draft) -> Result<(), Error> {
    if !native::writable(&draft.path) {
        return Err(Error::ReadOnly(draft.name.clone()));
    }
    let target = fs::canonicalize(&draft.path)?;
    let permissions = fs::metadata(&target)?.permissions();
    let contents = if draft.crlf {
        draft.text.replace('\n', "\r\n")
    } else {
        draft.text.clone()
    };
    ops::replace_via_part(&target, |part| {
        let mut file = OpenOptions::new().write(true).create_new(true).open(part)?;
        file.write_all(contents.as_bytes())?;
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
    then: Option<Closing>,
}

pub struct Editor {
    pub path: PathBuf,
    pub name: String,
    text: String,
    saved: String,
    crlf: bool,
    read_only: bool,
    loaded: bool,
    closing: Option<Closing>,
    opening: Option<Job<(), Result<Loaded, Error>>>,
    since: Instant,
    saving: Option<Saving>,
    disk: Arc<dyn Disk>,
    wake: Wake,
    top: f32,
    cursor_to_start: bool,
}

impl Editor {
    pub fn open(path: &Path, name: String, ctx: &egui::Context) -> Self {
        ctx.request_repaint_after(SHOW_AFTER);
        Self::open_on(path, name, Arc::new(Files), super::wake(ctx))
    }

    fn open_on(path: &Path, name: String, disk: Arc<dyn Disk>, wake: Wake) -> Self {
        let (from, called, reader) = (path.to_path_buf(), name.clone(), Arc::clone(&disk));
        let crashed = format!("Couldn't open {name}: reading it crashed");
        let opening = Job::spawn(
            "editor-open",
            Arc::clone(&wake),
            move |_, _| reader.load(&from, &called),
            move || Err(Error::Io(io::Error::other(crashed))),
        );
        Self {
            path: path.to_path_buf(),
            name,
            text: String::new(),
            saved: String::new(),
            crlf: false,
            read_only: false,
            loaded: false,
            closing: None,
            opening: Some(opening),
            since: Instant::now(),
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
            let loaded = finished(opening)?;
            self.opening = None;
            return match loaded {
                Ok(loaded) => {
                    self.saved.clone_from(&loaded.text);
                    self.text = loaded.text;
                    self.crlf = loaded.crlf;
                    self.read_only = loaded.read_only;
                    self.loaded = true;
                    self.cursor_to_start = true;
                    Some(Outcome::Opened)
                }
                Err(why) => Some(Outcome::Unopened(why.to_string())),
            };
        }
        let saving = self.saving.as_ref()?;
        let result = finished(&saving.job)?;
        let saving = self.saving.take()?;
        match result {
            Ok(()) => {
                self.saved = saving.text;
                self.read_only = false;
                let saved = format!("Saved {}", self.name);
                match saving.then {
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
        self.opening.is_none() || self.since.elapsed() >= SHOW_AFTER
    }

    pub fn is_dirty(&self) -> bool {
        self.text != self.saved
            || self
                .saving
                .as_ref()
                .is_some_and(|saving| saving.text != self.text)
    }

    pub fn typing(&self) -> bool {
        self.loaded && self.closing.is_none()
    }

    pub fn controls(&self) -> &'static [Control] {
        if !self.loaded {
            &[Control::Close]
        } else if self.closing.is_some() {
            &[Control::Save, Control::Discard, Control::Cancel]
        } else {
            &[Control::Save, Control::Close, Control::Keyboard]
        }
    }

    pub fn question(&self) -> Option<String> {
        match (self.closing, &self.saving) {
            (None, _) => None,
            (Some(_), Some(saving)) if saving.then.is_some() => {
                Some(format!("Saving {}…", self.name))
            }
            (Some(_), _) => Some(format!("Save the changes to {}?", self.name)),
        }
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
        match control {
            Control::Save => self.save(),
            Control::Close if self.saving_current() => {
                if let Some(saving) = &mut self.saving {
                    saving.then.get_or_insert(Closing::Screen);
                }
                Outcome::Stay
            }
            Control::Close => self.ask(Closing::Screen),
            Control::Discard if self.saving.is_some() => self.still_saving(),
            Control::Discard => Outcome::Close {
                closing: self.closing.take().unwrap_or(Closing::Screen),
                saved: None,
            },
            Control::Cancel => {
                self.closing = None;
                if let Some(saving) = &mut self.saving {
                    saving.then = None;
                }
                Outcome::Resumed
            }
            Control::Keyboard => Outcome::Keyboard,
        }
    }

    fn save(&mut self) -> Outcome {
        if !self.loaded {
            return Outcome::Stay;
        }
        if self.saving.is_some() {
            if !self.saving_current() {
                return self.still_saving();
            }
            if let (Some(saving), Some(closing)) = (&mut self.saving, self.closing) {
                saving.then = Some(closing);
            }
            return Outcome::Stay;
        }
        let draft = Draft {
            path: self.path.clone(),
            name: self.name.clone(),
            text: self.text.clone(),
            crlf: self.crlf,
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
            then: self.closing,
        });
        Outcome::Stay
    }

    pub fn back(&mut self) -> Outcome {
        self.run(if self.closing.is_some() {
            Control::Cancel
        } else {
            Control::Close
        })
    }

    pub fn quit(&mut self) -> Quit {
        if self.saving_current() {
            if let Some(saving) = &mut self.saving {
                saving.then = Some(Closing::Quit);
            }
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

fn finished<R>(job: &Job<(), R>) -> Option<R> {
    job.poll().into_iter().find_map(|message| match message {
        Message::Finished(result) => Some(result),
        Message::Progress(()) => None,
    })
}

#[cfg(test)]
mod tests;
