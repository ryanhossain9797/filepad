mod actions;
mod apps;
mod input;
mod item_menu;
mod keyboard;
mod message;
mod popups;
mod run;
mod sidebar;
pub mod staging;
mod storage;
mod updates;
mod view;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ::trash::TrashItem;
use egui::{Ui, ViewportCommand};

use self::actions::{Action, Tile};
use self::item_menu::ItemMenu;
use self::message::Message;
use self::sidebar::FolderAction;
use self::staging::StageAction;
use self::staging::Staged;
use crate::dev::Tools;
use crate::embedded::EmbeddedApp;
use crate::embedded::player::{Video, engine::Event};
use crate::embedded::terminal::Terminal;
use crate::files::entries::{Entry, Kind};
use crate::files::listing::{Listed, Lister};
use crate::files::trash;
use crate::files::watch::Watch;
use crate::input::Mapper;
use crate::input::gamepad::Gamepads;
use crate::platform::clipboard::Clipboard;
use crate::platform::inhibit::{Hold, Inhibitor};
use crate::platform::steam_client::{self, Steam};
use crate::platform::storage::{MountRequest, Storage};
use crate::settings::{Settings, SidebarFolder};
use crate::ui::keyboard::{Keyboard, Press};
use crate::ui::layout::Layout;
use crate::ui::popup::Popup;
use crate::ui::scale::Scale;
use crate::ui::thumbnails::Thumbnails;
use crate::update::{Release, Update};

pub const VERSION: &str = concat!("Filepad ", env!("CARGO_PKG_VERSION"));
const GAP: f32 = 12.0;
const SIDEBAR_WIDTH: f32 = 240.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Focus {
    Sidebar,
    Grid,
}

const SPINNER_AFTER: Duration = Duration::from_millis(150);

struct Listing {
    id: u64,
    dir: PathBuf,
    select: Option<PathBuf>,
    keep: Option<Keep>,
    since: Instant,
    focus: Focus,
    trash: bool,
}

#[derive(Clone, Copy)]
struct Keep {
    sel: usize,
    focus: Focus,
    scroll: bool,
}

enum PlaceKind {
    Settings,
    Folder(PathBuf),
    Trash,
}

struct Place {
    label: &'static str,
    kind: PlaceKind,
}

enum View {
    Folder,
    Trash(Vec<TrashItem>),
    Settings(Page),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Page {
    Main,
    Diagnostics,
}

enum Screen {
    Browser(Overlay),
    App(Box<Session>),
}

enum Overlay {
    None,
    Item(ItemMenu),
    Stage(Popup<StageAction>),
    Drive {
        id: String,
        popup: Popup<()>,
    },
    Folder {
        index: usize,
        popup: Popup<FolderAction>,
    },
    Message(Message),
}

struct Session {
    app: EmbeddedApp,
    control: usize,
    keys_focused: bool,
    pending_press: Option<Press>,
    quit_after_close: bool,
}

pub struct Filepad {
    gamepads: Gamepads,
    cwd: PathBuf,
    resolved_cwd: PathBuf,
    entries: Vec<Entry>,
    view: View,
    notice: Option<Notice>,
    places: Vec<Place>,
    home: PathBuf,
    storage: Storage,
    volume_open: Option<MountRequest>,
    focus: Focus,
    grid_sel: usize,
    sidebar_sel: usize,
    folder_fit: usize,
    more: bool,
    moving: Option<Vec<SidebarFolder>>,
    select_mode: bool,
    selected: HashSet<PathBuf>,
    input: Mapper,
    cols: usize,
    scroll_to_sel: bool,
    landing: bool,
    viewport_height: f32,
    scale: Scale,
    dev: Tools,
    screen: Screen,
    staged: Option<Staged>,
    inhibit: Option<Inhibitor>,
    watch: Watch,
    lister: Lister,
    steam: Option<Steam>,
    update: Update,
    installed: Option<Release>,
    listing: Option<Listing>,
    listings: u64,
    refresh_again: bool,
    shown: bool,
    drive_here: Option<String>,
    keyboard: Keyboard,
    clipboard: Clipboard,
    terminal: Terminal,
    settings: Settings,
    egui_ctx: egui::Context,
    video: Video,
    thumbnails: Thumbnails,
}

struct Notice {
    text: String,
    is_error: bool,
}

impl Filepad {
    fn show_info(&mut self, text: impl Into<String>) {
        self.notice = Some(Notice {
            text: text.into(),
            is_error: false,
        });
    }

