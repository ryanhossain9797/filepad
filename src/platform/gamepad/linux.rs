use std::collections::HashSet;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use evdev::{AbsoluteAxisCode, Device, EventSummary, KeyCode};

use crate::input::gamepad::{PadButton, PadEvent};
use crate::platform::PadFilter;

const SCAN_INTERVAL: Duration = Duration::from_secs(2);

const STICK_PRESS: f32 = 0.5;
const STICK_RELEASE: f32 = 0.35;

struct Axis {
    dir: i8,
    neg: PadButton,
    pos: PadButton,
}

impl Axis {
    fn new(neg: PadButton, pos: PadButton) -> Self {
        Self { dir: 0, neg, pos }
    }

    fn set(&mut self, dir: i8, tx: &Sender<PadEvent>) {
        if dir == self.dir {
            return;
        }
        let button = |d: i8| if d < 0 { self.neg } else { self.pos };
        if self.dir != 0 {
            let _ = tx.send(PadEvent {
                button: button(self.dir),
                pressed: false,
            });
        }
        if dir != 0 {
            let _ = tx.send(PadEvent {
                button: button(dir),
                pressed: true,
            });
        }
        self.dir = dir;
    }
}

struct StickRange {
    center: f32,
    half: f32,
}

impl StickRange {
    fn normalize(&self, value: i32) -> f32 {
        if self.half <= 0.0 {
            0.0
        } else {
            (value as f32 - self.center) / self.half
        }
    }
}

fn release_all<'a>(
    down: &mut Vec<PadButton>,
    axes: impl IntoIterator<Item = &'a mut Axis>,
    tx: &Sender<PadEvent>,
) {
    for button in down.drain(..) {
        let _ = tx.send(PadEvent {
            button,
            pressed: false,
        });
    }
    for axis in axes {
        axis.set(0, tx);
    }
}

fn quantize_stick(value: f32, current: i8) -> i8 {
    let threshold = if current == 0 {
        STICK_PRESS
    } else {
        STICK_RELEASE
    };
    if value >= threshold {
        1
    } else if value <= -threshold {
        -1
    } else {
        0
    }
}

pub fn spawn(tx: Sender<PadEvent>, ctx: egui::Context) {
    thread::Builder::new()
        .name("gamepad-scan".into())
        .spawn(move || scan_loop(&tx, &ctx))
        .expect("failed to spawn gamepad scanner");
}

fn scan_loop(tx: &Sender<PadEvent>, ctx: &egui::Context) {
    let connected: Arc<Mutex<HashSet<PathBuf>>> = Arc::default();
    let filter = PadFilter::from_env();
    let mut sightings = Sightings::default();
    loop {
        let mut present = HashSet::new();
        for (path, device) in evdev::enumerate() {
            present.insert(path.clone());
            let (vendor, product) = (device.input_id().vendor(), device.input_id().product());
            let pad = is_gamepad(&device);
            let skipped = filter.skip_reason(vendor, product);
            if sightings.readable(&path) {
                let verdict = match (pad, skipped) {
                    (false, _) => "not a controller".to_owned(),
                    (true, Some(why)) => format!("a controller, skipped: {why}"),
                    (true, None) => "a controller, read".to_owned(),
                };
                log::info!(
                    "{} {vendor:04x}:{product:04x} {:?}: {verdict}",
                    node(&path),
                    device.name().unwrap_or_default()
                );
            }
            if !pad || skipped.is_some() || !connected.lock().unwrap().insert(path.clone()) {
                continue;
            }
            let (tx, connected, ctx) = (tx.clone(), connected.clone(), ctx.clone());
            let _ = thread::Builder::new()
                .name(format!("gamepad-{}", path.display()))
                .spawn(move || {
                    read_loop(device, &tx, &ctx);
                    log::info!("{} stopped sending input", node(&path));
                    connected.lock().unwrap().remove(&path);
                });
        }
        for path in unopened(&present) {
            if sightings.unreadable(&path) {
                let why = File::open(&path).err().map_or_else(
                    || "it opened only now".to_owned(),
                    |why| why.kind().to_string(),
                );
                log::warn!("{} can't be read: {why}", node(&path));
            }
            present.insert(path);
        }
        sightings.forget_missing(&present);
        thread::sleep(SCAN_INTERVAL);
    }
}

#[derive(Default)]
struct Sightings {
    readable: HashSet<PathBuf>,
    unreadable: HashSet<PathBuf>,
}

impl Sightings {
    fn readable(&mut self, path: &Path) -> bool {
        self.unreadable.remove(path);
        self.readable.insert(path.to_owned())
    }

