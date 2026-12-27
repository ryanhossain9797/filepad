use std::path::PathBuf;

use crate::files::entries::{Entry, Object};
use crate::files::facts::Facts;
use crate::ui::popup::{Choice, Confirm, Popup};
use crate::ui::widgets::Icon;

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

    fn needs_regular(self) -> bool {
        matches!(
            self,
            ItemAction::Play
                | ItemAction::View
                | ItemAction::Run
                | ItemAction::AddToSteam
                | ItemAction::MakeExecutable
                | ItemAction::Edit
                | ItemAction::Extract
        )
    }

    pub(super) fn refusal(self, targets: &[Entry]) -> Option<String> {
        let odd = targets.iter().find(|e| e.object != Object::Regular)?;
        self.needs_regular().then(|| {
            format!(
                "{} works on regular files, and {} isn't one",
                self.label(),
                odd.name
            )
        })
    }

    fn applies(self, subjects: &[Subject], context: Context) -> bool {
        let regular = subjects
            .iter()
            .all(|s| matches!(s, Subject::File(f) if f.regular));
        if self.needs_regular() && !regular {
            return false;
        }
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
        }
    }

    pub(super) fn opens(
        targets: Vec<PathBuf>,
        facts: Facts,
        context: Context,
    ) -> super::working::Then {
        Box::new(move |app: &mut super::Filepad| {
            let menu = Self::new(targets, &[Subject::File(facts)], context);
            app.show_overlay(super::Overlay::Item(menu));
        })
    }

    pub(super) fn trashed(targets: Vec<PathBuf>) -> Self {
        let choices = [ItemAction::Restore, ItemAction::Delete]
            .into_iter()
            .map(|action| action.choice(targets.len()))
            .collect();
        Self {
            popup: Popup::new("item-popup", choices),
            targets,
        }
    }

    pub(super) fn empty_trash(targets: Vec<PathBuf>) -> Self {
        let choice = ItemAction::Delete.choice(targets.len());
        Self {
            popup: Popup::confirm("item-popup", choice),
            targets,
        }
    }
}

#[cfg(test)]
mod tests;