    fn show_error(&mut self, error: impl std::fmt::Display) {
        self.notice = Some(Notice {
            text: error.to_string(),
            is_error: true,
        });
    }

    pub fn new(cc: &eframe::CreationContext<'_>, fit_to_output: bool) -> Self {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"));
        let (settings, problem) = Settings::load();
        let mut app = Self::with(
            cc,
            Gamepads::spawn(cc.egui_ctx.clone()),
            home,
            settings,
            fit_to_output,
        );
        app.storage = Storage::spawn(cc.egui_ctx.clone());
        app.inhibit = Inhibitor::new(Hold::Suspend);
        app.update = Update::check(cc.egui_ctx.clone());
        app.thumbnails = Thumbnails::new(
            &cc.egui_ctx,
            dirs::cache_dir().map(|cache| cache.join("thumbnails")),
        );
        if let Some(problem) = problem {
            app.show_error(problem);
        }
        app
    }

    fn with(
        cc: &eframe::CreationContext<'_>,
        gamepads: Gamepads,
        home: PathBuf,
        mut settings: Settings,
        fit_to_output: bool,
    ) -> Self {
        cc.egui_ctx
            .options_mut(|options| options.zoom_with_keyboard = false);
        cc.egui_ctx.all_styles_mut(|style| {
            for (text_style, size) in [
                (egui::TextStyle::Heading, 26.0),
                (egui::TextStyle::Body, 18.0),
                (egui::TextStyle::Button, 18.0),
                (egui::TextStyle::Monospace, 18.0),
                (egui::TextStyle::Small, 14.0),
            ] {
                if let Some(font) = style.text_styles.get_mut(&text_style) {
                    font.size = size;
                }
            }
        });

        settings.sidebar_defaults(|| default_folders(&home));
        let mut app = Self {
            gamepads,
            places: places(&home),
            home: home.clone(),
            storage: Storage::default(),
            volume_open: None,
            cwd: home.clone(),
            resolved_cwd: home.clone(),
            focus: Focus::Sidebar,
            entries: Vec::new(),
            view: View::Folder,
            notice: None,
            grid_sel: 0,
            sidebar_sel: 0,
            folder_fit: usize::MAX,
            more: false,
            moving: None,
            select_mode: false,
            selected: HashSet::new(),
            input: Mapper::default(),
            cols: 1,
            scroll_to_sel: false,
            landing: true,
            viewport_height: 0.0,
            scale: Scale::new(fit_to_output),
            dev: Tools::from_args(),
            screen: Screen::Browser(Overlay::None),
            staged: None,
            inhibit: None,
            watch: Watch::new(cc.egui_ctx.clone()),
            lister: Lister::spawn(cc.egui_ctx.clone()),
            steam: steam_client::steam().cloned(),
            update: Update::default(),
            installed: None,
            listing: None,
            listings: 0,
            refresh_again: false,
            shown: false,
            drive_here: None,
            keyboard: Keyboard::new(),
            clipboard: Clipboard::new(cc),
            terminal: Terminal::new(),
            settings,
            egui_ctx: cc.egui_ctx.clone(),
            video: Video::new(cc),
            thumbnails: Thumbnails::new(&cc.egui_ctx, None),
        };
        app.open(home, None);
        app
    }

    fn app(&self) -> Option<&EmbeddedApp> {
        self.session().map(|session| &session.app)
    }

