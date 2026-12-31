mod actions;
mod apps;
mod browser;
mod input;
mod item_menu;
mod keyboard;
mod message;
mod popups;
mod root_pass;
mod run;
mod sidebar;
pub mod staging;
mod storage;
mod updates;
mod view;
mod working;

use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Instant;

use ::trash::TrashItem;

use egui::{Ui, ViewportCommand};

use self::actions::{Action, Tile};
use self::browser::{Browser, Cursor, Failed, Keep, Page, Refresh, Request, Restore, Up, View};
use self::item_menu::ItemMenu;
use self::message::Message;
use self::sidebar::FolderAction;
use self::staging::{StageAction, StageOp, Staged};
use self::working::Working;
use crate::dev::Tools;
use crate::embedded::mover::Ended;
use crate::embedded::player::{Video, engine::Event};
use crate::embedded::terminal::Terminal;
use crate::embedded::{EmbeddedApp, Quit};
use crate::files::entries::{Entry, Kind};
use crate::files::listing::{Folder, Lister};
use crate::files::operation::Refusal;
use crate::files::trash;
use crate::input::Mapper;
use crate::input::gamepad::Gamepads;
use crate::platform::clipboard::Clipboard;
use crate::platform::inhibit::{Hold, Inhibitor};
use crate::platform::steam_client::{self, Steam};
use crate::platform::storage::Storage;
use crate::settings::{Settings, SidebarFolder};
use crate::ui::keyboard::{Keyboard, Press};
use crate::ui::layout::Layout;
use crate::ui::popup::Popup;
use crate::ui::scale::Scale;
use crate::ui::thumbnails::Thumbnails;
use crate::update::{Release, Update};
use crate::worker::{self, Wake};

pub const VERSION: &str = concat!("Filepad ", env!("CARGO_PKG_VERSION"));
const GAP: f32 = 12.0;
const SIDEBAR_WIDTH: f32 = 240.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Focus {
    Sidebar,
    Grid,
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
    Working(Working),
}

struct Session {
    app: EmbeddedApp,
    control: usize,
    keys_focused: bool,
    pending_press: Option<Press>,
}

pub struct Filepad {
    gamepads: Gamepads,
    browser: Browser,
    notice: Option<Notice>,
    places: Vec<Place>,
    home: PathBuf,
    storage: Storage,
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
    lister: Lister,
    steam: Option<Steam>,
    update: Update,
    installed: Option<Release>,
    keyboard: Keyboard,
    clipboard: Clipboard,
    terminal: Terminal,
    settings: Settings,
    egui_ctx: egui::Context,
    wake: Wake,
    disk: std::sync::Arc<dyn crate::embedded::editor::Disk>,
    programs: std::sync::Arc<dyn self::run::Programs>,
    video: Video,
    thumbnails: Thumbnails,
}

struct Notice {
    text: String,
    is_error: bool,
}

impl Notice {
    fn ink(&self) -> crate::ui::widgets::Ink {
        if self.is_error {
            crate::ui::widgets::Ink::Danger
        } else {
            crate::ui::widgets::Ink::Plain
        }
    }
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
        let (pads, events) = std::sync::mpsc::channel();
        crate::platform::gamepad::spawn(pads, cc.egui_ctx.clone());
        let mut app = Self::with(
            cc,
            Gamepads::from_channel(events),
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
        root_pass::watch(&cc.egui_ctx);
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
            browser: Browser::new(home.clone()),
            focus: Focus::Sidebar,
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
            lister: Lister::spawn(cc.egui_ctx.clone()),
            steam: steam_client::steam().cloned(),
            update: Update::default(),
            installed: None,
            keyboard: Keyboard::new(),
            clipboard: Clipboard::new(cc),
            terminal: Terminal::new(),
            settings,
            egui_ctx: cc.egui_ctx.clone(),
            wake: crate::embedded::wake(&cc.egui_ctx),
            disk: std::sync::Arc::new(crate::embedded::editor::Files),
            programs: std::sync::Arc::new(self::run::System),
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
        self.close_overlay();
        self.browser.open(
            dir,
            false,
            select.map(Path::to_owned),
            self.focus,
            Instant::now(),
        );
        self.send_listing();
    }

