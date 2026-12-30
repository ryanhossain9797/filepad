use std::io;
use std::path::PathBuf;

use egui::Ui;

use super::item_menu::{Context, ItemMenu, Subject};
use super::{Filepad, Overlay, Screen};
use crate::embedded::terminal::{StartError, Started};
use crate::files::facts::Facts;
use crate::input::Input;
use crate::ui::popup::{Header, waiting};
use crate::worker::{self, Pending, Stop};

pub(super) enum Done {
    Nothing,
    Error(String),
    Menu {
        targets: Vec<PathBuf>,
        facts: Facts,
        context: Context,
    },
    Script {
        script: PathBuf,
        name: String,
    },
    AskToRun {
        program: PathBuf,
        name: String,
    },
    Launched {
        program: PathBuf,
        started: io::Result<()>,
    },
    Shell {
        started: Box<Result<Started, StartError>>,
        then: AfterShell,
    },
    MadeExecutable {
        name: String,
        made: io::Result<()>,
    },
}

pub(super) enum AfterShell {
    Show,
    Run { script: PathBuf, name: String },
}

pub(super) struct Working {
    target: PathBuf,
    name: String,
    help: String,
    job: Pending<Done>,
}

impl Working {
    pub(super) fn shown(&self) -> bool {
        self.job.shown()
    }
}

impl Drop for Working {
    fn drop(&mut self) {
        self.job.stop();
    }
}

pub(super) fn error(text: String) -> impl FnOnce() -> Done + Send + 'static {
    move || Done::Error(text)
}

impl Filepad {
    pub(super) fn work(
        &mut self,
        target: PathBuf,
        name: &str,
        doing: &str,
        crashed: impl FnOnce() -> Done + Send + 'static,
        work: impl FnOnce(&Stop) -> Done + Send + 'static,
    ) {
        let job = Pending::spawn("item-work", self.wake.clone(), work, crashed);
        self.egui_ctx.request_repaint_after(worker::SHOW_AFTER);
        self.show_overlay(Overlay::Working(Working {
            target,
            name: name.to_owned(),
            help: format!("{doing}…    B  Close"),
            job,
        }));
    }

    pub(super) fn working_input(&mut self, input: Input) {
        if matches!(input, Input::Back | Input::Menu) {
            self.close_overlay();
        }
    }

    pub(super) fn working_popup(&mut self, ui: &Ui) {
        let Screen::Browser(Overlay::Working(working)) = &self.screen else {
            return;
        };
        if !working.shown() {
            return;
        }
        let entry = self
            .browser
            .entries()
            .iter()
            .find(|entry| entry.path == working.target);
        let header = match entry {
            Some(one) => Header::One(one, self.detail(one), self.thumbnails.get(one)),
            None => Header::Text(&working.name, ""),
        };
        if waiting(ui.ctx(), "item-popup", &header, &working.help) {
            self.close_overlay();
        }
    }

    pub(super) fn poll_working(&mut self) -> bool {
        let Screen::Browser(Overlay::Working(working)) = &self.screen else {
            return false;
        };
        let Some(done) = working.job.result() else {
            return false;
        };
        self.close_overlay();
        self.apply_done(done);
        true
    }

    pub(super) fn apply_done(&mut self, done: Done) {
        match done {
            Done::Nothing => {}
            Done::Error(text) => self.show_error(text),
            Done::Menu {
                targets,
                facts,
                context,
            } => {
                let menu = ItemMenu::new(targets, &[Subject::File(facts)], context);
                self.show_overlay(Overlay::Item(menu));
            }
            Done::Script { script, name } => {
                self.start_terminal(AfterShell::Run { script, name });
            }
            Done::AskToRun { program, name } => self.ask_to_run(program, &name),
            Done::Launched { program, started } => self.launched(&program, started),
            Done::Shell { started, then } => self.shell_started(started, then),
            Done::MadeExecutable { name, made } => self.made_executable(&name, made),
        }
    }
}
