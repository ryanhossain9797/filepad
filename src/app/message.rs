use std::path::{Path, PathBuf};

use egui::Ui;

use super::{Filepad, Overlay, Screen};
use crate::platform;
use crate::ui::popup::{Choice, Header, Outcome, Popup};
use crate::ui::widgets::Icon;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Answer {
    Cancel,
    Run,
}

pub(super) enum Pending {
    Run(PathBuf),
}

pub(super) struct Message {
    pub heading: String,
    pub body: &'static str,
    pub popup: Popup<Answer>,
    pub pending: Pending,
}

impl Message {
    fn run_warning(program: PathBuf, name: &str) -> Self {
        let choices = vec![
            Choice::new(Answer::Cancel, (Icon::Back, "Cancel")),
            Choice::new(Answer::Run, (Icon::Run, "Run")),
        ];
        Self {
            heading: format!("Run {name}?"),
            body: "Filepad can't guarantee how this program works with a controller. Getting out \
                   of it is up to you.\n\nThis is only asked once. Restore run warning in \
                   Settings brings it back.",
            popup: Popup::new("message", choices).required(),
            pending: Pending::Run(program),
        }
    }
}

impl Filepad {
    pub(super) fn run_program(&mut self, program: PathBuf, name: &str) {
        self.leave_select_mode();
        if !self.settings.warn_on_first_executable {
            self.launch(&program);
            return;
        }
        if let Err(why) = self.settings.set_warn_on_first_executable(false) {
            self.show_error(why);
        }
        self.show_overlay(Overlay::Message(Message::run_warning(program, name)));
    }

    fn launch(&mut self, program: &Path) {
        match platform::run_program(program) {
            Ok(()) => log::info!("Run: started a program"),
            Err(why) => {
                log::info!("Run: couldn't start a program: {:?}", why.kind());
                let name = program.file_name().map_or_else(
                    || program.display().to_string(),
                    |name| name.to_string_lossy().into_owned(),
                );
                self.show_error(format!("Couldn't run {name}: {why}"));
            }
        }
    }

    pub(super) fn restore_run_warning(&mut self) {
        let saved = self.settings.set_warn_on_first_executable(true);
        let index = self.grid_sel;
        self.select(index);
        match saved {
            Ok(()) => self.show_info("Run will ask before starting a program again"),
            Err(why) => self.show_error(why),
        }
    }

    pub(super) fn message_popup(&mut self, ui: &Ui) {
        let Screen::Browser(Overlay::Message(message)) = &mut self.screen else {
            return;
        };
        let header = Header::Message(&message.heading, message.body);
        let outcome = message.popup.show(ui.ctx(), &header);
        self.on_message(outcome);
    }

    pub(super) fn on_message(&mut self, outcome: Outcome<Answer>) {
        match outcome {
            Outcome::Stay => {}
            Outcome::Close => self.close_overlay(),
            Outcome::Run(answer) => {
                let Overlay::Message(message) = self.take_overlay() else {
                    return;
                };
                match (answer, message.pending) {
                    (Answer::Cancel, _) => {}
                    (Answer::Run, Pending::Run(program)) => self.launch(&program),
                }
            }
        }
    }
}