    fn app_mut(&mut self) -> Option<&mut EmbeddedApp> {
        self.session_mut().map(|session| &mut session.app)
    }

    fn session(&self) -> Option<&Session> {
        match &self.screen {
            Screen::App(session) => Some(session),
            Screen::Browser(_) => None,
        }
    }

    fn session_mut(&mut self) -> Option<&mut Session> {
        match &mut self.screen {
            Screen::App(session) => Some(session),
            Screen::Browser(_) => None,
        }
    }

    fn show_overlay(&mut self, overlay: Overlay) {
        if let Screen::Browser(shown) = &mut self.screen {
            *shown = overlay;
        }
    }

    fn take_overlay(&mut self) -> Overlay {
        match &mut self.screen {
            Screen::Browser(shown) => std::mem::replace(shown, Overlay::None),
            Screen::App(_) => Overlay::None,
        }
    }

    fn close_overlay(&mut self) {
        self.show_overlay(Overlay::None);
    }

    fn open(&mut self, dir: PathBuf, select: Option<&Path>) {
        self.volume_open = None;
        self.close_overlay();
        self.load_folder(dir, select);
    }

    fn load_folder(&mut self, dir: PathBuf, select: Option<&Path>) {
        self.request_listing(dir, select.map(Path::to_owned), None, false);
    }

    fn open_trash(&mut self) {
        self.volume_open = None;
        self.close_overlay();
        self.request_listing(trash::home(), None, None, true);
    }

    fn open_settings(&mut self) {
        self.open_settings_page(Page::Main, None);
    }

    fn open_settings_page(&mut self, page: Page, select: Option<Action>) {
        self.volume_open = None;
        self.close_overlay();
        self.listing = None;
        self.refresh_again = false;
        self.leave_select_mode();
        self.landing = true;
        let home = self.home.clone();
        let entries = match page {
            Page::Main => Vec::new(),
            Page::Diagnostics => vec![Entry::parent(PathBuf::from("Settings"))],
        };
        self.show_view(View::Settings(page), home.clone(), home, entries);
        self.grid_sel = self.first_action()
            + select
                .and_then(|action| self.actions().iter().position(|a| *a == action))
                .unwrap_or_default();
        self.focus = Focus::Grid;
    }

    fn show_view(&mut self, view: View, dir: PathBuf, resolved: PathBuf, entries: Vec<Entry>) {
        self.entries = entries;
        self.cwd = dir;
        self.resolved_cwd = resolved;
        self.view = view;
        self.drive_here = match self.view {
            View::Folder => self.current_volume().map(|volume| volume.id.clone()),
            View::Trash(_) | View::Settings(_) => None,
        };
        self.shown = true;
        self.scroll_to_sel = true;
    }

    fn in_trash(&self) -> bool {
        matches!(self.view, View::Trash(_))
    }

    fn trashed(&self) -> &[TrashItem] {
        match &self.view {
            View::Trash(items) => items,
            View::Folder | View::Settings(_) => &[],
        }
    }

    fn request_listing(
        &mut self,
        dir: PathBuf,
        select: Option<PathBuf>,
        keep: Option<Keep>,
        trash: bool,
    ) {
        self.watch_place(&dir, trash);
        self.listings += 1;
        if trash {
            self.lister.request_trash(self.listings);
        } else {
            self.lister.request(self.listings, dir.clone());
        }
        self.listing = Some(Listing {
            id: self.listings,
            dir,
            select,
            keep,
            since: Instant::now(),
            focus: self.focus,
            trash,
        });
        self.refresh_again = false;
    }

    fn watch_place(&mut self, dir: &Path, trash: bool) {
        self.watch.follow(&if trash {
            dir.join("info")
        } else {
            dir.to_owned()
        });
    }

    fn navigating(&self) -> Option<&Listing> {
        self.listing.as_ref().filter(|l| l.keep.is_none())
    }

    fn loading_listing(&self) -> Option<&Listing> {
        self.navigating()
            .filter(|l| !self.shown || l.since.elapsed() >= SPINNER_AFTER)
    }

