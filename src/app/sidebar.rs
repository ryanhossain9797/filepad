use std::path::{Path, PathBuf};

use egui::{Align, RichText, Ui, ViewportCommand};

use super::{Filepad, Focus, GAP, Overlay, SIDEBAR_WIDTH, Screen, VERSION, display_name};
use crate::embedded::{EmbeddedApp, NameApp};
use crate::input::Input;
use crate::settings::SidebarFolder;
use crate::ui::popup::{FolderAction, FolderPopup, Outcome, ZoomPopup};
use crate::ui::widgets::{self, Mark, TILE};

const SEPARATOR: f32 = 6.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SidebarRow {
    Place(usize),
    Volume(usize),
    Folder(usize),
    More,
    Back,
    Select,
    Hidden,
    Zoom,
    Exit,
}

#[derive(Clone, Copy, Default)]
struct Clicks {
    clicked: Option<usize>,
    menu: Option<usize>,
}

#[derive(Clone, Copy)]
enum Look {
    Plain,
    Menu,
    Toggle(bool),
}

fn shown_name(folder: &SidebarFolder) -> String {
    folder
        .label
        .clone()
        .unwrap_or_else(|| own_name(&folder.path))
}

fn own_name(path: &Path) -> String {
    let name = display_name(path);
    if name.is_empty() {
        path.display().to_string()
    } else {
        name
    }
}

impl Filepad {
    pub(super) fn folders(&self) -> &[SidebarFolder] {
        self.moving
            .as_deref()
            .unwrap_or_else(|| self.settings.sidebar_folders())
    }

    pub(super) fn folder_index(&self, path: &Path) -> Option<usize> {
        self.folders().iter().position(|folder| folder.path == path)
    }

    fn save_folders(&mut self, folders: Vec<SidebarFolder>, done: String) {
        let mut saved = Ok(());
        self.keep_sidebar_row(|app| saved = app.settings.set_sidebar_folders(folders));
        match saved {
            Ok(()) => self.show_info(done),
            Err(why) => self.show_error(why),
        }
    }

    fn has_more(&self) -> bool {
        self.folders().len() > self.folder_fit
    }

    fn shown_folders(&self) -> usize {
        if self.has_more() {
            self.folder_fit.saturating_sub(1)
        } else {
            self.folders().len()
        }
    }

    pub(super) fn sidebar_rows(&self) -> usize {
        if self.more {
            return self.folders().len() + 1;
        }
        self.places.len()
            + self.storage.volumes().len()
            + self.shown_folders()
            + usize::from(self.has_more())
            + 4
    }

    pub(super) fn sidebar_row(&self, index: usize) -> SidebarRow {
        if self.more {
            return index
                .checked_sub(1)
                .map_or(SidebarRow::Back, SidebarRow::Folder);
        }
        let mut index = index;
        for (count, row) in [
            (
                self.places.len(),
                SidebarRow::Place as fn(usize) -> SidebarRow,
            ),
            (self.storage.volumes().len(), SidebarRow::Volume),
            (self.shown_folders(), SidebarRow::Folder),
        ] {
            if index < count {
                return row(index);
            }
            index -= count;
        }
        if self.has_more() {
            if index == 0 {
                return SidebarRow::More;
            }
            index -= 1;
        }
        match index {
            0 => SidebarRow::Select,
            1 => SidebarRow::Hidden,
            2 => SidebarRow::Zoom,
            _ => SidebarRow::Exit,
        }
    }

    pub(super) fn sidebar_index(&self, row: SidebarRow) -> usize {
        let folders = self.folders().len();
        if self.more {
            return match row {
                SidebarRow::Folder(i) if folders > 0 => i.min(folders - 1) + 1,
                _ => 0,
            };
        }
        let places = self.places.len();
        let volumes = self.storage.volumes().len();
        let shown = self.shown_folders();
        let first_folder = places + volumes;
        let footer = first_folder + shown + usize::from(self.has_more());
        match row {
            SidebarRow::Place(i) => i.min(places - 1),
            SidebarRow::Volume(i) => places + i.min(volumes),
            SidebarRow::Folder(i) if i < shown => first_folder + i,
            SidebarRow::Folder(_) | SidebarRow::More | SidebarRow::Back
                if footer > first_folder =>
            {
                footer - 1
            }
            SidebarRow::Folder(_) | SidebarRow::More | SidebarRow::Back => first_folder,
            SidebarRow::Select => footer,
            SidebarRow::Hidden => footer + 1,
            SidebarRow::Zoom => footer + 2,
            SidebarRow::Exit => footer + 3,
        }
    }