    fn climb(&mut self, dir: PathBuf) {
        self.close_overlay();
        self.browser.climb(dir, self.focus, Instant::now());
        self.send_listing();
    }

    fn open_trash(&mut self) {
        self.close_overlay();
        self.browser
            .open(trash::home(), true, None, self.focus, Instant::now());
        self.send_listing();
    }

    fn open_settings(&mut self) {
        self.open_settings_page(Page::Main, None);
    }

    fn open_settings_page(&mut self, page: Page, select: Option<Action>) {
        self.close_overlay();
        self.leave_select_mode();
        self.landing = true;
        self.browser.show_settings(page, self.home.clone());
        self.scroll_to_sel = true;
        self.grid_sel = self.first_action()
            + select
                .and_then(|action| self.actions().iter().position(|a| *a == action))
                .unwrap_or_default();
        self.focus = Focus::Grid;
    }

    fn in_trash(&self) -> bool {
        self.browser.in_trash()
    }

    fn trashed(&self) -> &[TrashItem] {
        self.browser.trashed()
    }

    fn send_listing(&mut self) {
        let Some(request) = self.browser.pending() else {
            return;
        };
        if request.trash {
            self.lister.request_trash(request.id);
        } else {
            self.lister.request(request.id, request.dir.clone());
        }
    }

    fn cursor(&self) -> Cursor {
        Cursor {
            keep: Keep {
                sel: self.grid_sel,
                focus: self.focus,
                scroll: self.scroll_to_sel,
            },
            highlighted: self.entry_at(self.grid_sel).map(|e| e.path.clone()),
        }
    }

    fn opening(&self) -> bool {
        self.browser.opening().is_some()
    }

    fn ignores_clicks(&self) -> bool {
        match &self.screen {
            Screen::App(_) => true,
            Screen::Browser(Overlay::Working(working)) => !working.shown(),
            Screen::Browser(_) => false,
        }
    }

    fn loading_request(&self) -> Option<&Request> {
        self.browser.opening().filter(|request| {
            !self.browser.shown() || request.since.elapsed() >= worker::SHOW_AFTER
        })
    }

    fn loading(&self) -> Option<&Path> {
        self.loading_request().map(|request| request.dir.as_path())
    }

    fn shown_path(&self) -> &Path {
        self.loading().unwrap_or(self.browser.cwd())
    }

    fn shows_trash(&self) -> bool {
        self.loading_request()
            .map_or(self.in_trash(), |request| request.trash)
    }

    fn shows_settings(&self) -> bool {
        self.loading().is_none() && self.browser.in_settings()
    }

    fn poll_listing(&mut self, ctx: &egui::Context) {
        if let Some(listed) = self.lister.poll()
            && let Some(request) = self.browser.accept(listed.id)
        {
            self.apply_listing(request, listed.result, listed.gone);
            if self.browser.take_again() {
                self.reload();
            }
        }
        if let Some(request) = self.browser.opening()
            && let Some(left) = worker::SHOW_AFTER.checked_sub(request.since.elapsed())
        {
            ctx.request_repaint_after(left);
        }
    }

