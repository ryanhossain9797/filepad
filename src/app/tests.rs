mod editing;
mod item_popup;
mod keyboard;
mod launcher;
mod layout;
mod mover;
mod name_app;
mod navigation;
mod player;
mod sidebar;
mod storage;
mod trash;
mod updates;
mod viewer;

use std::fs;

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::time::{Duration, Instant};

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use rstest::rstest;

use super::actions::{Action, Tile};
use super::item_menu::{ItemAction, ItemMenu};
use super::{Filepad, Focus, Overlay, Page, Screen, View};
use crate::embedded::EmbeddedApp;
use crate::embedded::editor::{self, Disk, Draft, Loaded};
use crate::embedded::updater::Control;
use crate::embedded::updater::Phase;
use crate::embedded::wake;
use crate::input::gamepad::{Gamepads, PadButton, PadEvent};
use crate::settings::Settings;
use crate::ui::popup::Popup;
use crate::ui::widgets;
use crate::worker::Job;

struct Pad {
    harness: Harness<'static, Filepad>,
    buttons: Sender<PadEvent>,
    home: tempfile::TempDir,
}

impl Pad {
    fn new(setup: impl FnOnce(&Path)) -> Self {
        Self::sized([1280.0, 800.0], setup)
    }

    fn sized(size: [f32; 2], setup: impl FnOnce(&Path)) -> Self {
        Self::built(Harness::builder().with_size(size), setup)
    }

    fn at_60_fps(setup: impl FnOnce(&Path)) -> Self {
        let builder = Harness::builder()
            .with_size([1280.0, 800.0])
            .with_step_dt(1.0 / 60.0);
        Self::built(builder, setup)
    }

    fn built(builder: egui_kittest::HarnessBuilder<Filepad>, setup: impl FnOnce(&Path)) -> Self {
        let home = tempfile::tempdir().unwrap();
        setup(home.path());
        let (buttons, events) = mpsc::channel();
        let dir = home.path().to_path_buf();
        let (settings, _) = Settings::load_from(dir.join(".config/filepad/settings.toml"));
        let mut harness = builder.build_eframe(move |cc| {
            Filepad::with(cc, Gamepads::from_channel(events), dir, settings, false)
        });
        harness.state_mut().clipboard = crate::platform::clipboard::Clipboard::local();
        harness.run_steps(3);
        let mut pad = Self {
            harness,
            buttons,
            home,
        };
        pad.settle();
        pad
    }

    fn settle(&mut self) {
        self.until("the folder listing and the file jobs", |app| {
            app.browser.pending().is_none()
                && !matches!(app.app(), Some(EmbeddedApp::Editor(editor)) if editor.busy())
                && !matches!(app.app(), Some(EmbeddedApp::Name(name)) if name.busy())
                && !matches!(&app.screen, Screen::Browser(Overlay::Working(_)))
        });
        self.harness.run_steps(2);
    }

    fn count_wakes(&mut self) -> std::sync::Arc<std::sync::atomic::AtomicUsize> {
        let count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (seen, ctx) = (std::sync::Arc::clone(&count), self.harness.ctx.clone());
        self.harness.state_mut().wake = std::sync::Arc::new(move || {
            seen.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            ctx.request_repaint();
        });
        count
    }

    fn press(&mut self, button: PadButton) {
        for pressed in [true, false] {
            self.buttons.send(PadEvent { button, pressed }).unwrap();
            self.harness.run_steps(2);
        }
        self.settle();
    }

    fn presses(&mut self, buttons: &[PadButton]) {
        for &button in buttons {
            self.press(button);
        }
    }

    fn app(&self) -> &Filepad {
        self.harness.state()
    }

    fn item_menu(&self) -> Option<&ItemMenu> {
        match &self.app().screen {
            Screen::Browser(Overlay::Item(menu)) => Some(menu),
            _ => None,
        }
    }

    fn item_popup(&self) -> Option<&Popup<ItemAction>> {
        self.item_menu().map(|menu| &menu.popup)
    }