    pub(super) fn keep_sidebar_row(&mut self, change: impl FnOnce(&mut Self)) {
        let row = self.sidebar_row(self.sidebar_sel);
        change(self);
        self.sidebar_sel = self.sidebar_index(row);
    }

    pub(super) fn sidebar_highlighted(&self) -> (String, String) {
        match self.sidebar_row(self.sidebar_sel) {
            SidebarRow::Place(i) => {
                let place = &self.places[i];
                let detail = if place.trash {
                    "What you moved to Trash, to restore or delete forever".to_owned()
                } else {
                    place.path.display().to_string()
                };
                (place.label.to_owned(), detail)
            }
            SidebarRow::Volume(i) => {
                let volume = &self.storage.volumes()[i];
                let detail = if self.storage.is_releasing(&volume.id) {
                    "Removing safely…".to_owned()
                } else if self.storage.is_mounting(&volume.id) {
                    "Mounting this drive…".to_owned()
                } else {
                    let opens = volume.mount.as_ref().map_or_else(
                        || "A mounts and opens this drive".to_owned(),
                        |path| path.display().to_string(),
                    );
                    format!("{opens} · Start: Remove safely")
                };
                (volume.label.clone(), detail)
            }
            SidebarRow::Folder(i) => {
                let folder = &self.folders()[i];
                let detail = if self.moving.is_some() {
                    "Up/Down moves it, A puts it here, B puts it back".to_owned()
                } else {
                    format!("{} · Start: Move, rename or remove", folder.path.display())
                };
                (shown_name(folder), detail)
            }
            SidebarRow::More => (
                "More…".to_owned(),
                format!(
                    "{} more of your folders. A lists them all",
                    self.folders().len() - self.shown_folders()
                ),
            ),
            SidebarRow::Back => (
                "Back to sidebar".to_owned(),
                "Places, drives and settings".to_owned(),
            ),
            SidebarRow::Select if self.select_mode => (
                self.select_label(),
                "A ticks items in the grid, Start acts on them. A here or B turns it off"
                    .to_owned(),
            ),
            SidebarRow::Select => (
                self.select_label(),
                "Tick several items, then press Start to act on all of them".to_owned(),
            ),
            SidebarRow::Hidden => (
                "Hidden files".to_owned(),
                if self.settings.show_hidden {
                    "Shown, dimmed. A hides them".to_owned()
                } else {
                    "Hidden. A shows them".to_owned()
                },
            ),
            SidebarRow::Exit => ("Exit".to_owned(), "Close Filepad".to_owned()),
            SidebarRow::Zoom => (
                format!("Zoom {}%", self.scale.percent()),
                "Make everything smaller or larger on this display".to_owned(),
            ),
        }
    }

    pub(super) fn sidebar_input(&mut self, input: Input, ctx: &egui::Context) {
        let last_row = self.sidebar_rows() - 1;
        match input {
            Input::Up => self.sidebar_sel = self.sidebar_sel.checked_sub(1).unwrap_or(last_row),
            Input::Down => {
                self.sidebar_sel = if self.sidebar_sel >= last_row {
                    0
                } else {
                    self.sidebar_sel + 1
                };
            }
            Input::Right => {
                self.focus = Focus::Grid;
                self.scroll_to_sel = true;
            }
            Input::Confirm => self.run_sidebar(self.sidebar_sel, ctx),
            Input::Menu => self.open_sidebar_popup(self.sidebar_sel),
            _ => {}
        }
    }

