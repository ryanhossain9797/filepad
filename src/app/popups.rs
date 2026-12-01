use std::fs;
use std::path::{Path, PathBuf};

use egui::Ui;

use super::staging::{StageOp, Staged};
use super::{Filepad, Focus, Overlay, Screen, display_name, entries_at};
use crate::embedded::editor::Editor;
use crate::embedded::viewer::{self, Viewer};
use crate::embedded::{EmbeddedApp, NameApp};
use crate::files::archive;
use crate::files::entries::{self, Entry, Kind};
use crate::files::file_type::FileType;
use crate::files::operation::Operation;
use crate::files::ops::{self, Conflict};
use crate::files::picture;
use crate::files::trash;
use crate::platform::steam_client;
use crate::ui::popup::{
    Applies, FileActions, Header, ItemAction, ItemPopup, Outcome, StageAction, StagePopup,
};

impl Filepad {
    pub(super) fn popup_targets(&self) -> Vec<PathBuf> {
        let ticked = self
            .entries
            .iter()
            .filter(|e| self.selected.contains(&e.path));
        let highlighted = self.entry_at(self.grid_sel).into_iter();
        let targets: Vec<&Entry> = if self.select_mode && !self.selected.is_empty() {
            ticked.collect()
        } else {
            highlighted.collect()
        };
        targets
            .into_iter()
            .filter(|e| e.kind != Kind::Parent)
            .map(|e| e.path.clone())
            .collect()
    }

    pub(super) fn open_popup(&mut self) {
        let targets = self.popup_targets();
        if targets.is_empty() {
            return;
        }
        let entries = entries_at(&self.entries, &targets);
        let applies = match entries.as_slice() {
            _ if self.trash.is_some() => Applies::Trashed,
            [one] if one.kind == Kind::File => Applies::File(FileActions {
                archive: archive::is_archive(&one.path),
                playable: matches!(one.file_type, FileType::Video | FileType::Audio),
                viewable: one.file_type == FileType::Image && picture::viewable(&one.path),
                add_to_steam: self.steam.is_some() && steam_client::can_add(&one.path),
                make_executable: ops::can_make_executable(&one.path),
            }),
            [one] => Applies::Folder {
                add_to_sidebar: self.folder_index(&one.path).is_none(),
            },
            many => Applies::Many {
                archives: many
                    .iter()
                    .all(|e| e.kind == Kind::File && archive::is_archive(&e.path)),
            },
        };
        self.show_overlay(Overlay::Item(ItemPopup::new(targets, applies)));
    }

    pub(super) fn unstage(&mut self) {
        self.staged = None;
        if matches!(self.screen, Screen::Browser(Overlay::Stage(_))) {
            self.close_overlay();
        }
    }

    pub(super) fn open_stage_popup(&mut self) {
        if let Some(staged) = &self.staged {
            let popup = StagePopup::new(staged.op.actions());
            self.show_overlay(Overlay::Stage(popup));
        }
    }

    pub(super) fn item_popup(&mut self, ui: &Ui) {
        let Screen::Browser(Overlay::Item(popup)) = &self.screen else {
            return;
        };
        let targets = entries_at(&self.entries, &popup.targets);
        if targets.len() != popup.targets.len() {
            self.close_overlay();
            return;
        }
        let detail = match targets.as_slice() {
            [one] => self.detail(one),
            many => entries::summary(many.iter().copied()),
        };
        let Screen::Browser(Overlay::Item(popup)) = &mut self.screen else {
            return;
        };
        let targets = entries_at(&self.entries, &popup.targets);
        let header = match targets.as_slice() {
            [one] => Header::One(one, detail, self.thumbnails.get(one)),
            many => Header::Many(many.len(), detail),
        };
        let outcome = popup.show(ui.ctx(), &header);
        self.on_popup(outcome);
    }

    pub(super) fn on_popup(&mut self, outcome: Outcome<ItemAction>) {
        match outcome {
            Outcome::Stay => {}
            Outcome::Close => self.close_overlay(),
            Outcome::Run(action) => {
                if let Overlay::Item(popup) = self.take_overlay() {
                    self.run(action, popup.targets);
                }
            }
        }
    }

    fn run_in_trash(&mut self, action: ItemAction, targets: &[PathBuf]) {
        let items: Vec<_> = self
            .trash
            .iter()
            .flatten()
            .filter(|item| targets.contains(&trash::key(item)))
            .cloned()
            .collect();
        match action {
            ItemAction::Restore => self.start(Operation::Restore(items)),
            ItemAction::Delete => self.start(Operation::Purge(items)),
            _ => {}
        }
    }

    fn open_viewer(&mut self, path: &Path) {
        let images: Vec<viewer::Image> = self
            .entries
            .iter()
            .filter(|e| {
                e.kind == Kind::File && e.file_type == FileType::Image && picture::viewable(&e.path)
            })
            .map(|e| viewer::Image {
                path: e.path.clone(),
                name: e.name.clone(),
                size: e.size,
            })
            .collect();
        let index = images.iter().position(|i| i.path == path).unwrap_or(0);
        self.leave_select_mode();
        let viewer = Viewer::open(images, index, &self.egui_ctx);
        self.open_app(EmbeddedApp::Viewer(viewer));
    }

