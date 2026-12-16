use std::fs;
use std::path::{Path, PathBuf};

use super::message::{Answer, Message, Pending};
use super::{Filepad, Overlay, display_name};
use crate::embedded::terminal::Stayed;
use crate::files::ops;
use crate::platform;
use crate::ui::popup::Choice;
use crate::ui::widgets::Icon;

const WARNING: &str = "Filepad can't guarantee how this program works with a controller. \
                       Getting out of it is up to you.\n\nThis is only asked once. Run warning \
                       in Settings brings it back.";

fn warning(program: PathBuf, name: &str) -> Message {
    Message::required(
        format!("Run {name}?"),
        WARNING.to_owned(),
        vec![
            Choice::new(Answer::Cancel, (Icon::Back, "Cancel")),
            Choice::new(Answer::Run, (Icon::Run, "Run")),
        ],
        Pending::Run(program),
    )
}

impl Filepad {
    pub(super) fn run_program(&mut self, program: PathBuf, name: &str) {
        self.leave_select_mode();
        if !fs::metadata(&program).is_ok_and(|meta| meta.is_file()) {
            self.show_error(format!("Couldn't run {name}: it isn't a regular file"));
            return;
        }
        if ops::is_script(&program) {
            self.run_script(&program, name);
            return;
        }
        if !self.settings.run_warning {
            self.launch(&program);
            return;
        }
        if let Err(why) = self.settings.set_run_warning(false) {
            self.show_error(why);
        }
        self.show_overlay(Overlay::Message(warning(program, name)));
    }

    fn run_script(&mut self, script: &Path, name: &str) {
        let ctx = self.egui_ctx.clone();
        if !self.start_terminal(&ctx) {
            return;
        }
        let reason = match self.terminal.run(script) {
            Ok(()) => {
                log::info!("Run: typed a script into the terminal");
                return;
            }
            Err(Stayed::Busy) => "a program is already running in the terminal",
            Err(Stayed::OddName) => "its path has control characters",
            Err(Stayed::NoShell) => "the terminal isn't running",
        };
        self.show_info(format!("Didn't start {name}: {reason}"));
    }

    pub(super) fn launch(&mut self, program: &Path) {
        match platform::run_program(program) {
            Ok(()) => log::info!("Run: started a program"),
            Err(why) => {
                log::info!("Run: couldn't start a program: {:?}", why.kind());
                self.show_error(format!("Couldn't run {}: {why}", display_name(program)));
            }
        }
    }

    pub(super) fn restore_run_warning(&mut self) {
        let saved = self.settings.set_run_warning(true);
        let index = self.grid_sel;
        self.select(index);
        match saved {
            Ok(()) => self.show_info("Run will ask before starting a program again"),
            Err(why) => self.show_error(why),
        }
    }
}
