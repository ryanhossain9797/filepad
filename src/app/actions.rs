use egui::Context;

use std::path::{Path, PathBuf};

use super::item_menu::ItemMenu;
use super::{Filepad, Overlay, Page, View};
use crate::embedded::{EmbeddedApp, NameApp};
use crate::files::entries::{Entry, Kind};
use crate::logfile;
use crate::ui::scale::ZoomAction;
use crate::ui::widgets::Icon;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    NewFile,
    NewFolder,
    Terminal,
    Clipboard,
    Select,
    RemoveDrive,
    EmptyTrash,
    Zoom(ZoomAction),
    Hidden,
    Updates,
    Diagnostics,
    RunWarning,
    Log,
}

const FOLDER_ACTIONS: [Action; 5] = [
    Action::NewFile,
    Action::NewFolder,
    Action::Terminal,
    Action::Clipboard,
    Action::Select,
];

const DRIVE_ACTIONS: [Action; 6] = [
    Action::NewFile,
    Action::NewFolder,
    Action::Terminal,
    Action::Clipboard,
    Action::Select,
    Action::RemoveDrive,
];

const TRASH_ACTIONS: [Action; 2] = [Action::EmptyTrash, Action::Select];

const SETTINGS_ACTIONS: [Action; 6] = [
    Action::Zoom(ZoomAction::In),
    Action::Zoom(ZoomAction::Out),
    Action::Zoom(ZoomAction::Reset),
    Action::Hidden,
    Action::Updates,
    Action::Diagnostics,
];

const SETTINGS_WITH_RUN_WARNING_TILE: [Action; 7] = [
    Action::Zoom(ZoomAction::In),
    Action::Zoom(ZoomAction::Out),
    Action::Zoom(ZoomAction::Reset),
    Action::Hidden,
    Action::Updates,
    Action::Diagnostics,
    Action::RunWarning,
];

const DIAGNOSTICS_ACTIONS: [Action; 1] = [Action::Log];

pub(super) enum Tile<'a> {
    Entry(&'a Entry),
    Action(Action),
}

impl Filepad {
    fn parents(&self) -> usize {
        usize::from(
            self.browser
                .entries()
                .first()
                .is_some_and(|e| e.kind == Kind::Parent),
        )
    }

