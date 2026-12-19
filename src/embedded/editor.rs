use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use egui::Ui;

use super::{Button, CANCEL, KEYBOARD, Quit};
use crate::embedded::typing;
use crate::files::ops;
use crate::platform::clipboard::Clipboard;
use crate::platform::fs as native;
use crate::ui::keyboard::Meta;
use crate::ui::widgets::Icon;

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
            Control::Close => (Icon::Back, "Close"),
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
    Saved(String),
    Failed(String),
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

pub struct Editor {
    pub path: PathBuf,
    pub name: String,
    text: String,
    saved: String,
    crlf: bool,
    read_only: bool,
    closing: Option<Closing>,
    top: f32,
    cursor_to_start: bool,
}

impl Editor {
    pub fn open(path: &Path, name: String) -> Result<Self, Error> {
        let meta = fs::metadata(path)?;
        if !meta.is_file() {
            return Err(Error::NotAFile(name));
        }
        if meta.len() > MAX_SIZE {
            return Err(Error::TooLarge(name));
        }
        let bytes = fs::read(path)?;
        let Ok(text) = String::from_utf8(bytes) else {
            return Err(Error::NotText(name));
        };
        let crlf =
            text.contains("\r\n") && text.matches("\r\n").count() == text.matches('\n').count();
        let text = if crlf {
            text.replace("\r\n", "\n")
        } else {
            text
        };
        let read_only = !native::writable(path);
        Ok(Self {
            read_only,
            path: path.to_path_buf(),
            name,
            saved: text.clone(),
            text,
            crlf,
            closing: None,
            top: 0.0,
            cursor_to_start: true,
        })
    }

    pub fn is_dirty(&self) -> bool {
        self.text != self.saved
    }

    pub fn typing(&self) -> bool {
        self.closing.is_none()
    }

    pub fn controls(&self) -> &'static [Control] {
        if self.closing.is_some() {
            &[Control::Save, Control::Discard, Control::Cancel]
        } else {
            &[Control::Save, Control::Close, Control::Keyboard]
        }
    }

    pub fn question(&self) -> Option<String> {
        self.closing
            .map(|_| format!("Save the changes to {}?", self.name))
    }

    pub fn run(&mut self, control: Control) -> Outcome {
        match control {
            Control::Save => match self.save() {
                Ok(()) => {
                    let saved = format!("Saved {}", self.name);
                    match self.closing.take() {
                        Some(closing) => Outcome::Close {
                            closing,
                            saved: Some(saved),
                        },
                        None => Outcome::Saved(saved),
                    }
                }
                Err(why) => Outcome::Failed(why.to_string()),
            },
            Control::Close => self.ask(Closing::Screen),
            Control::Discard => Outcome::Close {
                closing: self.closing.take().unwrap_or(Closing::Screen),
                saved: None,
            },
            Control::Cancel => {
                self.closing = None;
                Outcome::Resumed
            }
            Control::Keyboard => Outcome::Keyboard,
        }
    }

    pub fn back(&mut self) -> Outcome {
        self.run(if self.closing.is_some() {
            Control::Cancel
        } else {
            Control::Close
        })
    }

    pub fn quit(&mut self) -> Quit {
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
        let dirty = if self.is_dirty() { " · unsaved" } else { "" };
        let read_only = if self.read_only { " · read-only" } else { "" };
        format!("Edit · {}{read_only}{dirty}", self.name)
    }

    pub fn save(&mut self) -> Result<(), Error> {
        self.read_only = !native::writable(&self.path);
        if self.read_only {
            return Err(Error::ReadOnly(self.name.clone()));
        }
        let target = fs::canonicalize(&self.path)?;
        let permissions = fs::metadata(&target)?.permissions();
        let contents = if self.crlf {
            self.text.replace('\n', "\r\n")
        } else {
            self.text.clone()
        };
        ops::replace_via_part(&target, |part| {
            let mut file = OpenOptions::new().write(true).create_new(true).open(part)?;
            file.write_all(contents.as_bytes())?;
            file.sync_all()?;
            fs::set_permissions(part, permissions)
        })
        .map_err(|source| Error::Save {
            name: self.name.clone(),
            source,
        })?;
        ops::sync_folder_of(&target);
        self.saved = self.text.clone();
        Ok(())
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
