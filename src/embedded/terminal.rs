use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};

use egui::Ui;
use egui_term::{
    BackendCommand, BackendSettings, PtyEvent, TerminalBackend, TerminalMode, TerminalView,
};

use super::{Button, KEYBOARD};
use crate::platform::shell;
use crate::ui::widgets::Icon;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Hide,
    Exit,
    Keyboard,
}

pub const CONTROLS: &[Control] = &[Control::Hide, Control::Exit, Control::Keyboard];

pub const BACK: Control = Control::Hide;

impl Control {
    pub fn button(self) -> Button {
        match self {
            Control::Hide => Button::new(Icon::Back, "Hide"),
            Control::Exit => Button::new(Icon::Clear, "Exit"),
            Control::Keyboard => KEYBOARD,
        }
    }
}

#[derive(Debug, thiserror::Error)]
#[error("The shell couldn't start: {0}")]
pub struct StartError(#[from] std::io::Error);

#[derive(Debug, PartialEq, Eq)]
pub enum Stayed {
    Busy,
    OddName,
    NoShell,
}

pub struct Launch {
    id: u64,
    ctx: egui::Context,
    events: Sender<(u64, PtyEvent)>,
    dir: PathBuf,
}

pub struct Started(TerminalBackend);

impl Launch {
    pub fn start(self) -> Result<Started, StartError> {
        let command = shell::command();
        let settings = BackendSettings {
            shell: command.program,
            args: command.args,
            working_directory: Some(self.dir),
            env: command.env.into_iter().collect(),
        };
        Ok(Started(TerminalBackend::new(
            self.id,
            self.ctx,
            self.events,
            settings,
        )?))
    }
}

pub struct Terminal {
    session: Option<TerminalBackend>,
    next_id: u64,
    events_tx: Sender<(u64, PtyEvent)>,
    events: Receiver<(u64, PtyEvent)>,
}

fn alt_bytes(text: &str) -> Vec<u8> {
    format!("\x1b{text}").into_bytes()
}

fn paste_bytes(text: &str, bracketed: bool) -> Vec<u8> {
    if bracketed {
        format!("\x1b[200~{}\x1b[201~", text.replace('\x1b', "")).into_bytes()
    } else {
        text.replace("\r\n", "\r").replace('\n', "\r").into_bytes()
    }
}

impl Terminal {
    pub fn new() -> Self {
        let (events_tx, events) = mpsc::channel();
        Self {
            session: None,
            next_id: 0,
            events_tx,
            events,
        }
    }

    pub fn running(&self) -> bool {
        self.session.is_some()
    }

    pub fn launch(&mut self, ctx: &egui::Context, dir: &Path) -> Launch {
        self.next_id += 1;
        Launch {
            id: self.next_id,
            ctx: ctx.clone(),
            events: self.events_tx.clone(),
            dir: dir.to_path_buf(),
        }
    }

    pub fn install(&mut self, started: Started) {
        if self.session.is_none() {
            self.session = Some(started.0);
        }
    }

    pub fn exit(&mut self) {
        self.session = None;
    }

    pub fn cwd(&self) -> Option<PathBuf> {
        let pid = self.session.as_ref()?.pty_id();
        shell::cwd(pid)
    }

    pub fn moved_from(&self, resolved: &Path) -> Option<PathBuf> {
        let cwd = self.cwd()?;
        (cwd != resolved && !shell::deleted(&cwd)).then_some(cwd)
    }

    pub fn cd(&mut self, dir: &Path, resolved: &Path) -> Result<(), Stayed> {
        if self.session.is_none() {
            return Err(Stayed::NoShell);
        }
        if self.cwd().is_none_or(|cwd| cwd == resolved) {
            return Ok(());
        }
        self.type_line(shell::cd_keys(dir))
    }

    pub fn run(&mut self, script: &Path) -> Result<(), Stayed> {
        self.type_line(shell::run_keys(script))
    }

    fn type_line(&mut self, keys: Option<Vec<u8>>) -> Result<(), Stayed> {
        let Some(session) = &mut self.session else {
            return Err(Stayed::NoShell);
        };
        let keys = keys.ok_or(Stayed::OddName)?;
        if !shell::at_prompt(session.pty_id()) {
            return Err(Stayed::Busy);
        }
        session.process_command(BackendCommand::Write(keys));
        Ok(())
    }

    pub fn poll(&mut self) -> Option<String> {
        self.session.as_ref()?;
        let mut ended = None;
        for (id, event) in self.events.try_iter() {
            if id != self.next_id {
                continue;
            }
            match event {
                PtyEvent::ChildExit(status) => {
                    ended = Some(match status.code() {
                        Some(0) => "The shell exited".to_owned(),
                        Some(code) => format!("The shell exited with code {code}"),
                        None => "The shell was stopped".to_owned(),
                    });
                }
                PtyEvent::Exit if ended.is_none() => {
                    ended = Some("The shell exited".to_owned());
                }
                _ => {}
            }
        }
        if ended.is_some() {
            self.session = None;
        }
        ended
    }

    pub fn scroll(&mut self, lines: i32) {
        if let Some(session) = &mut self.session {
            session.process_command(BackendCommand::Scroll(lines));
        }
    }

    pub fn send_alt(&mut self, text: &str) {
        if let Some(session) = &mut self.session {
            session.process_command(BackendCommand::Write(alt_bytes(text)));
        }
    }

    pub fn paste(&mut self, text: &str) {
        if let Some(session) = &mut self.session {
            let bracketed = session
                .last_content()
                .terminal_mode
                .contains(TerminalMode::BRACKETED_PASTE);
            session.process_command(BackendCommand::Write(paste_bytes(text, bracketed)));
        }
    }

    pub fn show(&mut self, ui: &mut Ui, focused: bool) {
        let Some(session) = &mut self.session else {
            return;
        };
        let size = ui.available_size();
        let view = TerminalView::new(ui, session)
            .set_focus(focused)
            .set_size(size);
        let response = ui.add(view);
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                response.id,
                egui::EventFilter {
                    tab: true,
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    escape: true,
                },
            );
        });
    }
}

#[cfg(test)]
mod tests;
