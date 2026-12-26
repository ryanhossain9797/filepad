use std::path::PathBuf;
use std::time::Instant;

use super::SPINNER_AFTER;
use crate::embedded;
use crate::files::entries::Entry;
use crate::files::facts::Facts;
use crate::input::Input;
use crate::ui::popup::{Choice, Confirm, Outcome, Popup};
use crate::ui::widgets::Icon;
use crate::worker::{Job, Message};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ItemAction {
    Play,
    View,
    Run,
    AddToSteam,
    AddToSidebar,
    Cut,
    Copy,
    Rename,
    Edit,
    MakeExecutable,
    Compress,
    Extract,
    Restore,
    Trash,
    Delete,
}

const ORDER: [ItemAction; 14] = [
    ItemAction::Play,
    ItemAction::View,
    ItemAction::Run,
    ItemAction::AddToSteam,
    ItemAction::AddToSidebar,
    ItemAction::Cut,
    ItemAction::Copy,
    ItemAction::Rename,
    ItemAction::Edit,
    ItemAction::MakeExecutable,
    ItemAction::Compress,
    ItemAction::Extract,
    ItemAction::Trash,
    ItemAction::Delete,
];

#[derive(Clone, Copy)]
pub(super) enum Subject {
    File(Facts),
    Folder { in_sidebar: bool },
}

#[derive(Clone, Copy)]
pub(super) struct Context {
    pub steam: bool,
}

impl ItemAction {
    pub(super) fn label(self) -> &'static str {
        self.option().1
    }

    fn option(self) -> (Icon, &'static str) {
        match self {
            ItemAction::Play => (Icon::Play, "Play"),
            ItemAction::View => (Icon::View, "View"),
            ItemAction::Run => (Icon::Run, "Run"),
            ItemAction::AddToSteam => (Icon::Library, "Add to Steam"),
            ItemAction::AddToSidebar => (Icon::Bookmark, "Add to sidebar"),
            ItemAction::Cut => (Icon::Cut, "Cut"),
            ItemAction::Copy => (Icon::Copy, "Copy"),
            ItemAction::Rename => (Icon::Rename, "Rename"),
            ItemAction::Edit => (Icon::Edit, "Edit"),
            ItemAction::MakeExecutable => (Icon::MakeExecutable, "Make executable"),
            ItemAction::Compress => (Icon::Compress, "Compress"),
            ItemAction::Extract => (Icon::Extract, "Extract"),
            ItemAction::Restore => (Icon::Restore, "Restore"),
            ItemAction::Trash => (Icon::Trash, "Trash"),
            ItemAction::Delete => (Icon::Delete, "Delete"),
        }
    }

    fn applies(self, subjects: &[Subject], context: Context) -> bool {
        let file = |rule: fn(&Facts) -> bool| matches!(subjects, [Subject::File(f)] if rule(f));
        match self {
            ItemAction::Play => file(|f| f.media),
            ItemAction::View => file(|f| f.viewable),
            ItemAction::Run => file(|f| f.runs()),
            ItemAction::AddToSteam => context.steam && file(|f| f.launcher || f.runs()),
            ItemAction::MakeExecutable => file(|f| f.program && f.executable == Some(false)),
            ItemAction::Edit => file(|f| f.text),
            ItemAction::AddToSidebar => {
                matches!(subjects, [Subject::Folder { in_sidebar: false }])
            }
            ItemAction::Rename => subjects.len() == 1,
            ItemAction::Extract => subjects
                .iter()
                .all(|s| matches!(s, Subject::File(f) if f.archive)),
            ItemAction::Restore => false,
            ItemAction::Cut
            | ItemAction::Copy
            | ItemAction::Compress
            | ItemAction::Trash
            | ItemAction::Delete => true,
        }
    }

    fn choice(self, count: usize) -> Choice<ItemAction> {
        let mut choice = Choice::new(self, self.option());
        choice.danger = self == ItemAction::Delete;
        choice.confirm = match (self, count) {
            (ItemAction::Delete, 1) => Some("Delete forever? This can't be undone.".to_owned()),
            (ItemAction::Delete, n) => {
                Some(format!("Delete {n} items forever? This can't be undone."))
            }
            (ItemAction::Trash, 1) => Some("Move to Trash?".to_owned()),
            (ItemAction::Trash, n) => Some(format!("Move {n} items to Trash?")),
            _ => None,
        }
        .map(|prompt| Confirm {
            prompt,
            yes: match self {
                ItemAction::Delete => (Icon::Delete, "Delete forever"),
                _ => (Icon::Trash, "Move to Trash"),
            },
        });
        choice
    }
}

pub(super) struct ItemMenu {
    pub targets: Vec<PathBuf>,
    pub popup: Popup<ItemAction>,
    reading: Option<Reading>,
}

struct Reading {
    job: Job<(), Facts>,
    since: Instant,
    context: Context,
}

impl ItemMenu {
    pub(super) fn new(targets: Vec<PathBuf>, subjects: &[Subject], context: Context) -> Self {
        let choices = ORDER
            .into_iter()
            .map(|action| Choice {
                enabled: action.applies(subjects, context),
                ..action.choice(targets.len())
            })
            .collect();
        Self {
            popup: Popup::with_enable_all("item-popup", choices),
            targets,
            reading: None,
        }
    }

    pub(super) fn reading(
        targets: Vec<PathBuf>,
        entry: Entry,
        context: Context,
        ctx: &egui::Context,
    ) -> Self {
        let named = Facts::from_name(&entry);
        let job = Job::spawn(
            "inspect",
            embedded::wake(ctx),
            move |_, _| Facts::of(&entry, true),
            move || named,
        );
        ctx.request_repaint_after(SPINNER_AFTER);
        Self {
            reading: Some(Reading {
                job,
                since: Instant::now(),
                context,
            }),
            ..Self::new(targets, &[Subject::File(named)], context)
        }
    }

    pub(super) fn poll(&mut self) {
        let Some(reading) = &self.reading else {
            return;
        };
        let Some(facts) = reading
            .job
            .poll()
            .into_iter()
            .find_map(|message| match message {
                Message::Finished(facts) => Some(facts),
                Message::Progress(()) => None,
            })
        else {
            return;
        };
        let context = reading.context;
        let targets = std::mem::take(&mut self.targets);
        *self = Self::new(targets, &[Subject::File(facts)], context);
    }

    pub(super) fn is_reading(&self) -> bool {
        self.reading.is_some()
    }

    pub(super) fn shown(&self) -> bool {
        self.reading
            .as_ref()
            .is_none_or(|reading| reading.since.elapsed() >= SPINNER_AFTER)
    }

    pub(super) fn handle(&mut self, input: Input) -> Outcome<ItemAction> {
        match (&self.reading, input) {
            (None, input) => self.popup.handle(input),
            (Some(_), Input::Back | Input::Menu) => Outcome::Close,
            (Some(_), _) => Outcome::Stay,
        }
    }

    pub(super) fn trashed(targets: Vec<PathBuf>) -> Self {
        let choices = [ItemAction::Restore, ItemAction::Delete]
            .into_iter()
            .map(|action| action.choice(targets.len()))
            .collect();
        Self {
            popup: Popup::new("item-popup", choices),
            targets,
            reading: None,
        }
    }

    pub(super) fn empty_trash(targets: Vec<PathBuf>) -> Self {
        let choice = ItemAction::Delete.choice(targets.len());
        Self {
            popup: Popup::confirm("item-popup", choice),
            targets,
            reading: None,
        }
    }
}

#[cfg(test)]
mod tests;
