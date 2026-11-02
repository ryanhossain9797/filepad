use std::collections::VecDeque;

use egui::{Key, ViewportCommand};

use crate::input::Input;

pub enum Step {
    Input(Input),
    Type(String),
    Key(Key),
    Wait,
    Quit,
}

impl Step {
    pub fn run(self, ctx: &egui::Context, inputs: &mut Vec<Input>) {
        match self {
            Step::Input(input) => inputs.push(input),
            Step::Type(text) => ctx.input_mut(|i| i.events.push(egui::Event::Text(text))),
            Step::Key(key) => ctx.input_mut(|i| {
                for pressed in [true, false] {
                    i.events.push(egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
            }),
            Step::Quit => ctx.send_viewport_cmd(ViewportCommand::Close),
            Step::Wait => {}
        }
    }
}

pub fn from_env() -> VecDeque<Step> {
    parse(&std::env::var("FILEPAD_SCRIPT").unwrap_or_default())
}

fn parse(script: &str) -> VecDeque<Step> {
    script
        .split_whitespace()
        .map(|token| {
            let input = match token {
                "up" => Input::Up,
                "down" => Input::Down,
                "left" => Input::Left,
                "right" => Input::Right,
                "a" => Input::Confirm,
                "b" => Input::Back,
                "start" => Input::Menu,
                "scroll_up" => Input::ScrollUp,
                "scroll_down" => Input::ScrollDown,
                "enter" => return Step::Key(Key::Enter),
                "space" => return Step::Type(" ".to_owned()),
                "esc" => return Step::Key(Key::Escape),
                "wait" => return Step::Wait,
                "quit" => return Step::Quit,
                other => {
                    let Some(text) = other.strip_prefix("type:") else {
                        panic!("FILEPAD_SCRIPT: unknown step `{other}`");
                    };
                    return Step::Type(text.to_owned());
                }
            };
            Step::Input(input)
        })
        .collect()
}
