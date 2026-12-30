use std::collections::HashSet;
use std::path::{Path, PathBuf};

use egui::Ui;

use super::item_menu::{Context, ItemAction, ItemMenu, Subject};
use super::staging::{StageAction, StageOp, Staged};
use super::working::{self, Done};
use super::{Filepad, Focus, Overlay, Screen, entries_at};
use crate::embedded::editor::Editor;
use crate::embedded::viewer::{self, Viewer};
use crate::embedded::{EmbeddedApp, NameApp};
use crate::files::entries::{self, Entry, Kind};
use crate::files::facts::Facts;
use crate::files::operation::Operation;
use crate::files::ops::{self, Conflict};
use crate::files::trash;
use crate::ui::popup::{Header, Outcome, Popup};

impl Filepad {
    pub(super) fn made_executable(&mut self, name: &str, made: std::io::Result<()>) {
        match made {
            Ok(()) => self.show_info(format!("Made {name} executable")),
            Err(why) => self.show_error(format!("Couldn't make {name} executable: {why}")),
        }
        self.reload();
    }

    pub(super) fn popup_targets(&self) -> Vec<PathBuf> {
        let ticked = self
            .browser
            .entries()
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
        let entries = entries_at(self.browser.entries(), &targets);
        if self.in_trash() {
            self.show_overlay(Overlay::Item(ItemMenu::trashed(targets)));
            return;
        }
        let context = Context {
            steam: self.steam.is_some(),
        };
        if let [entry] = entries[..]
            && entry.kind == Kind::File
            && entry.sniff
        {
            let entry = entry.clone();
            let named = Facts::from_name(&entry);
            let fallback = targets.clone();
            let (path, name) = (entry.path.clone(), entry.name.clone());
            self.work(
                path,
                &name,
                "Reading the file",
                move || Done::Menu {
                    targets: fallback,
                    facts: named,
                    context,
                },
                move |_| Done::Menu {
                    targets,
                    facts: Facts::of(&entry, true),
                    context,
                },
            );
            return;
        }
        let alone = entries.len() == 1;
        let subjects: Vec<Subject> = entries
            .iter()
            .map(|entry| match entry.kind {
                Kind::File => Subject::File(Facts::of(entry, alone)),
                Kind::Folder | Kind::Parent => Subject::Folder {
                    in_sidebar: self.folder_index(&entry.path).is_some(),
                },
            })
            .collect();
        self.show_overlay(Overlay::Item(ItemMenu::new(targets, &subjects, context)));
    }

    pub(super) fn unstage(&mut self) {
        self.staged = None;
        if matches!(self.screen, Screen::Browser(Overlay::Stage(_))) {
            self.close_overlay();
        }
    }

    pub(super) fn open_stage_popup(&mut self) {
        if let Some(staged) = &self.staged {
            let popup = Popup::new("stage-popup", staged.op.choices());
            self.show_overlay(Overlay::Stage(popup));
        }
    }

    pub(super) fn menu_entries(&self, targets: &[PathBuf]) -> Vec<usize> {
        let entries = self.browser.entries();
        if let [one] = targets
            && let Some(i) = self.entry_index(self.grid_sel)
            && entries[i].path == *one
        {
            return vec![i];
        }
        let wanted: HashSet<&PathBuf> = targets.iter().collect();
        (0..entries.len())
            .filter(|i| wanted.contains(&entries[*i].path))
            .collect()
    }

    pub(super) fn item_popup(&mut self, ui: &Ui) {
        let Screen::Browser(Overlay::Item(menu)) = &self.screen else {
            return;
        };
        let found = self.menu_entries(&menu.targets);
        if found.len() != menu.targets.len() {
            self.close_overlay();
            return;
        }
        let listed = self.browser.entries();
        let targets: Vec<&Entry> = found.iter().map(|i| &listed[*i]).collect();
        let detail = match targets.as_slice() {
            [one] => self.detail(one),
            many => entries::summary(many.iter().copied()),
        };
        let Screen::Browser(Overlay::Item(menu)) = &mut self.screen else {
            return;
        };
        let header = match targets.as_slice() {
            [one] => Header::One(one, detail, self.thumbnails.get(one)),
            many => Header::Many(many.len(), detail),
        };
        let outcome = menu.popup.show(ui.ctx(), &header);
        self.on_popup(outcome);
    }