    pub(super) fn run_sidebar(&mut self, index: usize, ctx: &egui::Context) {
        match self.sidebar_row(index) {
            SidebarRow::Place(i) if self.places[i].trash => self.open_trash(),
            SidebarRow::Place(i) => {
                let path = self.places[i].path.clone();
                self.open(path, None);
            }
            SidebarRow::Volume(i) => self.open_volume(i),
            SidebarRow::Folder(i) => {
                let path = self.folders()[i].path.clone();
                self.open(path, None);
            }
            SidebarRow::More => {
                let first_hidden = self.shown_folders();
                self.more = true;
                self.sidebar_sel = self.sidebar_index(SidebarRow::Folder(first_hidden));
            }
            SidebarRow::Back => self.leave_more(),
            SidebarRow::Select => self.toggle_select_mode(),
            SidebarRow::Hidden => self.toggle_hidden(),
            SidebarRow::Zoom => self.show_overlay(Overlay::Zoom(ZoomPopup::new())),
            SidebarRow::Exit => ctx.send_viewport_cmd(ViewportCommand::Close),
        }
    }

    pub(super) fn leave_more(&mut self) {
        self.more = false;
        self.sidebar_sel = self.sidebar_index(SidebarRow::Back);
    }

    fn open_sidebar_popup(&mut self, row: usize) {
        match self.sidebar_row(row) {
            SidebarRow::Volume(_) => self.open_drive_popup(row),
            SidebarRow::Folder(i) => self.show_overlay(Overlay::Folder(FolderPopup::new(i))),
            _ => {}
        }
    }

    pub(super) fn add_folder(&mut self, path: PathBuf) {
        let name = own_name(&path);
        if self.folder_index(&path).is_some() {
            self.show_info(format!("{name} is already in the sidebar"));
            return;
        }
        let mut folders = self.folders().to_vec();
        folders.push(SidebarFolder::new(path, None));
        self.save_folders(folders, format!("Added {name} to the sidebar"));
    }

    fn remove_folder(&mut self, index: usize) {
        let mut folders = self.folders().to_vec();
        if index >= folders.len() {
            return;
        }
        let removed = shown_name(&folders.remove(index));
        self.save_folders(folders, format!("Removed {removed} from the sidebar"));
        if self.more && self.folders().is_empty() {
            self.leave_more();
        }
    }

    pub(super) fn label_folder(&mut self, path: &Path, text: &str) {
        let Some(index) = self.folder_index(path) else {
            return;
        };
        let mut folders = self.folders().to_vec();
        let folder = &mut folders[index];
        let before = shown_name(folder);
        let text = text.trim();
        folder.label = (!text.is_empty() && text != own_name(path)).then(|| text.to_owned());
        let after = shown_name(folder);
        if before != after {
            self.save_folders(
                folders,
                format!("Renamed {before} to {after} in the sidebar"),
            );
        }
    }

    fn start_move(&mut self, index: usize) {
        if index >= self.folders().len() {
            return;
        }
        if self.has_more() {
            self.more = true;
        }
        self.focus = Focus::Sidebar;
        self.moving = Some(self.folders().to_vec());
        self.sidebar_sel = self.sidebar_index(SidebarRow::Folder(index));
    }

    pub(super) fn move_input(&mut self, input: Input) {
        let limit = if self.more {
            self.folders().len()
        } else {
            self.shown_folders()
        };
        let (SidebarRow::Folder(i), Some(folders)) =
            (self.sidebar_row(self.sidebar_sel), self.moving.as_mut())
        else {
            self.moving = None;
            return;
        };
        let to = match input {
            Input::Up if i > 0 => i - 1,
            Input::Down if i + 1 < limit => i + 1,
            Input::Confirm => {
                self.drop_folder();
                return;
            }
            Input::Back => {
                let path = folders[i].path.clone();
                self.moving = None;
                let at = self.folder_index(&path).unwrap_or(i);
                self.sidebar_sel = self.sidebar_index(SidebarRow::Folder(at));
                return;
            }
            _ => return,
        };
        folders.swap(i, to);
        self.sidebar_sel = self.sidebar_index(SidebarRow::Folder(to));
    }

    pub(super) fn drop_folder(&mut self) {
        let Some(folders) = self.moving.take() else {
            return;
        };
        if folders != self.settings.sidebar_folders()
            && let Err(why) = self.settings.set_sidebar_folders(folders)
        {
            self.show_error(why);
        }
    }

    pub(super) fn click_drops_move(&mut self, clicked: bool) -> bool {
        if self.moving.is_none() {
            return false;
        }
        if clicked {
            self.drop_folder();
        }
        true
    }