    fn pick(&mut self, label: &str) {
        let popup = self.item_popup().expect("the item popup is open");
        let labels = popup.labels();
        let at = |label: &str| labels.iter().position(|l| *l == label).unwrap();
        let (from, to) = (at(popup.selected_label()), at(label));
        let step = if to > from { Right } else { Left };
        for _ in 0..from.abs_diff(to) {
            self.press(step);
        }
        assert_eq!(self.item_popup().unwrap().selected_label(), label);
    }

    fn stage_popup_open(&self) -> bool {
        matches!(self.app().screen, Screen::Browser(Overlay::Stage(_)))
    }

    fn go_to_first_entry(&mut self) {
        let app = self.app();
        let first = app
            .browser
            .entries()
            .iter()
            .position(|e| e.kind != crate::files::entries::Kind::Parent)
            .expect("the folder has entries");
        let index = app.tile_of_entry(first);
        self.harness.state_mut().select(index);
        self.harness.run_steps(2);
    }

    fn go_to_action(&mut self, action: Action) {
        let app = self.app();
        let index = (0..app.tile_count())
            .find(|&i| matches!(app.tile(i), Some(Tile::Action(a)) if a == action))
            .expect("the action is shown here");
        let state = self.harness.state_mut();
        state.focus = Focus::Grid;
        state.select(index);
        self.harness.run_steps(2);
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.home.path().join(relative)
    }

    fn selected_name(&self) -> String {
        let app = self.app();
        app.entry_at(app.grid_sel)
            .map(|e| e.name.clone())
            .unwrap_or_default()
    }

    fn go_to_sidebar_row(&mut self, ups: usize) {
        self.presses(&[Left; 8]);
        assert_eq!(self.app().focus, Focus::Sidebar);
        assert_eq!(
            self.app().sidebar_sel,
            0,
            "the sidebar should start on Settings"
        );
        for _ in 0..ups {
            self.press(Up);
        }
    }

    fn notice(&self) -> Option<String> {
        self.app().notice.as_ref().map(|n| n.text.clone())
    }

    fn until(&mut self, what: &str, mut done: impl FnMut(&Filepad) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !done(self.harness.state()) {
            assert!(Instant::now() < deadline, "timed out waiting for {what}");
            self.harness.step();
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

use PadButton::{Down, East as B, Left, Right, South as A, Start, Up};

fn folders(home: &Path) {
    fs::create_dir(home.join("alpha")).unwrap();
    fs::create_dir(home.join("beta")).unwrap();
    fs::write(home.join("alpha/note.txt"), "hello\n").unwrap();
}

fn close_window(pad: &mut Pad) {
    pad.harness
        .input_mut()
        .viewports
        .entry(egui::ViewportId::ROOT)
        .or_default()
        .events
        .push(egui::ViewportEvent::Close);
    pad.harness.step();
}

#[test]
fn a_click_on_an_apps_control_runs_it_and_clears_the_notice() {
    let mut pad = Pad::new(folders);
    pad.go_to_action(Action::NewFolder);
    pad.press(A);
    pad.harness.get_by_label("Cancel").click();
    pad.harness.run_steps(2);
    assert!(pad.app().app().is_none());
    assert!(!pad.path("New folder").exists());
    pad.presses(&[A, B]);
    assert!(!pad.app().keyboard_shown());
    pad.harness.state_mut().show_error("an old problem");
    pad.harness.run_steps(2);
    pad.harness.get_by_label("Keyboard").click();
    pad.harness.run_steps(2);
    assert!(pad.app().keyboard_shown());
    assert_eq!(pad.notice(), None);
}

fn one_file(name: &'static str) -> impl FnOnce(&Path) {
    move |home: &Path| fs::write(home.join(name), "").unwrap()
}

fn window_commands(pad: &Pad) -> &[egui::ViewportCommand] {
    &pad.harness.output().viewport_output[&egui::ViewportId::ROOT].commands
}

fn same_input_time(pad: &mut Pad) {
    let time = pad.harness.ctx.input(|i| i.time);
    pad.harness.input_mut().time = Some(time);
}

fn send(pad: &mut Pad, button: PadButton, pressed: bool) {
    pad.buttons.send(PadEvent { button, pressed }).unwrap();
    pad.harness.step();
}

fn slow_listing(dir: &Path) -> std::io::Result<Vec<crate::files::entries::Entry>> {
    std::thread::sleep(Duration::from_millis(500));
    crate::files::entries::load_dir(dir)
}