    pub(super) fn on_popup(&mut self, outcome: Outcome<ItemAction>) {
        match outcome {
            Outcome::Stay => {}
            Outcome::Close => self.close_overlay(),
            Outcome::Run(action) => {
                if let Overlay::Item(menu) = self.take_overlay()
                    && self.menu_entries(&menu.targets).len() == menu.targets.len()
                {
                    self.run(action, menu.targets);
                }
            }
        }
    }

    fn run_in_trash(&mut self, action: ItemAction, targets: &[PathBuf]) {
        let wanted: HashSet<&PathBuf> = targets.iter().collect();
        let items: Vec<_> = self
            .trashed()
            .iter()
            .filter(|item| wanted.contains(&trash::key(item)))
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
            .browser
            .entries()
            .iter()
            .filter(|e| e.viewable() || e.path == path)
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
        if self.in_trash() {
            self.run_in_trash(action, &targets);
            return;
        }
        let entries: Vec<Entry> = entries_at(self.browser.entries(), &targets)
            .into_iter()
            .cloned()
            .collect();
        if let Some(why) = action.refusal(&entries) {
            self.show_error(why);
            return;
        }
        match (action, entries.as_slice()) {
            (ItemAction::Cut | ItemAction::Copy | ItemAction::Extract, _) => {
                let op = match action {
                    ItemAction::Cut => StageOp::Cut,
                    ItemAction::Copy => StageOp::Copy,
                    _ => StageOp::Extract,
                };
                let staged = Staged {
                    op,
                    from_dir: self.browser.cwd().to_owned(),
                    from_resolved: self.browser.resolved().to_owned(),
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
                let app =
                    NameApp::compress(self.browser.cwd().to_owned(), targets, title, single_file);
                self.open_app(EmbeddedApp::Name(app));
            }
            (ItemAction::Restore, _) => {}
            (_, [one]) => self.run_on_one(action, one),
            (_, _) => self.show_error(format!("{} works on one item at a time", action.label())),
        }
    }

    fn run_on_one(&mut self, action: ItemAction, one: &Entry) {
        match action {
            ItemAction::AddToSidebar => {
                self.leave_select_mode();
                self.add_folder(one.path.clone(), one.kind == Kind::Folder);
            }
            ItemAction::Rename => {
                let app =
                    NameApp::rename(one.path.clone(), one.name.clone(), one.kind == Kind::File);
                self.open_app(EmbeddedApp::Name(app));
            }
            ItemAction::AddToSteam => {
                match self.steam.as_ref().map(|steam| steam.add(&one.path)) {
                    Some(Ok(())) => self.show_info(format!("Asked Steam to add {}", one.name)),
                    Some(Err(why)) => {
                        self.show_error(format!("Couldn't add {} to Steam: {why}", one.name));
                    }
                    None => self.show_error(format!(
                        "Couldn't add {} to Steam: Steam isn't installed",
                        one.name
                    )),
                }
                self.leave_select_mode();
            }
            ItemAction::MakeExecutable => {
                self.leave_select_mode();
                let (path, name) = (one.path.clone(), one.name.clone());
                let crashed = format!("Couldn't make {name} executable: it crashed");
                self.work(
                    path.clone(),
                    &one.name,
                    "Making it executable",
                    working::error(crashed),
                    move |stop| {
                        if stop.requested() {
                            return Done::Nothing;
                        }
                        Done::MadeExecutable {
                            made: ops::make_executable(&path),
                            name,
                        }
                    },
                );
            }
            ItemAction::Play => {
                match self.video.open(
                    &one.path,
                    one.name.clone(),
                    &self.egui_ctx,
                    self.settings.player_volume(),
                ) {
                    Ok(player) => {
                        self.leave_select_mode();
                        self.open_app(EmbeddedApp::Player(player));
                    }
                    Err(why) => self.show_error(format!("Can't play {}: {why}", one.name)),
                }
            }
            ItemAction::View => self.open_viewer(&one.path),
            ItemAction::Run => self.run_program(one.path.clone(), &one.name),
            ItemAction::Edit => {
                let editor = Editor::open_with(
                    &one.path,
                    one.name.clone(),
                    &self.egui_ctx,
                    std::sync::Arc::clone(&self.disk),
                    self.wake.clone(),
                );
                self.open_app(EmbeddedApp::Editor(editor));
            }
            ItemAction::Cut
            | ItemAction::Copy
            | ItemAction::Extract
            | ItemAction::Trash
            | ItemAction::Delete
            | ItemAction::Compress
            | ItemAction::Restore => {}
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
            into: self.browser.cwd().to_owned(),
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
        let operation = staged.paste(self.browser.cwd(), conflict);
        self.focus = Focus::Grid;
        self.start(operation);
    }
}
