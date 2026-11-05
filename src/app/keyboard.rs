use egui::Ui;

use super::apps::name_field_id;
use super::{Filepad, Screen};
use crate::embedded::editor::Editor;
use crate::embedded::typing::{self, Edited};
use crate::embedded::{EmbeddedApp, NameApp};
use crate::input::Input;
use crate::platform::clipboard::Clipboard;
use crate::ui::keyboard::{Meta, Moved, Press};

impl Filepad {
    pub(super) fn typing_app(&self) -> bool {
        match self.app() {
            Some(EmbeddedApp::Name(_) | EmbeddedApp::Terminal) => true,
            Some(EmbeddedApp::Mover(mover)) => mover.is_asking(),
            Some(EmbeddedApp::Editor(editor)) => !editor.confirming_close,
            _ => false,
        }
    }

    pub(super) fn keyboard_shown(&self) -> bool {
        self.settings.keyboard_visible && self.typing_app()
    }

    fn keys_focused(&self) -> bool {
        self.session().is_some_and(|session| session.keys_focused)
    }

    fn focus_keys(&mut self, focused: bool) {
        if let Some(session) = self.session_mut() {
            session.keys_focused = focused;
        }
    }

    pub(super) fn keyboard_repeats(&self) -> bool {
        self.keyboard_shown() && self.keys_focused() && self.keyboard.repeats()
    }

    pub(super) fn set_keyboard_visible(&mut self, visible: bool) {
        if let Err(why) = self.settings.set_keyboard_visible(visible) {
            self.show_error(why);
        }
        self.keyboard.reset();
        if let Some(session) = self.session_mut() {
            session.keys_focused = visible;
            session.pending_press = None;
        }
    }

    pub(super) fn keyboard_input(&mut self, input: Input, ui: &Ui) -> bool {
        if !self.typing_app() {
            return false;
        }
        if input == Input::Menu {
            self.set_keyboard_visible(!self.settings.keyboard_visible);
            return true;
        }
        if !self.settings.keyboard_visible {
            return false;
        }
        match input {
            Input::Back => self.set_keyboard_visible(false),
            Input::Up | Input::Down | Input::Left | Input::Right if self.keys_focused() => {
                if self.keyboard.navigate(input) == Moved::LeftTop {
                    self.focus_keys(false);
                }
            }
            Input::Confirm if self.keys_focused() => {
                if let Some(press) = self.keyboard.activate() {
                    self.run_press(press, ui);
                }
            }
            Input::Down => self.focus_keys(true),
            Input::Up => {}
            _ => return false,
        }
        true
    }

    pub(super) fn run_press(&mut self, press: Press, ui: &Ui) {
        let terminal = matches!(self.app(), Some(EmbeddedApp::Terminal));
        match press {
            Press::Meta(Meta::Hide) => self.set_keyboard_visible(false),
            Press::Meta(meta) => self.run_meta(meta, ui.ctx()),
            Press::Enter if self.has_name_field() => self.submit_name(),
            Press::Key {
                modifiers,
                text: Some(text),
                ..
            } if terminal && modifiers.alt && !modifiers.ctrl => self.terminal.send_alt(&text),
            press => typing::send(ui.ctx(), &press),
        }
    }

    fn run_meta(&mut self, meta: Meta, ctx: &egui::Context) {
        let app = match &mut self.screen {
            Screen::App(session) => Some(&mut session.app),
            Screen::Browser(_) => None,
        };
        let edited = match app {
            Some(EmbeddedApp::Terminal) => match self.clipboard.text() {
                Some(text) => {
                    self.terminal.paste(&text);
                    Edited::Changed
                }
                None => Edited::NothingToPaste,
            },
            Some(EmbeddedApp::Name(name)) => edit_name(ctx, name, meta, &mut self.clipboard),
            Some(EmbeddedApp::Mover(mover)) => match mover.asking() {
                Some(name) => edit_name(ctx, name, meta, &mut self.clipboard),
                None => Edited::Unchanged,
            },
            Some(EmbeddedApp::Editor(editor)) => editor.edit(ctx, meta, &mut self.clipboard),
            _ => Edited::Unchanged,
        };
        if edited == Edited::NothingToPaste {
            self.show_info("The clipboard has no text to paste");
        }
    }

    pub(super) fn has_text_selection(&self, ctx: &egui::Context) -> bool {
        match self.app() {
            _ if self.has_name_field() => typing::has_selection(ctx, name_field_id()),
            Some(EmbeddedApp::Editor(_)) => typing::has_selection(ctx, Editor::text_id()),
            _ => false,
        }
    }
}

impl Filepad {
    pub(super) fn has_name_field(&self) -> bool {
        match self.app() {
            Some(EmbeddedApp::Name(_)) => true,
            Some(EmbeddedApp::Mover(mover)) => mover.is_asking(),
            _ => false,
        }
    }

    pub(super) fn name_app_mut(&mut self) -> Option<&mut NameApp> {
        match self.app_mut()? {
            EmbeddedApp::Name(name) => Some(name),
            EmbeddedApp::Mover(mover) => mover.asking(),
            _ => None,
        }
    }
}

fn edit_name(
    ctx: &egui::Context,
    name: &mut NameApp,
    meta: Meta,
    clipboard: &mut Clipboard,
) -> Edited {
    let edited = typing::edit(ctx, name_field_id(), &mut name.text, meta, clipboard, true);
    if edited == Edited::Changed {
        name.error = None;
    }
    edited
}

pub(super) fn hint(shown: bool, keys_focused: bool, hidden: &'static str) -> &'static str {
    match (shown, keys_focused) {
        (false, _) => hidden,
        (true, true) => "A  Press key    Up  App buttons    B  Hide keyboard",
        (true, false) => "A  Select    Down  Keyboard    B  Hide keyboard",
    }
}
