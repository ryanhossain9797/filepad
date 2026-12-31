pub mod editor;
pub mod mover;
pub mod name;
pub mod player;
pub mod terminal;
pub mod typing;
pub mod updater;
pub mod viewer;

use egui::{FontId, Ui};

use self::editor::Editor;
use self::mover::Mover;
pub use self::name::{NameApp, Purpose};
use self::player::Player;
use self::updater::Updater;
use self::viewer::Viewer;
use crate::ui::keyboard::{self, Keyboard, Meta, Press};
use crate::ui::widgets::{self, Icon, Ink, Marquee};
use crate::worker::Wake;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Button {
    pub icon: Icon,
    pub label: &'static str,
    pub ink: Ink,
}

impl Button {
    pub const fn new(icon: Icon, label: &'static str) -> Self {
        Self {
            icon,
            label,
            ink: Ink::Plain,
        }
    }

    pub const fn warn(self) -> Self {
        Self {
            ink: Ink::Warn,
            ..self
        }
    }

    pub const fn danger(self) -> Self {
        Self {
            ink: Ink::Danger,
            ..self
        }
    }
}

pub const CANCEL: Button = Button::new(Icon::Back, "Cancel");
pub const CLOSE: Button = Button::new(Icon::Back, "Close");
pub const KEYBOARD: Button = Button::new(Icon::Keyboard, "Keyboard");

pub fn wake(ctx: &egui::Context) -> Wake {
    let ctx = ctx.clone();
    std::sync::Arc::new(move || ctx.request_repaint())
}

pub enum EmbeddedApp {
    Name(NameApp),
    Terminal,
    Editor(Editor),
    Player(Player),
    Mover(Mover),
    Viewer(Viewer),
    Updater(Updater),
}

pub enum Quit {
    Allowed,
    Asked(String),
    Refused(&'static str),
}

impl EmbeddedApp {
    pub fn buttons(&self) -> Vec<Button> {
        fn of<C: Copy>(controls: &[C], button: fn(C) -> Button) -> Vec<Button> {
            controls.iter().map(|&control| button(control)).collect()
        }
        match self {
            EmbeddedApp::Name(name) => of(name.controls(), name::Control::button),
            EmbeddedApp::Terminal => of(terminal::CONTROLS, terminal::Control::button),
            EmbeddedApp::Editor(editor) => of(editor.controls(), editor::Control::button),
            EmbeddedApp::Player(_) => Vec::new(),
            EmbeddedApp::Mover(mover) => of(mover.controls(), mover::Control::button),
            EmbeddedApp::Viewer(viewer) => of(viewer.controls(), viewer::Control::button),
            EmbeddedApp::Updater(updater) => of(updater.controls(), updater::Control::button),
        }
    }

    pub fn typing(&self) -> bool {
        match self {
            EmbeddedApp::Name(_) | EmbeddedApp::Terminal => true,
            EmbeddedApp::Mover(mover) => mover.is_asking(),
            EmbeddedApp::Editor(editor) => editor.typing(),
            EmbeddedApp::Player(_) | EmbeddedApp::Viewer(_) | EmbeddedApp::Updater(_) => false,
        }
    }

    pub fn keys(&self) -> &'static [Meta] {
        match self {
            EmbeddedApp::Terminal => Meta::TERMINAL,
            EmbeddedApp::Mover(_) => Meta::PASSWORD,
            _ => Meta::TEXT,
        }
    }

    pub fn has_name_field(&self) -> bool {
        match self {
            EmbeddedApp::Name(_) => true,
            EmbeddedApp::Mover(mover) => mover.is_asking(),
            _ => false,
        }
    }

    pub fn quit(&mut self) -> Quit {
        match self {
            EmbeddedApp::Editor(editor) => editor.quit(),
            EmbeddedApp::Mover(mover) if mover.working() => {
                Quit::Refused("Wait for this to finish, or cancel it, before quitting")
            }
            _ => Quit::Allowed,
        }
    }

    pub fn shown(&self) -> bool {
        match self {
            EmbeddedApp::Mover(mover) => mover.shown(),
            EmbeddedApp::Editor(editor) => editor.shown(),
            _ => true,
        }
    }

    pub fn holds_suspend(&self) -> bool {
        match self {
            EmbeddedApp::Mover(mover) => mover.working(),
            EmbeddedApp::Updater(updater) => updater.updating(),
            _ => false,
        }
    }
}

pub struct KeyboardPanel<'a> {
    pub keyboard: &'a mut Keyboard,
    pub focused: bool,
    pub available: &'a dyn Fn(Meta) -> bool,
}

#[derive(Clone, Copy)]
pub struct Strip<'a> {
    pub controls: &'a [Button],
    pub selected: Option<usize>,
    pub hint: &'a str,
    pub notice: Option<(&'a str, Ink)>,
}

#[derive(Default)]
pub struct FrameOutput {
    pub control: Option<usize>,
    pub press: Option<Press>,
}

pub fn frame(
    ui: &mut Ui,
    title: &str,
    strip: Strip<'_>,
    keyboard: Option<KeyboardPanel<'_>>,
    content: impl FnOnce(&mut Ui),
) -> FrameOutput {
    let Strip {
        controls,
        selected,
        hint,
        notice,
    } = strip;
    egui::Panel::top("app-title")
        .frame(widgets::card(ui))
        .show_separator_line(false)
        .show(ui, |ui| {
            let fade = widgets::card_fill(ui.visuals());
            let strong = ui.visuals().strong_text_color();
            ui.add_space(8.0);
            ui.add(Marquee::new(title, FontId::proportional(20.0), strong, fade).salt("title"));
            ui.add_space(8.0);
        });

    let mut output = FrameOutput::default();
    if let Some(panel) = keyboard {
        let screen = ui.ctx().content_rect();
        let height = keyboard::height(screen.width(), screen.height());
        egui::Panel::bottom("keyboard")
            .exact_size(height)
            .resizable(false)
            .show(ui, |ui| {
                output.press =
                    panel
                        .keyboard
                        .show(ui, screen.height(), panel.focused, panel.available);
            });
    }

    egui::Panel::bottom("app-controls")
        .frame(widgets::card(ui))
        .show_separator_line(false)
        .show(ui, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for (i, button) in controls.iter().enumerate() {
                    let look = (button.icon, button.label);
                    if widgets::bar_button(ui, look, selected == Some(i), button.ink).clicked() {
                        output.control = Some(i);
                    }
                }
                ui.add_space(12.0);
                let fade = widgets::card_fill(ui.visuals());
                let weak = ui.visuals().weak_text_color();
                match notice {
                    Some((text, ink)) => {
                        let color = ink.color(ui.visuals(), ui.visuals().strong_text_color());
                        ui.add(Marquee::new(text, widgets::body(ui), color, fade).salt("notice"));
                    }
                    None => {
                        ui.add(Marquee::new(hint, widgets::body(ui), weak, fade).salt("hint"));
                    }
                }
            });
            ui.add_space(6.0);
        });

    egui::CentralPanel::default().show(ui, content);
    output
}

#[cfg(test)]
mod tests;
