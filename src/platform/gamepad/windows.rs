use std::sync::mpsc::Sender;

use crate::input::gamepad::PadEvent;

pub fn spawn(_tx: Sender<PadEvent>, _ctx: egui::Context) {}