    fn apply_listing(
        &mut self,
        request: Request,
        result: io::Result<Folder>,
        gone: Option<PathBuf>,
    ) {
        let folder = match result {
            Ok(folder) => folder,
            Err(err) => {
                match self.browser.failed(&request, gone) {
                    Failed::Climb(dir) => self.climb(dir),
                    failed => {
                        self.show_error(format!("Can't open {}: {err}", request.dir.display()));
                        if failed == Failed::Recover {
                            self.reload();
                        }
                    }
                }
                return;
            }
        };
        let drive = self
            .volume_of(&request.dir, &folder.resolved)
            .map(|volume| volume.id.clone());
        let cursor = self.cursor();
        let arrival =
            self.browser
                .arrive(request, folder, drive, self.settings.show_hidden(), cursor);
        if arrival.fresh {
            self.leave_select_mode();
            self.landing = true;
        } else if !self.selected.is_empty() {
            let listed: HashSet<&PathBuf> =
                self.browser.entries().iter().map(|e| &e.path).collect();
            self.selected.retain(|path| listed.contains(path));
        }
        self.scroll_to_sel = true;
        self.grid_sel = arrival
            .entry
            .map_or_else(|| self.first_action(), |i| self.tile_of_entry(i));
        match arrival.restore {
            Restore::Nothing => {}
            Restore::Scroll(scroll) => self.scroll_to_sel = scroll,
            Restore::Tile(sel) => self.select(sel),
        }
        if let Some(focus) = arrival.focus {
            self.focus = focus;
        }
    }

    fn go_up(&mut self) {
        match self.browser.up() {
            Up::Stay => {}
            Up::Settings => self.open_settings_page(Page::Main, Some(Action::Diagnostics)),
            Up::Folder { parent, came_from } => self.open(parent, Some(&came_from)),
        }
    }

    fn activate(&mut self, index: usize) {
        match self.tile(index) {
            Some(Tile::Action(action)) => self.run_action(action),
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
        let show = !self.settings.show_hidden();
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
        let (mut took, mut finished, mut moved) = (false, None, false);
        if let Some(session) = self.session_mut()
            && let EmbeddedApp::Mover(mover) = &mut session.app
        {
            (took, finished) = mover.poll();
            moved = (finished.is_some() || !mover.working()) && mover.moved_any();
            let last = mover.controls().len().saturating_sub(1);
            session.control = session.control.min(last);
        }
        if moved && self.staged.as_ref().is_some_and(|s| s.op == StageOp::Cut) {
            self.staged = None;
        }
        match finished {
            Some(Ended::Done(text)) => {
                self.close_app();
                if !text.is_empty() {
                    self.show_info(text);
                }
            }
            Some(Ended::Refused(refusal)) => {
                self.close_app();
                match refusal {
                    Refusal::AlreadyHere(_) => self.show_info(refusal.to_string()),
                    Refusal::IntoItself(_) | Refusal::Taken(_) => {
                        self.show_error(refusal.to_string());
                    }
                }
            }
            None => {}
        }
        took
    }

    pub(super) fn poll_operations(&mut self) -> bool {
        let took = self.poll_mover() | self.poll_updater();
        self.hold_suspend();
        took
    }

    fn hold_suspend(&mut self) {
        let working = self.app().is_some_and(EmbeddedApp::holds_suspend);
        if let Some(inhibit) = &mut self.inhibit {
            inhibit.set_active(working);
        }
    }

    fn guard_quit(&mut self, ctx: &egui::Context) {
        if !ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        let Some(session) = self.session_mut() else {
            return;
        };
        let why = match session.app.quit() {
            Quit::Allowed => return,
            Quit::Asked(why) => {
                session.control = 0;
                why
            }
            Quit::Refused(why) => why.to_owned(),
        };
        ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        self.show_error(why);
    }

    fn reload(&mut self) {
        match self.browser.refresh(Instant::now()) {
            Refresh::Skip => {}
            Refresh::List => self.send_listing(),
        }
    }
}

impl eframe::App for Filepad {
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.scale
            .apply(ctx, &self.settings, frame.winit_window().map(AsRef::as_ref));
        let drawing = root_pass::take(ctx);
        if !drawing || ctx.input(|i| i.viewport().close_requested()) {
            self.poll_operations();
        }
        self.poll_listing(ctx);
        if !self.opening() && self.lister.take_changed() {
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

        let hidden = self.app().is_some_and(|app| !app.shown());
        match &self.screen {
            Screen::App(_) if !hidden => self.app_view(ui, frame),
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
                    Screen::Browser(Overlay::Working(_)) => self.working_popup(ui),
                    _ => {}
                }
            }
        }

        self.poll_jobs(ui.ctx());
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
