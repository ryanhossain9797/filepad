use std::path::PathBuf;

use egui::Ui;

use super::{Filepad, Overlay, Screen};
use crate::input::Input;
use crate::ui::popup::{Header, waiting};
use crate::worker::{self, Pending, Stop};

pub(super) type Then = Box<dyn FnOnce(&mut Filepad) + Send>;

pub(super) struct Working {
    target: PathBuf,
    name: String,
    help: String,
    job: Pending<Then>,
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

pub(super) fn nothing() -> Then {
    Box::new(|_: &mut Filepad| {})
}

pub(super) fn error(text: String) -> impl FnOnce() -> Then + Send + 'static {
    move || -> Then { Box::new(move |app: &mut Filepad| app.show_error(text)) }
}

impl Filepad {
    pub(super) fn work(
        &mut self,
        target: PathBuf,
        name: &str,
        doing: &str,
        crashed: impl FnOnce() -> Then + Send + 'static,
        work: impl FnOnce(&Stop) -> Then + Send + 'static,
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
        let Some(then) = working.job.result() else {
            return false;
        };
        self.close_overlay();
        then(self);
        true
    }
}