    fn unreadable(&mut self, path: &Path) -> bool {
        self.readable.remove(path);
        self.unreadable.insert(path.to_owned())
    }

    fn forget_missing(&mut self, present: &HashSet<PathBuf>) {
        self.readable.retain(|path| present.contains(path));
        self.unreadable.retain(|path| present.contains(path));
    }
}

fn unopened(opened: &HashSet<PathBuf>) -> Vec<PathBuf> {
    fs::read_dir("/dev/input")
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with("event"))
                && !opened.contains(path)
        })
        .collect()
}

fn node(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}

fn is_gamepad(device: &Device) -> bool {
    device
        .supported_keys()
        .is_some_and(|keys| has_pad_buttons(|key| keys.contains(key)))
}

fn has_pad_buttons(has: impl Fn(KeyCode) -> bool) -> bool {
    has(KeyCode::BTN_SOUTH) || has(KeyCode::BTN_DPAD_UP)
}

fn read_loop(mut device: Device, tx: &Sender<PadEvent>, ctx: &egui::Context) {
    let range = |code| {
        device
            .get_absinfo()
            .ok()?
            .find(|(c, _)| *c == code)
            .map(|(_, info)| StickRange {
                center: (info.minimum() + info.maximum()) as f32 / 2.0,
                half: (info.maximum() - info.minimum()) as f32 / 2.0,
            })
    };
    let stick_x_range = range(AbsoluteAxisCode::ABS_X);
    let stick_y_range = range(AbsoluteAxisCode::ABS_Y);
    let right_y_range = range(AbsoluteAxisCode::ABS_RY);

    let mut hat_x = Axis::new(PadButton::Left, PadButton::Right);
    let mut hat_y = Axis::new(PadButton::Up, PadButton::Down);
    let mut stick_x = Axis::new(PadButton::Left, PadButton::Right);
    let mut stick_y = Axis::new(PadButton::Up, PadButton::Down);
    let mut right_y = Axis::new(PadButton::RightStickUp, PadButton::RightStickDown);
    let mut down = Vec::new();

    while let Ok(events) = device.fetch_events() {
        for event in events {
            match event.destructure() {
                EventSummary::Key(_, code, value) if value != 2 => {
                    let button = match code {
                        KeyCode::BTN_DPAD_UP => PadButton::Up,
                        KeyCode::BTN_DPAD_DOWN => PadButton::Down,
                        KeyCode::BTN_DPAD_LEFT => PadButton::Left,
                        KeyCode::BTN_DPAD_RIGHT => PadButton::Right,
                        KeyCode::BTN_SOUTH => PadButton::South,
                        KeyCode::BTN_EAST => PadButton::East,
                        KeyCode::BTN_NORTH => PadButton::North,
                        KeyCode::BTN_WEST => PadButton::West,
                        KeyCode::BTN_START => PadButton::Start,
                        _ => continue,
                    };
                    let pressed = value == 1;
                    down.retain(|&held| held != button);
                    if pressed {
                        down.push(button);
                    }
                    let _ = tx.send(PadEvent { button, pressed });
                }
                EventSummary::AbsoluteAxis(_, code, value) => match code {
                    AbsoluteAxisCode::ABS_HAT0X => hat_x.set(value.signum() as i8, tx),
                    AbsoluteAxisCode::ABS_HAT0Y => hat_y.set(value.signum() as i8, tx),
                    AbsoluteAxisCode::ABS_X => {
                        if let Some(r) = &stick_x_range {
                            let dir = quantize_stick(r.normalize(value), stick_x.dir);
                            stick_x.set(dir, tx);
                        }
                    }
                    AbsoluteAxisCode::ABS_Y => {
                        if let Some(r) = &stick_y_range {
                            let dir = quantize_stick(r.normalize(value), stick_y.dir);
                            stick_y.set(dir, tx);
                        }
                    }
                    AbsoluteAxisCode::ABS_RY => {
                        if let Some(r) = &right_y_range {
                            let dir = quantize_stick(r.normalize(value), right_y.dir);
                            right_y.set(dir, tx);
                        }
                    }
                    _ => continue,
                },
                _ => continue,
            }
            ctx.request_repaint();
        }
    }
    let axes = [
        &mut hat_x,
        &mut hat_y,
        &mut stick_x,
        &mut stick_y,
        &mut right_y,
    ];
    release_all(&mut down, axes, tx);
    ctx.request_repaint();
}

#[cfg(test)]
mod tests;