    pub(super) fn actions(&self) -> &'static [Action] {
        match self.browser.view() {
            View::Trash(_) => &TRASH_ACTIONS,
            View::Settings(Page::Main) if !self.settings.run_warning => {
                &SETTINGS_WITH_RUN_WARNING_TILE
            }
            View::Settings(Page::Main) => &SETTINGS_ACTIONS,
            View::Settings(Page::Diagnostics) => &DIAGNOSTICS_ACTIONS,
            View::Folder if self.browser.drive().is_some() => &DRIVE_ACTIONS,
            View::Folder => &FOLDER_ACTIONS,
        }
    }

    pub(super) fn tile_count(&self) -> usize {
        self.browser.entries().len() + self.actions().len()
    }

    pub(super) fn special_count(&self) -> usize {
        self.parents() + self.actions().len()
    }

    pub(super) fn tile(&self, index: usize) -> Option<Tile<'_>> {
        let (parents, actions) = (self.parents(), self.actions());
        if (parents..parents + actions.len()).contains(&index) {
            Some(Tile::Action(actions[index - parents]))
        } else {
            self.entry_index(index)
                .map(|i| Tile::Entry(&self.browser.entries()[i]))
        }
    }

    pub(super) fn entry_index(&self, index: usize) -> Option<usize> {
        let (parents, actions) = (self.parents(), self.actions().len());
        let entry = if index < parents {
            index
        } else {
            index.checked_sub(actions).filter(|i| *i >= parents)?
        };
        (entry < self.browser.entries().len()).then_some(entry)
    }

    pub(super) fn entry_at(&self, index: usize) -> Option<&Entry> {
        match self.tile(index) {
            Some(Tile::Entry(entry)) => Some(entry),
            _ => None,
        }
    }

    pub(super) fn tile_of_entry(&self, entry: usize) -> usize {
        if entry < self.parents() {
            entry
        } else {
            entry + self.actions().len()
        }
    }

    pub(super) fn first_action(&self) -> usize {
        self.parents()
    }

    pub(super) fn action_option(&self, action: Action) -> (Icon, String, bool) {
        match action {
            Action::NewFile => (Icon::NewFile, "New file".to_owned(), true),
            Action::NewFolder => (Icon::NewFolder, "New folder".to_owned(), true),
            Action::Terminal => (Icon::Terminal, "Terminal".to_owned(), true),
            Action::Clipboard => match &self.staged {
                Some(staged) => (staged.op.tile_icon(), staged.op.label().to_owned(), true),
                None => (Icon::Paste, "Clipboard empty".to_owned(), false),
            },
            Action::Select => (Icon::Select(self.select_mode), self.select_label(), true),
            Action::RemoveDrive => (Icon::Eject, "Remove safely".to_owned(), true),
            Action::EmptyTrash => (
                Icon::EmptyTrash,
                "Empty trash".to_owned(),
                !self.browser.entries().is_empty(),
            ),
            Action::Zoom(zoom) => {
                let label = match zoom {
                    ZoomAction::In => "Zoom +",
                    ZoomAction::Out => "Zoom −",
                    ZoomAction::Reset => "Reset zoom",
                };
                (
                    match zoom {
                        ZoomAction::In => Icon::ZoomIn,
                        ZoomAction::Out => Icon::ZoomOut,
                        ZoomAction::Reset => Icon::ZoomReset,
                    },
                    label.to_owned(),
                    self.scale.would_change(zoom),
                )
            }
            Action::Hidden => (
                if self.settings.show_hidden {
                    Icon::Reveal
                } else {
                    Icon::Conceal
                },
                "Hidden files".to_owned(),
                true,
            ),
            Action::Updates => (Icon::Updates, "Updates".to_owned(), true),
            Action::Diagnostics => (Icon::Folder, "Diagnostics".to_owned(), true),
            Action::RunWarning => (Icon::RunWarning, "Run warning".to_owned(), true),
            Action::Log => (Icon::Log, "Log".to_owned(), logfile::path().is_some()),
        }
    }

    pub(super) fn action_dot(&self, action: Action) -> bool {
        action == Action::Updates && self.update_dot()
    }

    pub(super) fn action_detail(&self, action: Action) -> (String, String) {
        let detail = match action {
            Action::NewFile => "Create an empty file in this folder",
            Action::NewFolder => "Create a folder in this folder",
            Action::Terminal => "A shell in this folder. It keeps running when hidden",
            Action::Select if self.select_mode => {
                "A ticks items, Start acts on them. A here or B turns it off"
            }
            Action::Select => "Tick several items, then press Start to act on all of them",
            Action::Zoom(zoom) => {
                let does = match zoom {
                    ZoomAction::In => "makes everything larger",
                    ZoomAction::Out => "makes everything smaller",
                    ZoomAction::Reset => "puts it back to 100%",
                };
                return (
                    format!("Zoom {}%", self.scale.percent()),
                    format!("A {does} on {}", self.scale.display_name()),
                );
            }
            Action::Hidden if self.settings.show_hidden => "Shown, dimmed. A hides them",
            Action::Hidden => "Hidden. A shows them",
            Action::Updates => {
                let (title, detail, _) = self.updates_text();
                return (title, detail);
            }
            Action::Diagnostics => "Folder · Filepad's log, for reporting a problem",
            Action::RunWarning => {
                "Off: Run already asked once and starts programs straight away. A turns it back on"
            }
            Action::Log => {
                return match logfile::path() {
                    Some(path) => (
                        logfile::FILE.to_owned(),
                        format!(
                            "{} · Attach it to a bug report. A shows it in its folder",
                            logfile::private(&path.display().to_string())
                        ),
                    ),
                    None => (
                        "Log".to_owned(),
                        "Filepad couldn't write its log this time".to_owned(),
                    ),
                };
            }
            Action::EmptyTrash if self.browser.entries().is_empty() => "The Trash is empty",
            Action::EmptyTrash => "Delete everything in the Trash forever",
            Action::Clipboard => match &self.staged {
                Some(staged) => return (staged.title(), staged.detail()),
                None => "Cut, Copy or Extract something to paste it here",
            },
            Action::RemoveDrive => {
                return match self.here_volume() {
                    Some(volume) if self.storage.is_releasing(&volume.id) => {
                        (volume.label.clone(), "Removing safely…".to_owned())
                    }
                    Some(volume) => (
                        format!("Remove {}", volume.label),
                        "Unmount it so it can be pulled out safely".to_owned(),
                    ),
                    None => (
                        "Remove safely".to_owned(),
                        "This drive isn't connected anymore".to_owned(),
                    ),
                };
            }
        };
        (self.action_option(action).1, detail.to_owned())
    }

    pub(super) fn run_action(&mut self, action: Action, ctx: &Context) {
        match action {
            Action::NewFile | Action::NewFolder => {
                self.leave_select_mode();
                let folder = action == Action::NewFolder;
                self.open_app(EmbeddedApp::Name(NameApp::create(
                    self.browser.cwd().to_owned(),
                    folder,
                    crate::embedded::wake(ctx),
                )));
            }
            Action::Terminal => self.open_terminal(ctx),
            Action::Select => self.toggle_select_mode(),
            Action::Zoom(zoom) => self.zoom(zoom),
            Action::Hidden => self.toggle_hidden(),
            Action::Updates => self.open_updates(),
            Action::Diagnostics => self.open_settings_page(Page::Diagnostics, None),
            Action::RunWarning => self.restore_run_warning(),
            Action::Log => match logfile::path() {
                Some(path) => {
                    let folder = path.parent().map(Path::to_owned).unwrap_or_default();
                    self.open(folder, Some(path));
                }
                None => self.show_info("Filepad couldn't write its log this time"),
            },
            Action::Clipboard if self.staged.is_some() => {
                self.leave_select_mode();
                self.open_stage_popup();
            }
            Action::Clipboard => {
                self.show_info("Nothing to paste yet: Cut, Copy or Extract something first");
            }
            Action::EmptyTrash => {
                let everything: Vec<PathBuf> = self
                    .browser
                    .entries()
                    .iter()
                    .map(|e| e.path.clone())
                    .collect();
                if everything.is_empty() {
                    self.show_info("The Trash is already empty");
                } else {
                    self.leave_select_mode();
                    self.show_overlay(Overlay::Item(ItemMenu::empty_trash(everything)));
                }
            }
            Action::RemoveDrive => match self.here_volume().map(|volume| volume.id.clone()) {
                Some(id) => self.remove_safely(&id),
                None => self.show_info("This drive isn't connected anymore"),
            },
        }
    }

    pub(super) fn select_label(&self) -> String {
        if self.select_mode {
            format!("{} selected", self.selected.len())
        } else {
            "Select".to_owned()
        }
    }

    fn zoom(&mut self, action: ZoomAction) {
        if let Err(why) = self.scale.change(action, &mut self.settings) {
            self.show_error(why);
        }
        self.scroll_to_sel = true;
        self.egui_ctx.request_repaint();
    }
}
