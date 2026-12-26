use std::path::PathBuf;
use std::time::Instant;

use egui::Ui;

use super::{Filepad, Overlay, SPINNER_AFTER, Screen};
use crate::embedded;
use crate::input::Input;
use crate::ui::popup::{Header, waiting};
use crate::worker::{Job, Stop};

pub(super) type Then = Box<dyn FnOnce(&mut Filepad) + Send>;

pub(super) struct Working {
    target: PathBuf,
    name: String,
    help: String,
    job: Job<(), Then>,
    since: Instant,
}

impl Working {
    pub(super) fn shown(&self) -> bool {
        self.since.elapsed() >= SPINNER_AFTER
    }
}

impl Drop for Working {
    fn drop(&mut self) {
        self.job.stop();
    }
}

pub(super) fn nothing() -> Then {
    Box::new(|_: &mut Filepad| {})
}

impl Filepad {
    pub(super) fn work(
        &mut self,
        target: PathBuf,
        name: &str,
        doing: &str,
        crashed: String,
        work: impl FnOnce(&Stop) -> Then + Send + 'static,
    ) {
        let job = Job::spawn(
            "item-work",
            embedded::wake(&self.egui_ctx),
            move |_, stop| work(stop),
            move || -> Then { Box::new(move |app: &mut Filepad| app.show_error(crashed)) },
        );
        self.egui_ctx.request_repaint_after(SPINNER_AFTER);
        self.show_overlay(Overlay::Working(Working {
            target,
            name: name.to_owned(),
            help: format!("{doing}…    B  Close"),
            job,
            since: Instant::now(),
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
        let Some(then) = working.job.result() else {
            return false;
        };
        self.close_overlay();
        then(self);
        true
    }
}
