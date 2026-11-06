use std::path::PathBuf;

use crate::files::entries::{self, Entry};
use crate::files::ops::Conflict;
use crate::ui::popup::{Header, StageAction};
use crate::ui::widgets::ActionIcon;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StageOp {
    Cut,
    Copy,
    Extract,
}

impl StageOp {
    pub fn tile_icon(self) -> ActionIcon {
        match self {
            StageOp::Cut | StageOp::Copy => ActionIcon::Paste,
            StageOp::Extract => ActionIcon::Extract,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            StageOp::Cut | StageOp::Copy => "Paste…",
            StageOp::Extract => "Extract…",
        }
    }

    pub fn actions(self) -> &'static [StageAction] {
        match self {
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
        }
    }
}

pub struct Staged {
    pub op: StageOp,
    pub from_dir: PathBuf,
    pub items: Vec<Entry>,
}

impl Staged {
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
