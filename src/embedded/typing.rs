use egui::text::{CCursor, CCursorRange, CharIndex};
use egui::{Context, Event, Id, Modifiers, TextEdit};

use crate::platform::clipboard::Clipboard;
use crate::ui::keyboard::{Meta, Press};

pub fn send(ctx: &Context, press: &Press) {
    ctx.input_mut(|input| match press {
        Press::Text(text) => input.events.push(Event::Text(text.clone())),
        Press::Key { key, modifiers, .. } => key_events(&mut input.events, *key, *modifiers),
        Press::Enter => key_events(&mut input.events, egui::Key::Enter, Modifiers::NONE),
        Press::Meta(_) => {}
    });
}

fn key_events(events: &mut Vec<Event>, key: egui::Key, modifiers: Modifiers) {
    for pressed in [true, false] {
        events.push(Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        });
    }
}

fn range(ctx: &Context, id: Id) -> Option<(usize, usize)> {
    let [start, end] = TextEdit::load_state(ctx, id)?
        .cursor
        .char_range()?
        .sorted_cursors();
    Some((start.index.0, end.index.0))
}

pub fn has_selection(ctx: &Context, id: Id) -> bool {
    range(ctx, id).is_some_and(|(start, end)| start != end)
}

pub fn edit(
    ctx: &Context,
    id: Id,
    text: &mut String,
    meta: Meta,
    clipboard: &mut Clipboard,
    single_line: bool,
) -> Edited {
    let chars = text.chars().count();
    let selection = range(ctx, id).unwrap_or((chars, chars));
    let pasted = if meta == Meta::Paste {
        let Some(text) = clipboard.text() else {
            return Edited::NothingToPaste;
        };
        Some(pasted(&text, single_line))
    } else {
        None
    };
    let Some(outcome) = apply(text, selection, meta, pasted) else {
        return Edited::Unchanged;
    };
    if let Some(copied) = outcome.copied {
        clipboard.set_text(copied);
    }
    let changed = outcome.text != *text;
    *text = outcome.text;
    let mut state = TextEdit::load_state(ctx, id).unwrap_or_default();
    state.cursor.set_char_range(Some(CCursorRange::two(
        CCursor::new(CharIndex(outcome.cursor.0)),
        CCursor::new(CharIndex(outcome.cursor.1)),
    )));
    state.store(ctx, id);
    if changed {
        Edited::Changed
    } else {
        Edited::Unchanged
    }
}

fn pasted(text: &str, single_line: bool) -> String {
    if single_line {
        text.replace(['\r', '\n'], "")
    } else {
        text.replace("\r\n", "\n").replace('\r', "\n")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edited {
    Changed,
    Unchanged,
    NothingToPaste,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Outcome {
    pub text: String,
    pub cursor: (usize, usize),
    pub copied: Option<String>,
}

pub fn apply(
    text: &str,
    (start, end): (usize, usize),
    meta: Meta,
    pasted: Option<String>,
) -> Option<Outcome> {
    let byte = |chars: usize| {
        text.char_indices()
            .nth(chars)
            .map_or(text.len(), |(i, _)| i)
    };
    let (from, to) = (byte(start), byte(end));
    let selected = &text[from..to];
    let without = || format!("{}{}", &text[..from], &text[to..]);
    let outcome = |text: String, cursor, copied| {
        Some(Outcome {
            text,
            cursor,
            copied,
        })
    };
    match meta {
        Meta::SelectAll => outcome(text.to_owned(), (0, text.chars().count()), None),
        Meta::Hide => None,
        _ if meta.needs_selection() && start == end => None,
        Meta::Copy => outcome(text.to_owned(), (start, end), Some(selected.to_owned())),
        Meta::Cut => outcome(without(), (start, start), Some(selected.to_owned())),
        Meta::Delete => outcome(without(), (start, start), None),
        Meta::Crop => {
            let kept = selected.to_owned();
            let len = kept.chars().count();
            outcome(kept, (0, len), None)
        }
        Meta::Paste => {
            let pasted = pasted?;
            let at = start + pasted.chars().count();
            outcome(
                format!("{}{pasted}{}", &text[..from], &text[to..]),
                (at, at),
                None,
            )
        }
    }
}

#[cfg(test)]
mod tests;
