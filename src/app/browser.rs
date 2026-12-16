use std::path::{Path, PathBuf};
use std::time::Instant;

use ::trash::TrashItem;

use super::Focus;
use crate::files::entries::{Entry, Kind};
use crate::files::listing::Folder;
use crate::platform::storage::MountRequest;

pub(super) enum View {
    Folder,
    Trash(Vec<TrashItem>),
    Settings(Page),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Page {
    Main,
    Diagnostics,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Keep {
    pub sel: usize,
    pub focus: Focus,
    pub scroll: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Intent {
    Open,
    Refresh(Keep),
}

pub(super) struct Request {
    pub id: u64,
    pub dir: PathBuf,
    pub trash: bool,
    pub select: Option<PathBuf>,
    pub intent: Intent,
    pub since: Instant,
    pub focus: Focus,
}

pub(super) struct Cursor {
    pub keep: Keep,
    pub highlighted: Option<PathBuf>,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Refresh {
    Skip,
    Climb(PathBuf),
    List,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Up {
    Stay,
    Settings,
    Folder { parent: PathBuf, came_from: PathBuf },
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Restore {
    Nothing,
    Scroll(bool),
    Tile(usize),
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Arrival {
    pub fresh: bool,
    pub entry: Option<usize>,
    pub restore: Restore,
    pub focus: Option<Focus>,
}

pub(super) struct Browser {
    view: View,
    dir: PathBuf,
    resolved: PathBuf,
    entries: Vec<Entry>,
    drive: Option<String>,
    shown: bool,
    pending: Option<Request>,
    issued: u64,
    again: bool,
    mount: Option<MountRequest>,
}

impl Browser {
    pub fn new(home: PathBuf) -> Self {
        Self {
            view: View::Folder,
            resolved: home.clone(),
            dir: home,
            entries: Vec::new(),
            drive: None,
            shown: false,
            pending: None,
            issued: 0,
            again: false,
            mount: None,
        }
    }

    pub fn view(&self) -> &View {
        &self.view
    }

    pub fn cwd(&self) -> &Path {
        &self.dir
    }

    pub fn resolved(&self) -> &Path {
        &self.resolved
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn drive(&self) -> Option<&str> {
        self.drive.as_deref()
    }

    pub fn in_trash(&self) -> bool {
        matches!(self.view, View::Trash(_))
    }

    pub fn in_settings(&self) -> bool {
        matches!(self.view, View::Settings(_))
    }

    pub fn trashed(&self) -> &[TrashItem] {
        match &self.view {
            View::Trash(items) => items,
            View::Folder | View::Settings(_) => &[],
        }
    }

    pub fn pending(&self) -> Option<&Request> {
        self.pending.as_ref()
    }

    pub fn opening(&self) -> Option<&Request> {
        self.pending.as_ref().filter(|r| r.intent == Intent::Open)
    }

    pub fn shown(&self) -> bool {
        self.shown
    }

    #[cfg(test)]
    pub fn issued(&self) -> u64 {
        self.issued
    }

    pub fn open(
        &mut self,
        dir: PathBuf,
        trash: bool,
        select: Option<PathBuf>,
        focus: Focus,
        now: Instant,
    ) {
        self.mount = None;
        self.issue(dir, trash, select, Intent::Open, focus, now);
    }

    pub fn refresh(
        &mut self,
        cursor: Cursor,
        now: Instant,
        mut exists: impl FnMut(&Path) -> bool,
    ) -> Refresh {
        match &self.pending {
            Some(request) if request.intent == Intent::Open => return Refresh::Skip,
            Some(_) => {
                self.again = true;
                return Refresh::Skip;
            }
            None => {}
        }
        if self.in_settings() {
            return Refresh::Skip;
        }
        let trash = self.in_trash();
        if !trash && !exists(&self.dir) {
            let mut dir = self.dir.clone();
            while !exists(&dir) && dir.pop() {}
            return Refresh::Climb(dir);
        }
        let focus = cursor.keep.focus;
        self.issue(
            self.dir.clone(),
            trash,
            cursor.highlighted,
            Intent::Refresh(cursor.keep),
            focus,
            now,
        );
        Refresh::List
    }

    fn issue(
        &mut self,
        dir: PathBuf,
        trash: bool,
        select: Option<PathBuf>,
        intent: Intent,
        focus: Focus,
        now: Instant,
    ) {
        self.issued += 1;
        self.pending = Some(Request {
            id: self.issued,
            dir,
            trash,
            select,
            intent,
            since: now,
            focus,
        });
        self.again = false;
    }

    pub fn accept(&mut self, id: u64) -> Option<Request> {
        self.pending.take_if(|request| request.id == id)
    }

    pub fn take_again(&mut self) -> bool {
        std::mem::take(&mut self.again)
    }

    pub fn recovers(&self, failed: &Request, exists: impl FnOnce(&Path) -> bool) -> bool {
        failed.intent == Intent::Open
            && !self.in_settings()
            && (self.in_trash() || exists(&self.dir))
    }

    pub fn arrive(
        &mut self,
        request: Request,
        folder: Folder,
        drive: Option<String>,
        show_hidden: bool,
        cursor: Cursor,
    ) -> Arrival {
        let Request {
            dir,
            trash,
            mut select,
            mut intent,
            focus,
            ..
        } = request;
        if let Intent::Refresh(_) = intent
            && dir == self.dir
        {
            select = cursor.highlighted;
            intent = Intent::Refresh(cursor.keep);
        }
        let same_place = dir == self.dir
            && match self.view {
                View::Folder => !trash,
                View::Trash(_) => trash,
                View::Settings(_) => false,
            };
        let mut entries = folder.entries;
        if !show_hidden && !trash {
            entries.retain(|e| !e.hidden);
        }
        let entry = select
            .as_ref()
            .and_then(|path| {
                entries
                    .iter()
                    .position(|e| e.kind != Kind::Parent && &e.path == path)
            })
            .or_else(|| entries.iter().position(|e| e.kind != Kind::Parent));
        let (restore, focus) = match intent {
            Intent::Refresh(keep) => {
                let kept = entry
                    .and_then(|i| entries.get(i))
                    .is_some_and(|e| select.as_ref() == Some(&e.path));
                let restore = if kept {
                    Restore::Scroll(keep.scroll)
                } else {
                    Restore::Tile(keep.sel)
                };
                (restore, Some(keep.focus))
            }
            Intent::Open => (
                Restore::Nothing,
                (cursor.keep.focus == focus).then_some(Focus::Grid),
            ),
        };
        self.view = if trash {
            View::Trash(folder.trashed)
        } else {
            View::Folder
        };
        self.dir = dir;
        self.resolved = folder.resolved;
        self.entries = entries;
        self.drive = drive.filter(|_| !trash);
        self.shown = true;
        Arrival {
            fresh: !same_place,
            entry,
            restore,
            focus,
        }
    }

    pub fn show_settings(&mut self, page: Page, home: PathBuf) {
        self.pending = None;
        self.again = false;
        self.mount = None;
        self.entries = match page {
            Page::Main => Vec::new(),
            Page::Diagnostics => vec![Entry::parent(PathBuf::from("Settings"))],
        };
        self.view = View::Settings(page);
        self.resolved.clone_from(&home);
        self.dir = home;
        self.drive = None;
        self.shown = true;
    }

    pub fn up(&self) -> Up {
        let here = match self.opening() {
            Some(request) if request.trash => return Up::Stay,
            Some(request) => request.dir.clone(),
            None => match self.view {
                View::Settings(Page::Diagnostics) => return Up::Settings,
                View::Settings(Page::Main) | View::Trash(_) => return Up::Stay,
                View::Folder => self.dir.clone(),
            },
        };
        match here.parent() {
            Some(parent) => Up::Folder {
                parent: parent.to_owned(),
                came_from: here,
            },
            None => Up::Stay,
        }
    }

    pub fn affected_by_removal(&self, removed: &Path) -> bool {
        match self.opening() {
            Some(request) => request.dir.starts_with(removed),
            None => self.dir.starts_with(removed) || self.resolved.starts_with(removed),
        }
    }

    pub fn mount(&self) -> Option<&MountRequest> {
        self.mount.as_ref()
    }

    pub fn set_mount(&mut self, mount: Option<MountRequest>) {
        self.mount = mount;
    }

    pub fn take_mount(&mut self) -> Option<MountRequest> {
        self.mount.take()
    }

    pub fn forget_mount(&mut self) {
        self.mount = None;
    }

    pub fn mount_finished(&mut self, request: &MountRequest) -> bool {
        self.mount.take_if(|mount| mount == request).is_some()
    }
}

#[cfg(test)]
mod tests;
