use std::path::{Path, PathBuf};

use crate::files::entries::{self, Entry};
use crate::files::operation::Operation;
use crate::files::ops::Conflict;
use crate::ui::popup::{Choice, Header};
use crate::ui::widgets::Icon;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StageAction {
    Paste(Conflict),
    Extract(Conflict),
    Clear,
}

impl StageAction {
    fn option(self) -> (Icon, &'static str) {
        match self {
            StageAction::Paste(Conflict::Overwrite) => (Icon::PasteOver, "Paste (overwrite)"),
            StageAction::Paste(Conflict::Fail) => (Icon::Paste, "Paste"),
            StageAction::Paste(Conflict::Rename) => (Icon::Rename, "Paste (rename)"),
            StageAction::Extract(Conflict::Overwrite) => (Icon::ExtractOver, "Extract (overwrite)"),
            StageAction::Extract(Conflict::Fail) => (Icon::Extract, "Extract"),
            StageAction::Extract(Conflict::Rename) => (Icon::Rename, "Extract (rename)"),
            StageAction::Clear => (Icon::Clear, "Clear"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StageOp {
    Cut,
    Copy,
    Extract,
}

impl StageOp {
    pub fn tile_icon(self) -> Icon {
        match self {
            StageOp::Cut | StageOp::Copy => Icon::Paste,
            StageOp::Extract => Icon::Extract,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            StageOp::Cut | StageOp::Copy => "Paste…",
            StageOp::Extract => "Extract…",
        }
    }

    pub fn choices(self) -> Vec<Choice<StageAction>> {
        let actions: &[StageAction] = match self {
            StageOp::Cut | StageOp::Copy => &[
                StageAction::Paste(Conflict::Overwrite),
                StageAction::Paste(Conflict::Fail),
                StageAction::Paste(Conflict::Rename),
                StageAction::Clear,
            ],
            StageOp::Extract => &[
                StageAction::Extract(Conflict::Overwrite),
                StageAction::Extract(Conflict::Fail),
                StageAction::Extract(Conflict::Rename),
                StageAction::Clear,
            ],
        };
        actions
            .iter()
            .map(|&action| Choice::new(action, action.option()))
            .collect()
    }
}

pub struct Staged {
    pub op: StageOp,
    pub from_dir: PathBuf,
    pub from_resolved: PathBuf,
    pub items: Vec<Entry>,
}

impl Staged {
    pub fn paste(&self, into: &Path, conflict: Conflict) -> Operation {
        let pairs = self
            .items
            .iter()
            .map(|item| {
                let name = item.path.file_name().unwrap_or_default();
                (item.path.clone(), into.join(name))
            })
            .collect();
        if self.op == StageOp::Copy {
            Operation::Copy { pairs, conflict }
        } else {
            Operation::Move { pairs, conflict }
        }
    }

    pub fn title(&self) -> String {
        match self.items.as_slice() {
            [one] => one.name.clone(),
            items => entries::items(items.len()),
        }
    }

    pub fn notice(&self) -> String {
        let title = self.title();
        match self.op {
            StageOp::Cut => format!("Cut {title}"),
            StageOp::Copy => format!("Copied {title}"),
            StageOp::Extract => format!("Ready to extract {title}"),
        }
    }

    pub fn detail(&self) -> String {
        let dir = self.from_dir.display();
        let from = match self.op {
            StageOp::Cut => format!("Cut from {dir}"),
            StageOp::Copy => format!("Copied from {dir}"),
            StageOp::Extract => format!("To extract, from {dir}"),
        };
        match self.items.as_slice() {
            [_] => from,
            items => format!("{} · {from}", entries::summary(items)),
        }
    }

    pub fn header(&self) -> Header<'_> {
        match self.items.as_slice() {
            [one] => Header::One(one, self.detail(), None),
            items => Header::Many(items.len(), self.detail()),
        }
    }
}
