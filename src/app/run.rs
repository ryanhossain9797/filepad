use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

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
        let ask = self.settings.run_warning();
        let crashed = format!("Couldn't run {name}: it crashed");
        let owned = name.to_owned();
        let programs = Arc::clone(&self.programs);
        self.work(
            program.clone(),
            name,
            STARTING,
            working::error(crashed),
            move |stop| probe(&*programs, program, owned, ask, stop),
        );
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
        let programs = Arc::clone(&self.programs);
        self.work(
            program.clone(),
            &name,
            STARTING,
            working::error(crashed),
            move |stop| start(&*programs, program, stop),
        );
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

pub(super) enum Kind {
    Special,
    Script,
    Program,
}

pub(super) trait Programs: Send + Sync {
    fn kind(&self, program: &Path) -> Kind;
    fn start(&self, program: &Path) -> io::Result<()>;
}

pub(super) struct System;

impl Programs for System {
    fn kind(&self, program: &Path) -> Kind {
        if !fs::metadata(program).is_ok_and(|meta| meta.is_file()) {
            Kind::Special
        } else if ops::is_script(program) {
            Kind::Script
        } else {
            Kind::Program
        }
    }

    fn start(&self, program: &Path) -> io::Result<()> {
        platform::run_program(program)
    }
}

fn probe(programs: &dyn Programs, program: PathBuf, name: String, ask: bool, stop: &Stop) -> Then {
    match programs.kind(&program) {
        Kind::Special => Box::new(move |app: &mut Filepad| {
            app.show_error(format!("Couldn't run {name}: it isn't a regular file"));
        }),
        Kind::Script => Box::new(move |app: &mut Filepad| app.run_script(program, name)),
        Kind::Program if ask => Box::new(move |app: &mut Filepad| app.ask_to_run(program, &name)),
        Kind::Program => start(programs, program, stop),
    }
}

fn start(programs: &dyn Programs, program: PathBuf, stop: &Stop) -> Then {
    if stop.requested() {
        return working::nothing();
    }
    let started = programs.start(&program);
    Box::new(move |app: &mut Filepad| app.launched(&program, started))
}
