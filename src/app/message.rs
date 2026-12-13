use std::path::PathBuf;

use egui::Ui;

use super::{Filepad, Overlay, Screen};
use crate::ui::popup::{Choice, Header, Outcome, Popup};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Answer {
    Cancel,
    Run,
}

pub(super) enum Pending {
    Run(PathBuf),
}

pub(super) struct Message {
    heading: String,
    body: String,
    pub popup: Popup<Answer>,
    pending: Pending,
}

impl Message {
    pub fn required(
        heading: String,
        body: String,
        choices: Vec<Choice<Answer>>,
        pending: Pending,
    ) -> Self {
        Self {
            heading,
            body,
            popup: Popup::new("message", choices).required(),
            pending,
        }
    }
}

impl Filepad {
    pub(super) fn message_popup(&mut self, ui: &Ui) {
        let Screen::Browser(Overlay::Message(message)) = &mut self.screen else {
            return;
        };
        let header = Header::Message(&message.heading, &message.body);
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
