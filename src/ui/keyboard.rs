mod draw;
mod layout;

use egui::{Key, Modifiers};

use self::layout::{COLUMNS, Cap, HOME_KEY, KEY_ROWS, KEYS};
use crate::input::Input;

pub use self::draw::height;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Meta {
    SelectAll,
    Cut,
    Copy,
    Crop,
    Delete,
    Paste,
    Hide,
}

impl Meta {
    pub const TEXT: &[Meta] = &[
        Meta::SelectAll,
        Meta::Cut,
        Meta::Copy,
        Meta::Crop,
        Meta::Delete,
        Meta::Paste,
    ];
    pub const TERMINAL: &[Meta] = &[Meta::Paste];
    pub const PASSWORD: &[Meta] = &[Meta::SelectAll, Meta::Delete, Meta::Paste];

    fn label(self) -> &'static str {
        match self {
            Meta::SelectAll => "Select all",
            Meta::Cut => "Cut",
            Meta::Copy => "Copy",
            Meta::Crop => "Crop",
            Meta::Delete => "Delete",
            Meta::Paste => "Paste",
            Meta::Hide => "Hide",
        }
    }

    pub fn needs_selection(self) -> bool {
        matches!(self, Meta::Cut | Meta::Copy | Meta::Crop | Meta::Delete)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Press {
    Text(String),
    Key {
        key: Key,
        modifiers: Modifiers,
        text: Option<String>,
    },
    Enter,
    Meta(Meta),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slot {
    Meta(usize),
    Key(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moved {
    Within,
    LeftTop,
}

const META_WIDTH: f32 = 1.75;
const META_START: f32 = 3.0;
const HIDE_WIDTH: f32 = 2.0;

pub struct Keyboard {
    focus: Slot,
    shift: bool,
    ctrl: bool,
    alt: bool,
    caps: bool,
    meta: &'static [Meta],
}

impl Keyboard {
    pub fn new() -> Self {
        Self {
            focus: home(),
            shift: false,
            ctrl: false,
            alt: false,
            caps: false,
            meta: Meta::TEXT,
        }
    }

    pub fn reset(&mut self) {
        self.focus = home();
        self.shift = false;
        self.ctrl = false;
        self.alt = false;
        self.caps = false;
    }

    pub fn set_meta(&mut self, meta: &'static [Meta]) {
        self.meta = meta;
        if let Slot::Meta(i) = self.focus
            && i >= self.meta_slots()
        {
            self.focus = Slot::Meta(self.meta_slots() - 1);
        }
    }

    fn meta_slots(&self) -> usize {
        self.meta.len() + 1
    }

    fn meta_action(&self, i: usize) -> Meta {
        self.meta.get(i).copied().unwrap_or(Meta::Hide)
    }

    fn meta_span(&self, i: usize) -> (f32, f32) {
        if i < self.meta.len() {
            let x = META_START + i as f32 * META_WIDTH;
            (x, x + META_WIDTH)
        } else {
            (COLUMNS - HIDE_WIDTH, COLUMNS)
        }
    }

    fn span(&self, slot: Slot) -> (f32, f32) {
        match slot {
            Slot::Meta(i) => self.meta_span(i),
            Slot::Key(i) => (KEYS[i].x, KEYS[i].x + KEYS[i].width),
        }
    }

    fn slots_in(&self, row: usize) -> Vec<Slot> {
        if row == 0 {
            return (0..self.meta_slots()).map(Slot::Meta).collect();
        }
        (0..KEYS.len())
            .filter(|&i| KEYS[i].row == row)
            .map(Slot::Key)
            .collect()
    }

    pub fn navigate(&mut self, input: Input) -> Moved {
        let row = row_of(self.focus);
        let (start, end) = self.span(self.focus);
        let center = f32::midpoint(start, end);
        match input {
            Input::Left | Input::Right => {
                let slots = self.slots_in(row);
                let at = slots.iter().position(|&s| s == self.focus).unwrap_or(0);
                let next = if input == Input::Left {
                    at.checked_sub(1)
                } else {
                    Some(at + 1).filter(|&n| n < slots.len())
                };
                if let Some(next) = next {
                    self.focus = slots[next];
                }
            }
            Input::Up if row == 0 => return Moved::LeftTop,
            Input::Up | Input::Down => {
                let target = if input == Input::Up {
                    row - 1
                } else {
                    (row + 1).min(KEY_ROWS)
                };
                if target != row
                    && let Some(slot) = self.nearest(target, center)
                {
                    self.focus = slot;
                }
            }
            _ => {}
        }
        Moved::Within
    }

    fn nearest(&self, row: usize, center: f32) -> Option<Slot> {
        self.slots_in(row).into_iter().min_by(|&a, &b| {
            let distance = |slot| {
                let (start, end) = self.span(slot);
                if (start..end).contains(&center) {
                    0.0
                } else {
                    (f32::midpoint(start, end) - center).abs()
                }
            };
            distance(a).total_cmp(&distance(b))
        })
    }

    pub fn modifiers(&self) -> Modifiers {
        Modifiers {
            alt: self.alt,
            ctrl: self.ctrl,
            shift: self.shift,
            mac_cmd: false,
            command: self.ctrl,
        }
    }

    fn produced(&self, base: char, shifted: char) -> char {
        let upper = if base.is_ascii_alphabetic() {
            self.shift != self.caps
        } else {
            self.shift
        };
        if upper { shifted } else { base }
    }

    pub fn activate(&mut self) -> Option<Press> {
        let i = match self.focus {
            Slot::Meta(i) => return Some(Press::Meta(self.meta_action(i))),
            Slot::Key(i) => i,
        };
        let modifiers = self.modifiers();
        let chorded = self.ctrl || self.alt;
        Some(match KEYS[i].cap {
            Cap::Char { key, base, shifted } if chorded => Press::Key {
                key,
                modifiers,
                text: Some(self.produced(base, shifted).to_string()),
            },
            Cap::Char { base, shifted, .. } => {
                Press::Text(self.produced(base, shifted).to_string())
            }
            Cap::Named { key, .. } => Press::Key {
                key,
                modifiers,
                text: None,
            },
            Cap::Space if chorded => Press::Key {
                key: Key::Space,
                modifiers,
                text: Some(" ".to_owned()),
            },
            Cap::Space => Press::Text(" ".to_owned()),
            Cap::Enter => Press::Enter,
            Cap::Backspace => Press::Key {
                key: Key::Backspace,
                modifiers,
                text: None,
            },
            Cap::Shift => return self.toggle(|k| &mut k.shift),
            Cap::Ctrl => return self.toggle(|k| &mut k.ctrl),
            Cap::Alt => return self.toggle(|k| &mut k.alt),
            Cap::Caps => return self.toggle(|k| &mut k.caps),
        })
    }

    fn toggle(&mut self, flag: impl FnOnce(&mut Self) -> &mut bool) -> Option<Press> {
        let flag = flag(self);
        *flag = !*flag;
        None
    }

    pub fn repeats(&self) -> bool {
        match self.focus {
            Slot::Meta(_) => false,
            Slot::Key(i) => match KEYS[i].cap {
                Cap::Char { .. } | Cap::Space | Cap::Backspace => true,
                Cap::Named { repeats, .. } => repeats,
                Cap::Enter | Cap::Shift | Cap::Ctrl | Cap::Alt | Cap::Caps => false,
            },
        }
    }

    fn legend(&self, cap: Cap) -> String {
        match cap {
            Cap::Char { base, shifted, .. } => self.produced(base, shifted).to_string(),
            Cap::Named { label, .. } => label.to_owned(),
            Cap::Space => "Space".to_owned(),
            Cap::Enter => "Enter".to_owned(),
            Cap::Backspace => "Backspace".to_owned(),
            Cap::Shift => "Shift".to_owned(),
            Cap::Ctrl => "Ctrl".to_owned(),
            Cap::Alt => "Alt".to_owned(),
            Cap::Caps => "Caps".to_owned(),
        }
    }

    fn active(&self, cap: Cap) -> bool {
        match cap {
            Cap::Shift => self.shift,
            Cap::Ctrl => self.ctrl,
            Cap::Alt => self.alt,
            Cap::Caps => self.caps,
            _ => false,
        }
    }

    fn status(&self) -> String {
        let on: Vec<&str> = [
            (self.shift, "Shift"),
            (self.ctrl, "Ctrl"),
            (self.alt, "Alt"),
            (self.caps, "Caps"),
        ]
        .into_iter()
        .filter_map(|(on, name)| on.then_some(name))
        .collect();
        if on.is_empty() {
            "Keyboard".to_owned()
        } else {
            format!("Keyboard · {}", on.join(" "))
        }
    }
}

fn row_of(slot: Slot) -> usize {
    match slot {
        Slot::Meta(_) => 0,
        Slot::Key(i) => KEYS[i].row,
    }
}

fn home() -> Slot {
    let i = KEYS
        .iter()
        .position(|k| matches!(k.cap, Cap::Char { key, .. } if key == HOME_KEY))
        .unwrap_or(0);
    Slot::Key(i)
}

#[cfg(test)]
mod tests;
