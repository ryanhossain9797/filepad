use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::message::{Answer, Message, Pending};
use super::working::{self, Then};
use super::{Filepad, Overlay, display_name};
use crate::embedded::terminal::Stayed;
use crate::files::ops;
use crate::platform;
use crate::ui::popup::Choice;
use crate::ui::widgets::Icon;
use crate::worker::Stop;

const WARNING: &str = "Filepad can't guarantee how this program works with a controller. \
                       Getting out of it is up to you.\n\nThis is only asked once. Run warning \
                       in Settings brings it back.";

const STARTING: &str = "Starting the program";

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
        let ask = self.settings.run_warning;
        let crashed = format!("Couldn't run {name}: it crashed");
        let owned = name.to_owned();
        self.work(program.clone(), name, STARTING, crashed, move |stop| {
            probe(program, owned, ask, stop)
        });
    }

    fn ask_to_run(&mut self, program: PathBuf, name: &str) {
        if let Err(why) = self.settings.set_run_warning(false) {
            self.show_error(why);
        }
        self.show_overlay(Overlay::Message(warning(program, name)));
    }

    fn run_script(&mut self, script: PathBuf, name: String) {
        self.start_terminal(move |app: &mut Filepad| app.type_script(&script, &name));
    }

    fn type_script(&mut self, script: &Path, name: &str) {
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

    pub(super) fn launch(&mut self, program: PathBuf) {
        let name = display_name(&program);
        let crashed = format!("Couldn't run {name}: it crashed");
        self.work(program.clone(), &name, STARTING, crashed, move |stop| {
            start(program, stop)
        });
    }

    fn launched(&mut self, program: &Path, started: io::Result<()>) {
        match started {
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

fn probe(program: PathBuf, name: String, ask: bool, stop: &Stop) -> Then {
    if !fs::metadata(&program).is_ok_and(|meta| meta.is_file()) {
        return Box::new(move |app: &mut Filepad| {
            app.show_error(format!("Couldn't run {name}: it isn't a regular file"));
        });
    }
    if ops::is_script(&program) {
        return Box::new(move |app: &mut Filepad| app.run_script(program, name));
    }
    if ask {
        return Box::new(move |app: &mut Filepad| app.ask_to_run(program, &name));
    }
    start(program, stop)
}

fn start(program: PathBuf, stop: &Stop) -> Then {
    if stop.requested() {
        return working::nothing();
    }
    let started = platform::run_program(&program);
    Box::new(move |app: &mut Filepad| app.launched(&program, started))
}