    fn run(&mut self, action: ItemAction, targets: Vec<PathBuf>) {
        if self.trash.is_some() {
            self.run_in_trash(action, &targets);
            return;
        }
        let entries: Vec<Entry> = entries_at(&self.entries, &targets)
            .into_iter()
            .cloned()
            .collect();
        match (action, entries.as_slice()) {
            (ItemAction::Cut | ItemAction::Copy | ItemAction::Extract, _) => {
                let op = match action {
                    ItemAction::Cut => StageOp::Cut,
                    ItemAction::Copy => StageOp::Copy,
                    _ => StageOp::Extract,
                };
                let staged = Staged {
                    op,
                    from_dir: self.cwd.clone(),
                    items: entries,
                };
                self.show_info(staged.notice());
                self.staged = Some(staged);
                self.leave_select_mode();
            }
            (ItemAction::Trash, _) => self.start(Operation::Trash(targets)),
            (ItemAction::Delete, _) => self.start(Operation::Delete(targets)),
            (ItemAction::Compress, items) => {
                let (title, single_file) = match items {
                    [one] => (one.name.clone(), one.kind == Kind::File),
                    many => (entries::items(many.len()), false),
                };
                let app = NameApp::compress(self.cwd.clone(), targets, title, single_file);
                self.open_app(EmbeddedApp::Name(app));
            }
            (ItemAction::AddToSidebar, [one]) => {
                self.leave_select_mode();
                self.add_folder(one.path.clone());
            }
            (ItemAction::Rename, [one]) => {
                let app =
                    NameApp::rename(one.path.clone(), one.name.clone(), one.kind == Kind::File);
                self.open_app(EmbeddedApp::Name(app));
            }
            (ItemAction::AddToSteam, [one]) => {
                if let Some(steam) = &self.steam {
                    match steam.add(&one.path) {
                        Ok(()) => self.show_info(format!("Asked Steam to add {}", one.name)),
                        Err(why) => {
                            self.show_error(format!("Couldn't add {} to Steam: {why}", one.name));
                        }
                    }
                }
                self.leave_select_mode();
            }
            (ItemAction::MakeExecutable, [one]) => {
                match ops::make_executable(&one.path) {
                    Ok(()) => self.show_info(format!("Made {} executable", one.name)),
                    Err(why) => {
                        self.show_error(format!("Couldn't make {} executable: {why}", one.name));
                    }
                }
                self.leave_select_mode();
                self.reload();
            }
            (ItemAction::Play, [one]) => {
                match self.video.open(
                    &one.path,
                    one.name.clone(),
                    &self.egui_ctx,
                    self.settings.player_volume,
                ) {
                    Ok(player) => {
                        self.leave_select_mode();
                        self.open_app(EmbeddedApp::Player(player));
                    }
                    Err(why) => self.show_error(format!("Can't play {}: {why}", one.name)),
                }
            }
            (ItemAction::View, [one]) => self.open_viewer(&one.path),
            (ItemAction::Edit, [one]) => match Editor::open(&one.path, one.name.clone()) {
                Ok(editor) => {
                    self.leave_select_mode();
                    self.open_app(EmbeddedApp::Editor(editor));
                }
                Err(why) => self.show_error(why),
            },
            (
                ItemAction::Rename
                | ItemAction::AddToSteam
                | ItemAction::AddToSidebar
                | ItemAction::MakeExecutable
                | ItemAction::Play
                | ItemAction::View
                | ItemAction::Edit
                | ItemAction::Restore,
                _,
            ) => {}
        }
    }

    pub(super) fn stage_popup(&mut self, ui: &Ui) {
        let Screen::Browser(Overlay::Stage(popup)) = &mut self.screen else {
            return;
        };
        let Some(staged) = &self.staged else {
            self.close_overlay();
            return;
        };
        let outcome = popup.show(ui.ctx(), &staged.header());
        self.on_stage_popup(outcome);
    }

    pub(super) fn on_stage_popup(&mut self, outcome: Outcome<StageAction>) {
        match outcome {
            Outcome::Stay => {}
            Outcome::Close => self.close_overlay(),
            Outcome::Run(action) => {
                self.close_overlay();
                match action {
                    StageAction::Paste(conflict) => self.paste(conflict),
                    StageAction::Extract(conflict) => self.extract_here(conflict),
                    StageAction::Clear => {
                        self.unstage();
                        self.focus = Focus::Grid;
                    }
                }
            }
        }
    }

    pub(super) fn extract_here(&mut self, conflict: Conflict) {
        let Some(staged) = &self.staged else {
            return;
        };
        let operation = Operation::Extract {
            archives: staged.items.iter().map(|e| e.path.clone()).collect(),
            into: self.cwd.clone(),
            conflict,
        };
        self.unstage();
        self.focus = Focus::Grid;
        self.start(operation);
    }

    pub(super) fn paste(&mut self, conflict: Conflict) {
        let Some(staged) = &self.staged else {
            return;
        };
        let is_copy = staged.op == StageOp::Copy;
        if staged.from_dir == self.cwd && !(is_copy && conflict == Conflict::Rename) {
            self.show_info(format!("{} already here", staged.title()));
            return;
        }
        let pairs: Vec<(PathBuf, PathBuf)> = staged
            .items
            .iter()
            .map(|item| {
                let name = item.path.file_name().unwrap_or_default();
                (item.path.clone(), self.cwd.join(name))
            })
            .collect();
        if let Some((outer, _)) = pairs.iter().find(|(from, to)| ops::is_inside(to, from)) {
            self.show_error(format!("Can't paste {} inside itself", display_name(outer)));
            return;
        }
        if conflict == Conflict::Fail
            && let Some((_, to)) = pairs
                .iter()
                .find(|(_, to)| fs::symlink_metadata(to).is_ok())
        {
            self.show_error(format!(
                "Something called {} is already here",
                display_name(to)
            ));
            return;
        }
        if !is_copy {
            self.unstage();
        }
        self.focus = Focus::Grid;
        self.start(if is_copy {
            Operation::Copy { pairs, conflict }
        } else {
            Operation::Move { pairs, conflict }
        });
    }
}
