use egui::Key;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cap {
    Char {
        key: Key,
        base: char,
        shifted: char,
    },
    Named {
        key: Key,
        label: &'static str,
        repeats: bool,
    },
    Space,
    Enter,
    Backspace,
    Shift,
    Ctrl,
    Alt,
    Caps,
}

#[derive(Clone, Copy, Debug)]
pub struct KeyDef {
    pub cap: Cap,
    pub row: usize,
    pub x: f32,
    pub width: f32,
}

pub const COLUMNS: f32 = 18.5;
pub const KEY_ROWS: usize = 6;
pub const NAV: f32 = 15.5;

const fn ch(key: Key, base: char, shifted: char, row: usize, x: f32) -> KeyDef {
    KeyDef {
        cap: Cap::Char { key, base, shifted },
        row,
        x,
        width: 1.0,
    }
}

const fn named(key: Key, label: &'static str, repeats: bool, row: usize, x: f32) -> KeyDef {
    KeyDef {
        cap: Cap::Named {
            key,
            label,
            repeats,
        },
        row,
        x,
        width: 1.0,
    }
}

const fn wide(cap: Cap, row: usize, x: f32, width: f32) -> KeyDef {
    KeyDef { cap, row, x, width }
}

const fn function(key: Key, label: &'static str, x: f32) -> KeyDef {
    named(key, label, false, 1, x)
}

pub const KEYS: &[KeyDef] = &[
    wide(
        Cap::Named {
            key: Key::Escape,
            label: "Esc",
            repeats: false,
        },
        1,
        0.0,
        2.0,
    ),
    function(Key::F1, "F1", 3.0),
    function(Key::F2, "F2", 4.0),
    function(Key::F3, "F3", 5.0),
    function(Key::F4, "F4", 6.0),
    function(Key::F5, "F5", 7.0),
    function(Key::F6, "F6", 8.0),
    function(Key::F7, "F7", 9.0),
    function(Key::F8, "F8", 10.0),
    function(Key::F9, "F9", 11.0),
    function(Key::F10, "F10", 12.0),
    function(Key::F11, "F11", 13.0),
    function(Key::F12, "F12", 14.0),
    ch(Key::Backtick, '`', '~', 2, 0.0),
    ch(Key::Num1, '1', '!', 2, 1.0),
    ch(Key::Num2, '2', '@', 2, 2.0),
    ch(Key::Num3, '3', '#', 2, 3.0),
    ch(Key::Num4, '4', '$', 2, 4.0),
    ch(Key::Num5, '5', '%', 2, 5.0),
    ch(Key::Num6, '6', '^', 2, 6.0),
    ch(Key::Num7, '7', '&', 2, 7.0),
    ch(Key::Num8, '8', '*', 2, 8.0),
    ch(Key::Num9, '9', '(', 2, 9.0),
    ch(Key::Num0, '0', ')', 2, 10.0),
    ch(Key::Minus, '-', '_', 2, 11.0),
    ch(Key::Equals, '=', '+', 2, 12.0),
    wide(Cap::Backspace, 2, 13.0, 2.0),
    named(Key::Insert, "Ins", false, 2, NAV),
    named(Key::Home, "Home", true, 2, NAV + 1.0),
    named(Key::PageUp, "PgUp", true, 2, NAV + 2.0),
    wide(
        Cap::Named {
            key: Key::Tab,
            label: "Tab",
            repeats: true,
        },
        3,
        0.0,
        2.0,
    ),
    ch(Key::Q, 'q', 'Q', 3, 2.0),
    ch(Key::W, 'w', 'W', 3, 3.0),
    ch(Key::E, 'e', 'E', 3, 4.0),
    ch(Key::R, 'r', 'R', 3, 5.0),
    ch(Key::T, 't', 'T', 3, 6.0),
    ch(Key::Y, 'y', 'Y', 3, 7.0),
    ch(Key::U, 'u', 'U', 3, 8.0),
    ch(Key::I, 'i', 'I', 3, 9.0),
    ch(Key::O, 'o', 'O', 3, 10.0),
    ch(Key::P, 'p', 'P', 3, 11.0),
    ch(Key::OpenBracket, '[', '{', 3, 12.0),
    ch(Key::CloseBracket, ']', '}', 3, 13.0),
    ch(Key::Backslash, '\\', '|', 3, 14.0),
    named(Key::Delete, "Del", true, 3, NAV),
    named(Key::End, "End", true, 3, NAV + 1.0),
    named(Key::PageDown, "PgDn", true, 3, NAV + 2.0),
    wide(Cap::Caps, 4, 0.0, 2.0),
    ch(Key::A, 'a', 'A', 4, 2.0),
    ch(Key::S, 's', 'S', 4, 3.0),
    ch(Key::D, 'd', 'D', 4, 4.0),
    ch(Key::F, 'f', 'F', 4, 5.0),
    ch(Key::G, 'g', 'G', 4, 6.0),
    ch(Key::H, 'h', 'H', 4, 7.0),
    ch(Key::J, 'j', 'J', 4, 8.0),
    ch(Key::K, 'k', 'K', 4, 9.0),
    ch(Key::L, 'l', 'L', 4, 10.0),
    ch(Key::Semicolon, ';', ':', 4, 11.0),
    ch(Key::Quote, '\'', '"', 4, 12.0),
    wide(Cap::Enter, 4, 13.0, 2.0),
    wide(Cap::Shift, 5, 0.0, 2.0),
    ch(Key::Z, 'z', 'Z', 5, 2.0),
    ch(Key::X, 'x', 'X', 5, 3.0),
    ch(Key::C, 'c', 'C', 5, 4.0),
    ch(Key::V, 'v', 'V', 5, 5.0),
    ch(Key::B, 'b', 'B', 5, 6.0),
    ch(Key::N, 'n', 'N', 5, 7.0),
    ch(Key::M, 'm', 'M', 5, 8.0),
    ch(Key::Comma, ',', '<', 5, 9.0),
    ch(Key::Period, '.', '>', 5, 10.0),
    ch(Key::Slash, '/', '?', 5, 11.0),
    wide(Cap::Shift, 5, 12.0, 3.0),
    named(Key::ArrowUp, "", true, 5, NAV + 1.0),
    wide(Cap::Ctrl, 6, 0.0, 2.0),
    wide(Cap::Alt, 6, 2.0, 2.0),
    wide(Cap::Space, 6, 4.0, 7.0),
    wide(Cap::Alt, 6, 11.0, 2.0),
    wide(Cap::Ctrl, 6, 13.0, 2.0),
    named(Key::ArrowLeft, "", true, 6, NAV),
    named(Key::ArrowDown, "", true, 6, NAV + 1.0),
    named(Key::ArrowRight, "", true, 6, NAV + 2.0),
];

pub const HOME_KEY: Key = Key::G;