    pub(super) fn folder_popup(&mut self, ui: &Ui) {
        let Screen::Browser(Overlay::Folder(popup)) = &self.screen else {
            return;
        };
        let Some(folder) = self.folders().get(popup.index) else {
            self.close_overlay();
            return;
        };
        let (name, detail) = (shown_name(folder), folder.path.display().to_string());
        let Screen::Browser(Overlay::Folder(popup)) = &mut self.screen else {
            return;
        };
        let outcome = popup.show(ui.ctx(), &name, &detail);
        self.on_folder_popup(outcome);
    }

    pub(super) fn on_folder_popup(&mut self, outcome: Outcome<FolderAction>) {
        match outcome {
            Outcome::Stay => {}
            Outcome::Close => self.close_overlay(),
            Outcome::Run(action) => {
                if let Overlay::Folder(popup) = self.take_overlay() {
                    match action {
                        FolderAction::Move => self.start_move(popup.index),
                        FolderAction::Rename => {
                            if let Some(folder) = self.folders().get(popup.index) {
                                let app = NameApp::label(folder.path.clone(), shown_name(folder));
                                self.open_app(EmbeddedApp::Name(app));
                            }
                        }
                        FolderAction::Remove => self.remove_folder(popup.index),
                    }
                }
            }
        }
    }

    fn fit_folders(&mut self, ui: &Ui) {
        let row = widgets::SIDEBAR_ROW_HEIGHT + ui.spacing().item_spacing.y;
        let separator = SEPARATOR + ui.spacing().item_spacing.y;
        let fixed_rows = self.places.len() + self.storage.volumes().len();
        let used = 8.0 + fixed_rows as f32 * row + separator + footer_height(ui) + 8.0;
        let fit = ((ui.available_height() - used) / row).floor().max(1.0) as usize;
        if fit != self.folder_fit {
            self.keep_sidebar_row(|app| app.folder_fit = fit);
        }
    }

    fn select_label(&self) -> String {
        if self.select_mode {
            format!("{} selected", self.selected.len())
        } else {
            "Select".to_owned()
        }
    }

    fn volume_label(&self, volume: &crate::platform::storage::Volume) -> String {
        if self.storage.is_releasing(&volume.id) {
            format!("{} · Removing…", volume.label)
        } else if self.storage.is_mounting(&volume.id) {
            format!("{} · Mounting…", volume.label)
        } else {
            volume.label.clone()
        }
    }

    pub(super) fn sidebar(&mut self, ui: &mut Ui) {
        let mut clicks = Clicks::default();
        egui::Panel::left("sidebar")
            .exact_size(SIDEBAR_WIDTH.min((ui.available_width() - TILE.x - GAP * 3.0).max(96.0)))
            .resizable(false)
            .frame(widgets::card(ui))
            .show_separator_line(false)
            .show(ui, |ui| {
                self.fit_folders(ui);
                let scroll = self.sidebar_moved(ui);
                clicks = if self.more {
                    self.more_list(ui, scroll)
                } else {
                    self.sidebar_list(ui, scroll)
                };
            });
        self.sidebar_clicks(clicks, ui.ctx());
    }

    fn sidebar_moved(&self, ui: &Ui) -> bool {
        let selection = (
            self.focus,
            self.sidebar_sel,
            self.more,
            self.scale.percent(),
            ui.available_size(),
        );
        let id = egui::Id::unique("sidebar-selection");
        ui.ctx().data_mut(|data| {
            let previous = data.get_temp::<(Focus, usize, bool, u16, egui::Vec2)>(id);
            data.insert_temp(id, selection);
            previous != Some(selection)
        })
    }