    fn loading(&self) -> Option<&Path> {
        self.loading_listing().map(|l| l.dir.as_path())
    }

    fn shown_path(&self) -> &Path {
        self.loading().unwrap_or(&self.cwd)
    }

    fn shows_trash(&self) -> bool {
        self.loading_listing().map_or(self.in_trash(), |l| l.trash)
    }

    fn shows_settings(&self) -> bool {
        self.loading_listing().is_none() && matches!(self.view, View::Settings(_))
    }

    fn poll_listing(&mut self, ctx: &egui::Context) {
        if let Some(listed) = self.lister.poll()
            && let Some(listing) = self.listing.take_if(|l| l.id == listed.id)
        {
            self.apply_listing(listing, listed);
            if std::mem::take(&mut self.refresh_again) {
                self.reload();
            }
        }
        if let Some(listing) = &self.listing
            && listing.keep.is_none()
            && let Some(left) = SPINNER_AFTER.checked_sub(listing.since.elapsed())
        {
            ctx.request_repaint_after(left);
        }
    }

    fn apply_listing(&mut self, listing: Listing, listed: Listed) {
        let Listing {
            dir,
            mut select,
            mut keep,
            focus,
            trash,
            ..
        } = listing;
        if keep.is_some() && dir == self.cwd {
            select = self.entry_at(self.grid_sel).map(|e| e.path.clone());
            keep = Some(Keep {
                sel: self.grid_sel,
                focus: self.focus,
                scroll: self.scroll_to_sel,
            });
        }
        let moved_meanwhile = self.focus != focus;
        let folder = match listed.result {
            Ok(folder) => folder,
            Err(err) => {
                self.show_error(format!("Can't open {}: {err}", dir.display()));
                self.watch_place(&self.cwd.clone(), self.in_trash());
                if keep.is_none()
                    && !matches!(self.view, View::Settings(_))
                    && (self.in_trash() || self.cwd.is_dir())
                {
                    self.reload();
                }
                return;
            }
        };
        let mut entries = folder.entries;
        if !self.settings.show_hidden && !trash {
            entries.retain(|e| !e.hidden);
        }
        let position = select
            .as_ref()
            .and_then(|path| {
                entries
                    .iter()
                    .position(|e| e.kind != Kind::Parent && &e.path == path)
            })
            .or_else(|| entries.iter().position(|e| e.kind != Kind::Parent));
        let same_view = match self.view {
            View::Folder => !trash,
            View::Trash(_) => trash,
            View::Settings(_) => false,
        };
        if dir == self.cwd && same_view {
            let listed: HashSet<&PathBuf> = entries.iter().map(|e| &e.path).collect();
            self.selected.retain(|path| listed.contains(path));
        } else {
            self.leave_select_mode();
            self.landing = true;
        }
        let view = if trash {
            View::Trash(folder.trashed)
        } else {
            View::Folder
        };
        self.show_view(view, dir, folder.resolved, entries);
        self.grid_sel = position.map_or_else(|| self.first_action(), |i| self.tile_of_entry(i));
        if !moved_meanwhile {
            self.focus = Focus::Grid;
        }
        if let Some(keep) = keep {
            let kept = select
                .is_some_and(|path| self.entry_at(self.grid_sel).is_some_and(|e| e.path == path));
            if kept {
                self.scroll_to_sel = keep.scroll;
            } else {
                self.select(keep.sel);
            }
            self.focus = keep.focus;
        }
    }

    fn go_up(&mut self) {
        let here = match self.navigating() {
            Some(listing) if listing.trash => return,
            Some(listing) => listing.dir.clone(),
            None => match self.view {
                View::Settings(Page::Diagnostics) => {
                    self.open_settings_page(Page::Main, Some(Action::Diagnostics));
                    return;
                }
                View::Settings(Page::Main) | View::Trash(_) => return,
                View::Folder => self.cwd.clone(),
            },
        };
        let Some(parent) = here.parent().map(Path::to_owned) else {
            return;
        };
        let came_from = here;
        self.open(parent, Some(&came_from));
    }