    fn entry(
        &self,
        ui: &mut Ui,
        index: usize,
        label: &str,
        look: Look,
        scroll: bool,
        clicks: &mut Clicks,
    ) {
        let highlighted = self.focus == Focus::Sidebar && self.sidebar_sel == index;
        let response = match look {
            Look::Plain => widgets::sidebar_row(ui, label, highlighted),
            Look::Menu => {
                let mark = if highlighted && self.moving.is_some() {
                    Mark::Moving
                } else {
                    Mark::Menu
                };
                widgets::sidebar_marked_row(ui, label, highlighted, mark)
            }
            Look::Toggle(on) => widgets::sidebar_toggle(ui, label, on, highlighted),
        };
        if scroll && highlighted {
            response.scroll_to_me(Some(Align::Center));
        }
        if matches!(look, Look::Menu) && response.secondary_clicked() {
            clicks.menu = Some(index);
        }
        if response.clicked() {
            clicks.clicked = Some(index);
        }
    }

    fn sidebar_list(&self, ui: &mut Ui, scroll: bool) -> Clicks {
        let mut clicks = Clicks::default();
        let height = ui.available_height();
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                let top = ui.cursor().top();
                ui.add_space(8.0);
                for (i, place) in self.places.iter().enumerate() {
                    self.entry(ui, i, place.label, Look::Plain, scroll, &mut clicks);
                }
                let volumes = self.storage.volumes();
                for (i, volume) in volumes.iter().enumerate() {
                    let label = self.volume_label(volume);
                    let index = self.places.len() + i;
                    self.entry(ui, index, &label, Look::Menu, scroll, &mut clicks);
                }
                if !self.folders().is_empty() {
                    ui.add(egui::Separator::default().spacing(SEPARATOR));
                    let first = self.places.len() + volumes.len();
                    for (i, folder) in self.folders()[..self.shown_folders()].iter().enumerate() {
                        let label = shown_name(folder);
                        self.entry(ui, first + i, &label, Look::Menu, scroll, &mut clicks);
                    }
                    if self.has_more() {
                        let index = self.sidebar_index(SidebarRow::More);
                        self.entry(ui, index, "More…", Look::Plain, scroll, &mut clicks);
                    }
                }
                let used = ui.cursor().top() - top;
                ui.add_space((height - used - footer_height(ui)).max(8.0));
                let footer = [
                    (
                        SidebarRow::Select,
                        self.select_label(),
                        Look::Toggle(self.select_mode),
                    ),
                    (
                        SidebarRow::Hidden,
                        "Hidden files".to_owned(),
                        Look::Toggle(self.settings.show_hidden),
                    ),
                    (
                        SidebarRow::Zoom,
                        format!("Zoom {}%", self.scale.percent()),
                        Look::Plain,
                    ),
                    (SidebarRow::Exit, "Exit".to_owned(), Look::Plain),
                ];
                for (row, label, look) in footer {
                    let index = self.sidebar_index(row);
                    self.entry(ui, index, &label, look, scroll, &mut clicks);
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add_space(14.0);
                    ui.label(RichText::new(VERSION).small().weak());
                });
            });
        clicks
    }

    fn more_list(&self, ui: &mut Ui, scroll: bool) -> Clicks {
        let mut clicks = Clicks::default();
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.add_space(8.0);
                self.entry(ui, 0, "Back to sidebar", Look::Plain, scroll, &mut clicks);
                ui.add(egui::Separator::default().spacing(SEPARATOR));
                for (i, folder) in self.folders().iter().enumerate() {
                    let label = shown_name(folder);
                    self.entry(ui, i + 1, &label, Look::Menu, scroll, &mut clicks);
                }
                ui.add_space(8.0);
            });
        clicks
    }

    fn sidebar_clicks(&mut self, clicks: Clicks, ctx: &egui::Context) {
        if matches!(self.screen, Screen::App(_)) {
            return;
        }
        if self.click_drops_move(clicks.clicked.or(clicks.menu).is_some()) {
            return;
        }
        for (i, menu) in [(clicks.clicked, false), (clicks.menu, true)]
            .into_iter()
            .filter_map(|(row, menu)| Some((row?, menu)))
        {
            self.notice = None;
            self.focus = Focus::Sidebar;
            self.sidebar_sel = i;
            if menu {
                self.open_sidebar_popup(i);
            } else {
                self.run_sidebar(i, ctx);
            }
        }
    }
}

fn footer_height(ui: &Ui) -> f32 {
    4.0 * (widgets::SIDEBAR_ROW_HEIGHT + ui.spacing().item_spacing.y)
        + ui.text_style_height(&egui::TextStyle::Body)
        + 16.0
}