    fn activate(&mut self, index: usize, ctx: &egui::Context) {
        match self.tile(index) {
            Some(Tile::Action(action)) => self.run_action(action, ctx),
            Some(Tile::Entry(entry)) if self.select_mode => {
                if entry.kind != Kind::Parent {
                    self.toggle_selected(index);
                }
            }
            Some(Tile::Entry(entry)) => match entry.kind {
                Kind::Parent => self.go_up(),
                Kind::Folder if !self.in_trash() => self.open(entry.path.clone(), None),
                Kind::Folder | Kind::File => {
                    self.grid_sel = index;
                    self.open_popup();
                }
            },
            None => {}
        }
    }

    fn toggle_select_mode(&mut self) {
        if self.select_mode {
            self.leave_select_mode();
        } else {
            self.select_mode = true;
            self.focus = Focus::Grid;
            self.scroll_to_sel = true;
        }
    }

    fn toggle_hidden(&mut self) {
        let show = !self.settings.show_hidden;
        let saved = self.settings.set_show_hidden(show);
        self.reload();
        match saved {
            Ok(()) if show => self.show_info("Showing hidden files"),
            Ok(()) => self.show_info("Hiding hidden files"),
            Err(why) => self.show_error(why),
        }
    }

    fn leave_select_mode(&mut self) {
        self.select_mode = false;
        self.selected.clear();
    }

    fn toggle_selected(&mut self, index: usize) {
        let Some(path) = self
            .entry_at(index)
            .filter(|e| e.kind != Kind::Parent)
            .map(|e| e.path.clone())
        else {
            return;
        };
        if !self.selected.remove(&path) {
            self.selected.insert(path);
        }
    }

    fn select(&mut self, index: usize) {
        self.grid_sel = index.min(self.tile_count().saturating_sub(1));
        self.scroll_to_sel = true;
    }

    fn layout(&self) -> Layout {
        Layout::new(self.cols, self.special_count(), self.tile_count())
    }

    fn poll_player(&mut self) {
        let Some(EmbeddedApp::Player(player)) = self.app_mut() else {
            return;
        };
        let mut failed = None;
        while let Some(event) = player.poll() {
            let Event::Failed(why) = event;
            failed = Some(format!("Couldn't play {}: {why}", player.name));
        }
        if let Some(why) = failed {
            self.close_app();
            self.show_error(why);
        }
    }

    fn poll_mover(&mut self) -> bool {
        let mut finished = None;
        let mut working = false;
        if let Some(session) = self.session_mut()
            && let EmbeddedApp::Mover(mover) = &mut session.app
        {
            finished = mover.poll();
            working = mover.working() && finished.is_none();
            let last = mover.controls().len().saturating_sub(1);
            session.control = session.control.min(last);
        }
        if let Some(text) = finished {
            self.close_app();
            if !text.is_empty() {
                self.show_info(text);
            }
        }
        working
    }

    fn hold_suspend(&mut self, mover_working: bool) {
        let working = mover_working
            || matches!(self.app(), Some(EmbeddedApp::Updater(updater)) if updater.updating());
        if let Some(inhibit) = &mut self.inhibit {
            inhibit.set_active(working);
        }
    }

    fn guard_quit(&mut self, ctx: &egui::Context) {
        if !ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        if let Some(session) = self.session_mut()
            && let EmbeddedApp::Editor(editor) = &mut session.app
            && editor.is_dirty()
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            editor.confirming_close = true;
            let why = format!(
                "Save or discard the changes to {} before quitting",
                editor.name
            );
            session.control = 0;
            session.quit_after_close = true;
            self.show_error(why);
        } else if matches!(self.app(), Some(EmbeddedApp::Mover(mover)) if mover.working()) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.show_error("Wait for this to finish, or cancel it, before quitting");
        }
    }

    fn reload(&mut self) {
        if self.listing.is_none() && matches!(self.view, View::Settings(_)) {
            return;
        }
        match &self.listing {
            Some(listing) if listing.keep.is_none() => return,
            Some(_) => {
                self.refresh_again = true;
                return;
            }
            None => {}
        }
        if !self.in_trash() && !self.cwd.is_dir() {
            let mut dir = self.cwd.clone();
            while !dir.is_dir() && dir.pop() {}
            self.open(dir, None);
            return;
        }
        let keep = Keep {
            sel: self.grid_sel,
            focus: self.focus,
            scroll: self.scroll_to_sel,
        };
        let current = self.entry_at(self.grid_sel).map(|e| e.path.clone());
        self.request_listing(self.cwd.clone(), current, Some(keep), self.in_trash());
    }
}

impl eframe::App for Filepad {
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.scale
            .apply(ctx, &self.settings, frame.winit_window().map(AsRef::as_ref));
        let working = self.poll_mover();
        self.poll_updater();
        self.hold_suspend(working);
        self.poll_listing(ctx);
        if self.navigating().is_none() && self.watch.take_changed() {
            self.reload();
        }
        self.poll_storage();
        self.poll_player();
        if let Some(why) = self.terminal.poll() {
            if matches!(self.app(), Some(EmbeddedApp::Terminal)) {
                self.close_app();
            }
            self.show_info(why);
        }
        self.guard_quit(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        if !self.scale.ready() {
            ui.spinner();
            return;
        }
        for input in self.collect_input(ui) {
            self.apply(input, ui);
        }

        let mover_hidden = matches!(self.app(), Some(EmbeddedApp::Mover(mover)) if !mover.shown());
        match &self.screen {
            Screen::App(_) if !mover_hidden => self.app_view(ui, frame),
            _ => {
                self.sidebar(ui);
                self.top_bar(ui);
                self.grid(ui);
                match &self.screen {
                    Screen::Browser(Overlay::Item(_)) => self.item_popup(ui),
                    Screen::Browser(Overlay::Stage(_)) => self.stage_popup(ui),
                    Screen::Browser(Overlay::Drive { .. }) => self.drive_popup(ui),
                    Screen::Browser(Overlay::Folder { .. }) => self.folder_popup(ui),
                    Screen::Browser(Overlay::Message(_)) => self.message_popup(ui),
                    _ => {}
                }
            }
        }

        self.dev.tick(ui.ctx());
    }

    fn on_exit(&mut self, _gl: Option<&glow::Context>) {
        self.screen = Screen::Browser(Overlay::None);
    }

    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        if self.dev.keeps_focus() {
            raw_input.focused = true;
        }
    }
}

fn entries_at<'a>(entries: &'a [Entry], paths: &[PathBuf]) -> Vec<&'a Entry> {
    let wanted: HashSet<&PathBuf> = paths.iter().collect();
    entries
        .iter()
        .filter(|e| wanted.contains(&e.path))
        .collect()
}

fn display_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

fn places(home: &Path) -> Vec<Place> {
    vec![
        Place {
            label: "Settings",
            kind: PlaceKind::Settings,
        },
        Place {
            label: "Root",
            kind: PlaceKind::Folder(
                home.ancestors()
                    .last()
                    .filter(|root| root.has_root())
                    .unwrap_or(Path::new("/"))
                    .to_owned(),
            ),
        },
        Place {
            label: "Trash",
            kind: PlaceKind::Trash,
        },
    ]
}

fn default_folders(home: &Path) -> Vec<SidebarFolder> {
    let mut folders = vec![SidebarFolder::new(home.to_owned(), Some("Home"))];
    if let Some(downloads) =
        dirs::download_dir().filter(|d| d.starts_with(home) && d != home && d.is_dir())
    {
        folders.push(SidebarFolder::new(downloads, None));
    }
    folders
}

#[cfg(test)]
mod tests;
