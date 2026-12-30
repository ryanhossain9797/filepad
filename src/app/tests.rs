mod item_popup;
mod layout;
mod mover;
mod sidebar;
mod storage;
mod trash;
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

#[test]
fn a_refresh_that_lands_after_a_move_keeps_the_move() {
    let mut pad = Pad::new(folders);
    assert_eq!(pad.selected_name(), "alpha");
    let beta = pad.app().grid_sel + 1;
    pad.harness.state_mut().reload();
    pad.harness.state_mut().select(beta);
    pad.settle();
    assert_eq!(pad.selected_name(), "beta");
}

#[test]
fn starts_in_home_on_the_first_item() {
    let pad = Pad::new(folders);
    assert_eq!(pad.app().browser.cwd(), pad.home.path());
    assert_eq!(pad.app().focus, Focus::Grid);
    assert_eq!(pad.selected_name(), "alpha");
    let version = concat!("Filepad ", env!("CARGO_PKG_VERSION"));
    assert!(pad.harness.query_by_label(version).is_some());
}

#[test]
fn a_opens_a_folder_and_b_comes_back_to_it() {
    let mut pad = Pad::new(folders);
    pad.press(Right);
    assert_eq!(pad.selected_name(), "beta");
    pad.press(A);
    assert_eq!(pad.app().browser.cwd(), pad.path("beta"));
    pad.press(B);
    assert_eq!(pad.app().browser.cwd(), pad.home.path());
    assert_eq!(pad.selected_name(), "beta");
}

#[test]
fn copy_and_paste_through_the_popup_and_the_clipboard_tile() {
    let mut pad = Pad::new(folders);
    pad.presses(&[A, Start, Right, A]);
    assert!(pad.app().staged.is_some());
    assert!(pad.item_popup().is_none());

    pad.presses(&[B, Right, A]);
    assert_eq!(pad.app().browser.cwd(), pad.path("beta"));
    pad.presses(&[Right, Right, Right, A]);
    assert!(pad.stage_popup_open());
    pad.press(A);
    pad.until("the paste job", |app| {
        app.app().is_none() && app.notice.is_some()
    });
    assert_eq!(
        fs::read_to_string(pad.path("beta/note.txt")).unwrap(),
        "hello\n"
    );
    assert!(pad.path("alpha/note.txt").exists());
}

#[test]
fn delete_asks_first_and_cancel_keeps_the_folder() {
    let mut pad = Pad::new(folders);
    pad.press(Start);
    pad.pick("Delete");
    pad.press(A);
    assert!(pad.item_popup().is_some());
    assert!(
        pad.harness
            .query_by_label("A  Confirm    B  Back")
            .is_some()
    );
    pad.press(A);
    assert!(pad.item_popup().is_some());
    assert!(
        pad.harness
            .query_by_label("A  Select    B  Close")
            .is_some()
    );
    pad.press(B);
    assert!(pad.item_popup().is_none());
    assert_eq!(pad.app().browser.cwd(), pad.home.path());
    assert!(pad.path("alpha").exists());

    pad.press(Start);
    pad.pick("Delete");
    pad.presses(&[A, Right, A]);
    pad.until("the delete job", |app| {
        app.app().is_none() && app.notice.is_some()
    });
    pad.settle();
    assert!(!pad.path("alpha").exists());
    assert_eq!(pad.notice().as_deref(), Some("Deleted alpha"));
    assert_eq!(pad.selected_name(), "beta");
}

#[test]
fn select_mode_ticks_items_and_b_leaves_it() {
    let mut pad = Pad::new(folders);
    pad.go_to_action(Action::Select);
    pad.press(A);
    assert!(pad.app().select_mode);
    assert!(pad.harness.query_by_label("0 selected").is_some());
    pad.go_to_first_entry();
    pad.presses(&[A, Right, A]);
    assert!(pad.harness.query_by_label("2 selected").is_some());
    assert_eq!(pad.app().selected.len(), 2);
    pad.press(B);
    assert!(!pad.app().select_mode);
    assert!(pad.app().selected.is_empty());
    assert_eq!(pad.app().browser.cwd(), pad.home.path());
}

#[test]
fn new_folder_opens_the_name_app_and_creates_it() {
    let mut pad = Pad::new(folders);
    pad.presses(&[Up, Right, Right, A]);
    assert!(matches!(pad.app().app(), Some(EmbeddedApp::Name(_))));
    pad.presses(&[Up; 5]);
    pad.press(A);
    assert!(pad.app().app().is_none());
    assert!(pad.path("New folder").is_dir());
    assert_eq!(pad.selected_name(), "New folder");
}

#[test]
fn new_folder_opens_without_a_number_and_takes_the_next_free_name_at_create() {
    let mut pad = Pad::new(|home| {
        folders(home);
        fs::create_dir(home.join("New folder")).unwrap();
    });
    pad.presses(&[Up, Right, Right, A]);
    let Some(EmbeddedApp::Name(name)) = pad.app().app() else {
        panic!("the Name app didn't open");
    };
    assert_eq!(name.text, "New folder");
    pad.presses(&[Right; 7]);
    pad.press(A);
    assert!(pad.app().app().is_none());
    assert!(pad.path("New folder (2)").is_dir());
    assert_eq!(pad.selected_name(), "New folder (2)");
    assert_eq!(
        pad.notice().as_deref(),
        Some("Created New folder (2) (New folder was taken)")
    );
}

#[test]
fn paste_with_rename_duplicates_a_copy_in_its_own_folder() {
    let mut pad = Pad::new(folders);
    pad.presses(&[A, Start, Right, A]);
    assert!(pad.app().staged.is_some());
    pad.presses(&[Up, Right, Right, Right, Right, A]);
    assert!(pad.stage_popup_open());
    pad.presses(&[Right, Right, A]);
    pad.until("the paste job", |app| {
        app.app().is_none() && app.notice.is_some()
    });
    assert!(pad.notice().is_some_and(|n| n.contains("as note (2).txt")));
    assert_eq!(
        fs::read_to_string(pad.path("alpha/note (2).txt")).unwrap(),
        "hello\n"
    );
}

#[test]
fn closing_the_editor_with_unsaved_changes_asks_first() {
    let mut pad = Pad::new(folders);
    pad.presses(&[A, Start]);
    pad.pick("Edit");
    pad.press(A);
    assert!(matches!(pad.app().app(), Some(EmbeddedApp::Editor(_))));
    pad.harness.event(egui::Event::Text("more ".into()));
    pad.harness.run_steps(2);
    pad.settle();
    pad.presses(&[B, B]);
    let Some(EmbeddedApp::Editor(editor)) = pad.app().app() else {
        panic!("the editor closed with unsaved changes");
    };
    assert!(!editor.typing());
    pad.press(A);
    assert!(pad.app().app().is_none());
    assert_eq!(
        fs::read_to_string(pad.path("alpha/note.txt")).unwrap(),
        "more hello\n"
    );
}

#[test]
fn closing_over_a_file_changed_elsewhere_asks_with_cancel_first() {
    use crate::embedded::editor::Control;
    let mut pad = Pad::new(folders);
    pad.presses(&[A, Start]);
    pad.pick("Edit");
    pad.press(A);
    pad.harness.event(egui::Event::Text("more ".into()));
    pad.harness.run_steps(2);
    pad.settle();
    let note = pad.path("alpha/note.txt");
    fs::write(&note, "theirs\n").unwrap();
    pad.presses(&[B, B, A]);
    pad.until("the conflict question", |app| {
        matches!(app.app(), Some(EmbeddedApp::Editor(e)) if e.controls()[0] == Control::Cancel)
    });
    assert_eq!(pad.app().session().unwrap().control, 0);
    pad.press(A);
    assert!(editor(&pad).typing());
    assert_eq!(fs::read_to_string(&note).unwrap(), "theirs\n");

    pad.presses(&[B, A]);
    pad.until("the conflict question", |app| {
        matches!(app.app(), Some(EmbeddedApp::Editor(e)) if e.controls()[0] == Control::Cancel)
    });
    pad.presses(&[Right, Right, A]);
    pad.until("the editor to close", |app| app.app().is_none());
    assert_eq!(fs::read_to_string(&note).unwrap(), "more hello\n");
}

fn conflict(pad: &mut Pad, theirs: &[u8]) -> std::path::PathBuf {
    use crate::embedded::editor::Control;
    pad.presses(&[A, Start]);
    pad.pick("Edit");
    pad.press(A);
    pad.harness.event(egui::Event::Text("more ".into()));
    pad.harness.run_steps(2);
    pad.settle();
    let note = pad.path("alpha/note.txt");
    fs::write(&note, theirs).unwrap();
    pad.presses(&[B, A]);
    pad.until("the conflict question", |app| {
        matches!(app.app(), Some(EmbeddedApp::Editor(e)) if e.controls()[0] == Control::Cancel)
    });
    note
}

#[test]
fn reload_lands_on_save_and_a_second_press_saves_rather_than_closes() {
    let mut pad = Pad::new(folders);
    let note = conflict(&mut pad, b"theirs\n");
    pad.presses(&[Right, A]);
    pad.until(
        "the reload",
        |app| matches!(app.app(), Some(EmbeddedApp::Editor(e)) if e.typing()),
    );
    assert_eq!(pad.notice().as_deref(), Some("Reloaded note.txt"));
    assert_eq!(pad.app().session().unwrap().control, 0);
    assert!(!editor(&pad).is_dirty());
    pad.press(A);
    assert!(
        pad.app().app().is_some(),
        "A after a reload closed the editor"
    );
    assert_eq!(
        pad.notice().as_deref(),
        Some("No changes to save in note.txt")
    );
    assert_eq!(fs::read_to_string(&note).unwrap(), "theirs\n");
}

#[test]
fn a_reload_that_fails_returns_to_the_file_with_the_reason() {
    let mut pad = Pad::new(folders);
    conflict(&mut pad, &[0xff, 0xfe]);
    pad.presses(&[Right, A]);
    pad.until("the editor to close", |app| app.app().is_none());
    assert_eq!(pad.notice().as_deref(), Some("note.txt isn't a text file"));
    pad.settle();
    assert_eq!(pad.selected_name(), "note.txt");
}

fn undo(pad: &mut Pad) {
    pad.harness.event(egui::Event::Key {
        key: egui::Key::Z,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    });
    pad.harness.run_steps(2);
    pad.settle();
}

fn editor(pad: &Pad) -> &crate::embedded::editor::Editor {
    match pad.app().app() {
        Some(EmbeddedApp::Editor(editor)) => editor,
        _ => panic!("the editor isn't open"),
    }
}

#[test]
fn undo_in_a_newly_opened_file_never_brings_back_the_last_files_text() {
    let mut pad = Pad::new(|home| {
        folders(home);
        fs::write(home.join("alpha/other.txt"), "other\n").unwrap();
    });
    pad.presses(&[A, Start]);
    pad.pick("Edit");
    pad.press(A);
    pad.harness.event(egui::Event::Text("more ".into()));
    pad.harness.run_steps(2);
    pad.settle();
    assert!(editor(&pad).is_dirty());
    undo(&mut pad);
    assert!(!editor(&pad).is_dirty(), "undo didn't restore the file");
    pad.harness.event(egui::Event::Text("more ".into()));
    pad.harness.run_steps(2);
    pad.settle();
    pad.presses(&[B, B, A]);
    assert!(pad.app().app().is_none());
    assert_eq!(
        fs::read_to_string(pad.path("alpha/note.txt")).unwrap(),
        "more hello\n"
    );
    pad.presses(&[Right, Start]);
    pad.pick("Edit");
    pad.press(A);
    assert_eq!(editor(&pad).path, pad.path("alpha/other.txt"));
    undo(&mut pad);
    assert_eq!(editor(&pad).path, pad.path("alpha/other.txt"));
    assert!(!editor(&pad).is_dirty());
}

#[test]
fn quitting_with_unsaved_changes_is_refused() {
    let mut pad = Pad::new(folders);
    edit_with_a_refused_quit(&mut pad);
    assert!(pad.notice().is_some_and(|n| n.contains("before quitting")));
}

fn edit_with_a_refused_quit(pad: &mut Pad) {
    pad.presses(&[A, Start]);
    pad.pick("Edit");
    pad.press(A);
    pad.harness.event(egui::Event::Text("x".into()));
    pad.harness.run_steps(2);
    pad.settle();
    pad.harness
        .input_mut()
        .viewports
        .entry(egui::ViewportId::ROOT)
        .or_default()
        .events
        .push(egui::ViewportEvent::Close);
    pad.harness.run_steps(2);
    pad.settle();
    assert!(matches!(pad.app().app(), Some(EmbeddedApp::Editor(editor)) if !editor.typing()));
}

#[rstest]
#[case::save(false, "xhello\n")]
#[case::discard(true, "hello\n")]
fn answering_a_refused_quit_finishes_quitting(#[case] discard: bool, #[case] saved: &str) {
    let mut pad = Pad::new(folders);
    edit_with_a_refused_quit(&mut pad);
    if discard {
        pad.press(Right);
    }
    send(&mut pad, A, true);
    pad.until("the editor to close", |app| app.app().is_none());
    assert!(window_commands(&pad).contains(&egui::ViewportCommand::Close));
    assert_eq!(
        fs::read_to_string(pad.path("alpha/note.txt")).unwrap(),
        saved
    );
}

struct HeldWrite(std::sync::Mutex<mpsc::Receiver<()>>);

impl Disk for HeldWrite {
    fn load(&self, path: &Path, name: &str) -> Result<Loaded, editor::Error> {
        editor::load(path, name)
    }

    fn write(&self, draft: &Draft) -> Result<(), editor::Error> {
        let _ = self.0.lock().unwrap().recv();
        editor::write(draft)
    }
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
fn quitting_during_a_save_waits_for_it_then_quits() {
    let mut pad = Pad::new(folders);
    edit_with_a_refused_quit(&mut pad);
    let (release, held) = mpsc::channel();
    let Some(EmbeddedApp::Editor(editor)) = pad.harness.state_mut().app_mut() else {
        panic!("the editor isn't open");
    };
    editor.set_disk(std::sync::Arc::new(HeldWrite(std::sync::Mutex::new(held))));
    send(&mut pad, A, true);
    send(&mut pad, A, false);
    assert_eq!(
        self::editor(&pad).question().as_deref(),
        Some("Saving note.txt…")
    );
    close_window(&mut pad);
    assert!(matches!(pad.app().app(), Some(EmbeddedApp::Editor(_))));
    assert!(window_commands(&pad).contains(&egui::ViewportCommand::CancelClose));
    assert!(!window_commands(&pad).contains(&egui::ViewportCommand::Close));
    assert_eq!(
        pad.notice().as_deref(),
        Some("Saving note.txt. Filepad quits once it's saved")
    );
    assert_eq!(
        fs::read_to_string(pad.path("alpha/note.txt")).unwrap(),
        "hello\n"
    );
    release.send(()).unwrap();
    pad.until("the save to land", |app| app.app().is_none());
    assert!(window_commands(&pad).contains(&egui::ViewportCommand::Close));
    assert_eq!(
        fs::read_to_string(pad.path("alpha/note.txt")).unwrap(),
        "xhello\n"
    );
}

#[test]
fn going_back_to_editing_after_a_refused_quit_forgets_the_quit() {
    let mut pad = Pad::new(folders);
    edit_with_a_refused_quit(&mut pad);
    pad.press(B);
    assert!(matches!(pad.app().app(), Some(EmbeddedApp::Editor(editor)) if editor.typing()));
    pad.presses(&[B, B]);
    assert!(pad.harness.query_by_label("Discard").is_some());
    send(&mut pad, A, true);
    pad.until("the editor to close", |app| app.app().is_none());
    assert!(!window_commands(&pad).contains(&egui::ViewportCommand::Close));
    assert_eq!(
        fs::read_to_string(pad.path("alpha/note.txt")).unwrap(),
        "xhello\n"
    );
}

#[test]
fn hiding_the_terminal_keeps_its_shell_and_exit_ends_it() {
    let mut pad = Pad::new(folders);
    pad.go_to_action(Action::Terminal);
    pad.press(A);
    assert!(matches!(pad.app().app(), Some(EmbeddedApp::Terminal)));
    pad.presses(&[B, A]);
    assert!(pad.app().app().is_none());
    assert!(pad.app().terminal.cwd().is_some());
    pad.press(A);
    assert!(matches!(pad.app().app(), Some(EmbeddedApp::Terminal)));
    assert!(!pad.app().keyboard_shown());
    pad.press(B);
    assert!(pad.app().app().is_none());
    assert!(pad.app().terminal.cwd().is_some());
    pad.press(A);
    assert!(matches!(pad.app().app(), Some(EmbeddedApp::Terminal)));
    pad.presses(&[Right, A]);
    assert!(pad.app().app().is_none());
    assert!(pad.app().terminal.cwd().is_none());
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
#[test]
fn start_on_an_action_tile_opens_nothing_and_a_runs_it_even_in_select_mode() {
    let mut pad = Pad::new(folders);
    pad.presses(&[Up, Right]);
    assert_eq!(pad.selected_name(), "");
    pad.press(Start);
    assert!(pad.item_popup().is_none());
    pad.go_to_action(Action::Select);
    pad.press(A);
    assert!(pad.app().select_mode);
    pad.go_to_first_entry();
    pad.press(A);
    assert_eq!(pad.app().selected.len(), 1);
    pad.presses(&[Up, Right, Right, A]);
    assert!(matches!(pad.app().app(), Some(EmbeddedApp::Name(_))));
    assert!(!pad.app().select_mode);
    assert!(pad.app().selected.is_empty());
}

#[test]
fn the_clipboard_tile_does_nothing_until_something_is_staged() {
    let mut pad = Pad::new(folders);
    pad.presses(&[Up, Right, Right, Right, Right, A]);
    assert!(!pad.stage_popup_open());
    assert!(pad.notice().is_some_and(|n| n.contains("Nothing to paste")));
}

#[test]
fn hidden_files_can_be_hidden_and_the_choice_is_saved() {
    let mut pad = Pad::new(|home| {
        folders(home);
        fs::write(home.join(".dotfile"), "").unwrap();
    });
    let dotfile = |pad: &Pad| {
        pad.app()
            .browser
            .entries()
            .iter()
            .any(|e| e.name == ".dotfile")
    };
    assert!(dotfile(&pad));
    let home = pad.home.path().to_path_buf();
    pad.go_to_sidebar_row(0);
    pad.press(A);
    pad.go_to_action(Action::Hidden);
    pad.press(A);
    assert!(matches!(
        pad.app().browser.view(),
        View::Settings(Page::Main)
    ));
    let saved = fs::read_to_string(pad.path(".config/filepad/settings.toml")).unwrap();
    assert!(saved.contains("show_hidden = false"));
    pad.harness.state_mut().open(home.clone(), None);
    pad.settle();
    assert!(!dotfile(&pad));
    pad.go_to_sidebar_row(0);
    pad.press(A);
    pad.go_to_action(Action::Hidden);
    pad.press(A);
    pad.harness.state_mut().open(home, None);
    pad.settle();
    assert!(dotfile(&pad));
}

#[test]
fn the_sidebar_wraps_around() {
    let mut pad = Pad::new(folders);
    pad.go_to_sidebar_row(1);
    assert_eq!(pad.app().sidebar_sel, pad.app().sidebar_rows() - 1);
    pad.press(Down);
    assert_eq!(pad.app().sidebar_sel, 0);
}

#[test]
fn a_refresh_keeps_the_highlight_on_the_same_file() {
    let mut pad = Pad::new(|home| {
        fs::write(home.join("y.txt"), "").unwrap();
        fs::write(home.join("z.txt"), "").unwrap();
    });
    pad.press(Right);
    assert_eq!(pad.selected_name(), "z.txt");
    fs::write(pad.path("a.txt"), "").unwrap();
    pad.harness.state_mut().reload();
    pad.settle();
    assert_eq!(pad.selected_name(), "z.txt");
}

#[test]
fn a_refresh_after_the_highlighted_file_goes_keeps_the_position() {
    let mut pad = Pad::new(|home| {
        for name in ["a.txt", "b.txt", "c.txt"] {
            fs::write(home.join(name), "").unwrap();
        }
    });
    pad.press(Right);
    assert_eq!(pad.selected_name(), "b.txt");
    fs::remove_file(pad.path("b.txt")).unwrap();
    pad.harness.state_mut().reload();
    pad.settle();
    assert_eq!(pad.selected_name(), "c.txt");
}

#[test]
fn a_refresh_after_this_folder_is_gone_goes_up_to_one_that_exists() {
    let mut pad = Pad::new(folders);
    pad.press(A);
    assert_eq!(pad.app().browser.cwd(), pad.path("alpha"));
    fs::remove_dir_all(pad.path("alpha")).unwrap();
    pad.harness.state_mut().show_info("Deleted alpha");
    pad.harness.state_mut().reload();
    pad.settle();
    assert_eq!(pad.app().browser.cwd(), pad.home.path());
    assert_eq!(pad.notice().as_deref(), Some("Deleted alpha"));
    assert!(
        pad.app()
            .browser
            .entries()
            .iter()
            .all(|e| e.name != "alpha")
    );
}

fn one_file(name: &'static str) -> impl FnOnce(&Path) {
    move |home: &Path| fs::write(home.join(name), "").unwrap()
}

#[rstest]
#[case("clip.mp4")]
#[case("song.flac")]
fn play_comes_first_for_video_and_audio_and_needs_opengl(#[case] name: &'static str) {
    let mut pad = Pad::new(one_file(name));
    assert_eq!(pad.selected_name(), name);
    pad.presses(&[Start, A]);
    assert!(pad.app().app().is_none(), "{name} opened something");
    let notice = pad.notice().unwrap_or_default();
    assert!(
        notice.starts_with(&format!("Can't play {name}: ")),
        "{notice}"
    );
    assert!(notice.contains("needs OpenGL"), "{notice}");
}

#[test]
fn play_isnt_offered_for_a_file_that_isnt_media() {
    let mut pad = Pad::new(one_file("notes.txt"));
    pad.presses(&[Start, A]);
    assert!(
        pad.app().staged.is_some(),
        "the first option should have been Cut"
    );
    assert!(pad.notice().is_some_and(|n| n.starts_with("Cut ")));
}

#[test]
fn the_settings_folder_zooms_live_reflows_and_saves() {
    let mut pad = Pad::new(folders);
    let cols = pad.app().cols;
    pad.go_to_sidebar_row(0);
    pad.press(A);
    assert!(matches!(
        pad.app().browser.view(),
        View::Settings(Page::Main)
    ));
    assert_eq!(pad.app().focus, Focus::Grid);
    assert_eq!(pad.app().tile_count(), 6);
    assert!(pad.harness.query_by_label("Settings").is_some());
    assert!(pad.harness.query_by_label("Zoom +").is_some());
    assert!(pad.harness.query_by_label("Zoom −").is_some());
    assert!(pad.harness.query_by_label("Reset zoom").is_some());
    assert!(pad.harness.query_by_label("Hidden files").is_some());
    pad.press(A);
    assert_eq!(pad.app().scale.percent(), 110);
    assert!(pad.app().cols < cols);
    assert!(
        fs::read_to_string(pad.path(".config/filepad/settings.toml"))
            .unwrap()
            .contains("= 110")
    );
    pad.presses(&[Right, A, A]);
    assert_eq!(pad.app().scale.percent(), 90);
    pad.presses(&[Right, A]);
    assert_eq!(pad.app().scale.percent(), 100);
    pad.press(B);
    assert!(matches!(
        pad.app().browser.view(),
        View::Settings(Page::Main)
    ));
    pad.presses(&[Left, Left, Left, Down, A]);
    pad.settle();
    assert!(matches!(pad.app().browser.view(), View::Folder));
    assert_eq!(pad.app().browser.cwd(), Path::new("/"));
}

#[test]
fn action_menus_keep_the_controller_selection_and_hints_visible_at_200_percent() {
    let mut pad = Pad::new(|home| {
        fs::write(home.join("note.txt"), "sample").unwrap();
        let config = home.join(".config/filepad");
        fs::create_dir_all(&config).unwrap();
        fs::write(
            config.join("settings.toml"),
            "show_hidden = false\n[displays]\n'Unknown display-1280x800' = 200\n",
        )
        .unwrap();
    });
    assert_eq!(pad.app().scale.percent(), 200);
    pad.press(Start);
    pad.pick("Delete");
    let visible = |pad: &Pad, label: &str, hint: &str| {
        let tile = pad.harness.get_by_label(label).rect();
        let footer = pad.harness.get_by_label(hint).rect();
        let screen = pad.harness.ctx.content_rect();
        assert!(
            screen.contains_rect(tile),
            "{label} is clipped: {tile:?} in {screen:?}"
        );
        assert!(
            screen.contains_rect(footer),
            "hint is clipped: {footer:?} in {screen:?}"
        );
        assert!(
            tile.bottom() <= footer.top(),
            "{label} {tile:?} overlaps the hint {footer:?} in {screen:?}"
        );
    };
    pad.harness.run_steps(30);
    pad.settle();
    visible(&pad, "Delete", "A  Select    B  Close");
    pad.harness.get_by_label("Delete").hover();
    pad.harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, 800.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: egui::Modifiers::NONE,
    });
    pad.harness.run_steps(30);
    pad.settle();
    assert!(
        !pad.harness
            .ctx
            .content_rect()
            .contains_rect(pad.harness.get_by_label("Delete").rect()),
        "mouse scrolling should not be pulled back to the controller selection"
    );
    pad.pick("Cut");
    pad.harness.run_steps(30);
    pad.settle();
    visible(&pad, "Cut", "A  Select    B  Close");
    pad.pick("Delete");
    pad.press(A);
    pad.harness.run_steps(30);
    pad.settle();
    visible(&pad, "Cancel", "A  Confirm    B  Back");
    pad.press(Right);
    pad.harness.run_steps(30);
    pad.settle();
    visible(&pad, "Delete forever", "A  Confirm    B  Back");
    pad.press(B);
    pad.harness.set_size(egui::vec2(320.0, 200.0));
    pad.harness.run_steps(30);
    pad.settle();
    visible(&pad, "Delete", "A  Select    B  Close");
    pad.press(A);
    pad.harness.run_steps(30);
    pad.settle();
    visible(&pad, "Cancel", "A  Confirm    B  Back");
    assert!(
        pad.harness.ctx.content_rect().contains_rect(
            pad.harness
                .get_by_label("Delete forever? This can't be undone.")
                .rect()
        )
    );
    pad.press(Right);
    pad.harness.run_steps(30);
    pad.settle();
    visible(&pad, "Delete forever", "A  Confirm    B  Back");
    assert!(
        pad.harness.ctx.content_rect().contains_rect(
            pad.harness
                .get_by_label("Delete forever? This can't be undone.")
                .rect()
        )
    );
    pad.presses(&[B, B, Start]);
    pad.harness.run_steps(30);
    pad.settle();
    visible(&pad, "Cut", "A  Select    B  Close");
    assert!(pad.path("note.txt").exists());
}

#[test]
fn sidebar_follows_selection_after_resizing_at_200_percent_and_allows_mouse_scrolling() {
    let mut pad = Pad::new(|home| {
        folders(home);
        let config = home.join(".config/filepad");
        fs::create_dir_all(&config).unwrap();
        fs::write(
            config.join("settings.toml"),
            "show_hidden = false\n[displays]\n'Unknown display-1280x800' = 200\n",
        )
        .unwrap();
    });
    pad.go_to_sidebar_row(1);
    pad.harness.run_steps(30);
    pad.settle();
    let visible = |pad: &Pad| {
        pad.harness
            .ctx
            .content_rect()
            .contains_rect(pad.harness.get_by_label("Exit").rect())
    };
    assert!(visible(&pad));
    pad.harness.set_size(egui::vec2(320.0, 200.0));
    pad.harness.run_steps(30);
    pad.settle();
    assert!(visible(&pad), "resizing hid the selected Exit row");
    assert_eq!(pad.app().focus, Focus::Sidebar);
    assert_eq!(
        pad.app().sidebar_row(pad.app().sidebar_sel),
        crate::app::sidebar::SidebarRow::Exit
    );
    pad.harness.get_by_label("Exit").hover();
    pad.harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, 800.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: egui::Modifiers::NONE,
    });
    pad.harness.run_steps(30);
    pad.settle();
    assert!(
        !visible(&pad),
        "mouse scrolling was pulled back to the selection"
    );
    pad.presses(&[Up, Down]);
    pad.harness.run_steps(30);
    pad.settle();
    assert!(
        visible(&pad),
        "controller navigation did not restore the selection"
    );
    pad.harness.set_size(egui::vec2(640.0, 400.0));
    pad.harness.run_steps(30);
    pad.settle();
    assert!(
        visible(&pad),
        "enlarging the window hid the selected Exit row"
    );
}

struct WindowEngine {
    events: Vec<crate::embedded::player::engine::Event>,
}

impl crate::embedded::player::engine::Engine for WindowEngine {
    fn run(&mut self, _: crate::embedded::player::engine::Command) -> Result<(), String> {
        Ok(())
    }
    fn tracks(
        &self,
        _: crate::embedded::player::engine::TrackKind,
    ) -> Vec<crate::embedded::player::engine::Track> {
        Vec::new()
    }

    fn state(&self) -> crate::embedded::player::engine::State {
        crate::embedded::player::engine::State::default()
    }

    fn poll_event(&mut self) -> Option<crate::embedded::player::engine::Event> {
        self.events.pop()
    }

    fn render(&mut self, _: crate::embedded::player::engine::Target) -> Result<(), String> {
        Ok(())
    }
}

fn window_commands(pad: &Pad) -> &[egui::ViewportCommand] {
    &pad.harness.output().viewport_output[&egui::ViewportId::ROOT].commands
}

#[test]
fn the_explorer_leaves_window_state_to_the_compositor() {
    let mut pad = Pad::new(folders);
    for fullscreen in [true, false, true] {
        let viewport = pad
            .harness
            .input_mut()
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap();
        viewport.fullscreen = Some(fullscreen);
        viewport.maximized = Some(true);
        pad.harness.step();
        assert!(!window_commands(&pad).iter().any(|cmd| matches!(
            cmd,
            egui::ViewportCommand::Fullscreen(_) | egui::ViewportCommand::Maximized(_)
        )));
    }
}

#[test]
fn playback_failure_also_leaves_fullscreen() {
    let mut pad = Pad::new(|home| fs::write(home.join("clip.mp4"), []).unwrap());
    let player = crate::embedded::player::Player::with_engine(
        Box::new(WindowEngine {
            events: vec![crate::embedded::player::engine::Event::Failed(
                "decoder failed".to_owned(),
            )],
        }),
        &pad.path("clip.mp4"),
        "clip.mp4".to_owned(),
    );
    pad.harness
        .state_mut()
        .open_app(EmbeddedApp::Player(player));
    pad.harness
        .input_mut()
        .viewports
        .get_mut(&egui::ViewportId::ROOT)
        .unwrap()
        .fullscreen = Some(true);
    pad.harness.step();
    assert!(pad.app().app().is_none());
    assert_eq!(pad.selected_name(), "clip.mp4");
    assert!(pad.notice().unwrap().contains("decoder failed"));
    assert!(window_commands(&pad).contains(&egui::ViewportCommand::Fullscreen(false)));
}

fn same_input_time(pad: &mut Pad) {
    let time = pad.harness.ctx.input(|i| i.time);
    pad.harness.input_mut().time = Some(time);
}

fn send(pad: &mut Pad, button: PadButton, pressed: bool) {
    pad.buttons.send(PadEvent { button, pressed }).unwrap();
    pad.harness.step();
}

#[test]
fn the_player_controls_enter_fullscreen_and_b_leaves_it_back_to_the_video_in_the_explorer() {
    let mut pad = Pad::new(|home| fs::write(home.join("clip.mp4"), []).unwrap());
    let player = crate::embedded::player::Player::with_engine(
        Box::new(WindowEngine { events: Vec::new() }),
        &pad.path("clip.mp4"),
        "clip.mp4".into(),
    );
    pad.harness
        .state_mut()
        .open_app(EmbeddedApp::Player(player));
    pad.harness.step();
    pad.presses(&[Right, Right, Right]);
    send(&mut pad, A, true);
    assert!(window_commands(&pad).contains(&egui::ViewportCommand::Fullscreen(true)));
    send(&mut pad, A, false);
    let viewport = pad
        .harness
        .input_mut()
        .viewports
        .get_mut(&egui::ViewportId::ROOT)
        .unwrap();
    viewport.fullscreen = Some(true);
    viewport.maximized = Some(true);
    pad.harness.step();
    send(&mut pad, B, true);
    assert!(pad.app().app().is_some());
    assert!(!window_commands(&pad).contains(&egui::ViewportCommand::Fullscreen(false)));
    send(&mut pad, B, false);
    send(&mut pad, B, true);
    assert!(pad.app().app().is_none());
    assert_eq!(pad.selected_name(), "clip.mp4");
    assert!(window_commands(&pad).contains(&egui::ViewportCommand::Fullscreen(false)));
    assert!(
        !window_commands(&pad)
            .iter()
            .any(|cmd| matches!(cmd, egui::ViewportCommand::Maximized(_)))
    );
}

#[test]
fn a_on_a_file_opens_the_same_menu_as_start() {
    let mut pad = Pad::new(one_file("notes.txt"));
    pad.press(A);
    let targets = pad.item_menu().unwrap().targets.clone();
    assert_eq!(targets, [pad.path("notes.txt")]);
    assert!(pad.app().app().is_none());
    pad.press(B);
    pad.press(Start);
    assert_eq!(pad.item_menu().unwrap().targets, targets);
    pad.press(B);
    pad.harness.get_by_label("notes.txt").click();
    pad.harness.run_steps(3);
    pad.settle();
    assert!(pad.item_popup().is_none());
}

#[test]
fn incomplete_menu_rows_align_left_and_navigation_follows_the_visible_columns() {
    let mut pad = Pad::new(one_file("notes.txt"));
    pad.press(A);
    pad.harness.run_steps(5);
    pad.settle();
    let labels = pad.item_popup().unwrap().labels();
    let popup_left = pad.harness.get_by_label(labels[0]).rect().left() - 1.0;
    let rect = |pad: &Pad, label: &str| {
        pad.harness
            .get_all_by_label(label)
            .map(|node| node.rect())
            .find(|rect| rect.left() >= popup_left)
            .unwrap()
    };
    let first = rect(&pad, labels[0]);
    let cols = labels
        .iter()
        .take_while(|l| (rect(&pad, l).top() - first.top()).abs() < 1.0)
        .count();
    assert!(
        cols >= 3 && !labels.len().is_multiple_of(cols),
        "{cols} columns"
    );
    let last_row = rect(&pad, labels[labels.len() / cols * cols]);
    assert!((last_row.left() - first.left()).abs() < 1.0);
    pad.pick("Copy");
    pad.press(Down);
    let below = pad.item_popup().unwrap().selected_label();
    assert!((rect(&pad, below).left() - rect(&pad, "Copy").left()).abs() < 1.0);
    assert!(rect(&pad, below).top() > rect(&pad, "Copy").top());
    pad.press(Up);
    assert_eq!(pad.item_popup().unwrap().selected_label(), "Copy");
}

#[rstest]
#[case::at_100_percent(100, 4)]
#[case::at_120_percent(120, 5)]
fn the_item_popup_adds_columns_instead_of_scrolling(#[case] zoom: u16, #[case] cols: usize) {
    let mut pad = Pad::new(move |home| {
        fs::write(home.join("notes.txt"), "hello").unwrap();
        let config = home.join(".config/filepad");
        fs::create_dir_all(&config).unwrap();
        fs::write(
            config.join("settings.toml"),
            format!("show_hidden = false\n[displays]\n'Unknown display-1280x800' = {zoom}\n"),
        )
        .unwrap();
    });
    assert_eq!(pad.app().scale.percent(), zoom);
    assert_eq!(pad.selected_name(), "notes.txt");
    pad.press(A);
    pad.harness.run_steps(5);
    pad.settle();
    let screen = pad.harness.ctx.content_rect();
    let hint = pad.harness.get_by_label("A  Select    B  Close").rect();
    assert!(screen.contains_rect(hint));
    for label in pad.item_popup().unwrap().labels() {
        let nodes: Vec<_> = pad.harness.query_all_by_label(label).collect();
        assert!(!nodes.is_empty(), "{label} isn't drawn");
        for node in nodes {
            let tile = node.rect();
            assert!(
                screen.contains_rect(tile),
                "{label} is off screen: {tile:?}"
            );
            assert!(
                tile.bottom() <= hint.top(),
                "{label} {tile:?} reaches the hint {hint:?}"
            );
        }
    }
    let labels = pad.item_popup().unwrap().labels();
    let top = |label: &str| {
        pad.harness
            .query_all_by_label(label)
            .last()
            .unwrap()
            .rect()
            .top()
    };
    let first_row = labels
        .iter()
        .take_while(|l| (top(l) - top(labels[0])).abs() < 1.0);
    assert_eq!(first_row.count(), cols);
}

fn name_text(pad: &Pad) -> String {
    match pad.app().app() {
        Some(EmbeddedApp::Name(name)) => name.text.clone(),
        _ => panic!("the Name app isn't open"),
    }
}

#[test]
fn the_keyboard_is_shown_by_default_and_types_into_the_name() {
    let mut pad = Pad::new(folders);
    pad.presses(&[Up, Right, A]);
    assert!(pad.app().keyboard_shown());
    pad.press(A);
    assert_eq!(name_text(&pad), "g.txt");
    pad.presses(&[Right, A]);
    assert_eq!(name_text(&pad), "gh.txt");
}

#[test]
fn b_hides_the_keyboard_first_and_start_brings_it_back() {
    let mut pad = Pad::new(folders);
    pad.presses(&[Up, Right, A]);
    pad.press(B);
    assert!(matches!(pad.app().app(), Some(EmbeddedApp::Name(_))));
    assert!(!pad.app().keyboard_shown());
    let saved = fs::read_to_string(pad.path(".config/filepad/settings.toml")).unwrap();
    assert!(saved.contains("keyboard_visible = false"));
    pad.press(Start);
    assert!(pad.app().keyboard_shown());
    pad.presses(&[B, B]);
    assert!(pad.app().app().is_none());
}

#[test]
fn b_while_a_is_held_on_a_key_only_hides_the_keyboard() {
    let mut pad = Pad::new(folders);
    pad.presses(&[Up, Right, A]);
    let held = Instant::now()
        .checked_sub(Duration::from_millis(500))
        .unwrap();
    pad.harness.state_mut().input.pad(A, true, held);
    pad.harness.step();
    assert!(name_text(&pad).starts_with('g'));
    std::thread::sleep(Duration::from_millis(150));
    send(&mut pad, B, true);
    assert!(!pad.app().keyboard_shown());
    assert!(name_text(&pad).starts_with('g'));
    let created: Vec<_> = fs::read_dir(pad.path(""))
        .unwrap()
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.starts_with('g'))
        .collect();
    assert!(created.is_empty(), "{created:?}");
}

#[test]
fn the_keyboard_preference_carries_to_the_next_app() {
    let mut pad = Pad::new(folders);
    pad.presses(&[Up, Right, A, Start]);
    assert!(!pad.app().keyboard_shown());
    pad.press(B);
    assert!(pad.app().app().is_none());
    pad.press(A);
    assert!(matches!(pad.app().app(), Some(EmbeddedApp::Name(_))));
    assert!(!pad.app().keyboard_shown());
}

#[test]
fn sticky_shift_types_capitals_until_turned_off() {
    let mut pad = Pad::new(folders);
    pad.presses(&[Up, Right, A]);
    pad.presses(&[Down, Left, Left, Left, Left, Left, A]);
    pad.presses(&[Up, Right, Right, Right, Right, Right, A, A]);
    assert_eq!(name_text(&pad), "GG.txt");
    pad.presses(&[Down, Left, Left, Left, Left, Left, A]);
    pad.presses(&[Up, Right, Right, Right, Right, Right, A]);
    assert_eq!(name_text(&pad), "GGg.txt");
}

#[test]
fn select_all_cut_and_paste_through_the_meta_row() {
    let mut pad = Pad::new(folders);
    pad.presses(&[Up, Right, A]);
    pad.presses(&[Up, Up, Up, Up, Left, Left, A]);
    pad.presses(&[Right, A]);
    assert_eq!(name_text(&pad), "");
    pad.presses(&[Right, Right, Right, Right, A]);
    assert_eq!(name_text(&pad), "New file.txt");
}

#[test]
fn pasting_into_a_name_drops_line_breaks() {
    let mut pad = Pad::new(folders);
    pad.presses(&[Up, Right, A]);
    pad.harness
        .state_mut()
        .clipboard
        .set_text("two\nlines\r\n".to_owned());
    pad.presses(&[Up, Up, Up, Up, Right, Right, Right, A]);
    assert_eq!(name_text(&pad), "twolines.txt");
}

#[test]
fn shift_and_the_arrow_keys_select_text() {
    let mut pad = Pad::new(folders);
    pad.presses(&[Up, Right, A, A]);
    assert_eq!(name_text(&pad), "g.txt");
    pad.presses(&[Down, Left, Left, Left, Left, Left, A]);
    pad.presses(&[Down, Right, Right, Right, Right, Right, A]);
    let ctx = pad.harness.ctx.clone();
    assert!(pad.app().has_text_selection(&ctx));
    pad.presses(&[Up, Up, Up, Up, A]);
    assert_eq!(name_text(&pad), ".txt");
}

#[test]
fn a_file_made_outside_filepad_appears_and_the_selection_stays() {
    let mut pad = Pad::new(folders);
    pad.press(Right);
    assert_eq!(pad.selected_name(), "beta");
    fs::write(pad.path("aardvark.txt"), "made elsewhere").unwrap();
    pad.until("the folder to refresh", |app| {
        app.browser
            .entries()
            .iter()
            .any(|e| e.name == "aardvark.txt")
    });
    assert_eq!(pad.selected_name(), "beta");
}

#[test]
fn settings_ignore_start_and_folder_changes() {
    let mut pad = Pad::new(folders);
    pad.go_to_sidebar_row(0);
    pad.press(A);
    pad.press(Start);
    assert!(pad.item_popup().is_none());
    fs::write(pad.path("new.txt"), "").unwrap();
    pad.harness.state_mut().reload();
    pad.settle();
    assert!(matches!(
        pad.app().browser.view(),
        View::Settings(Page::Main)
    ));
    assert!(pad.app().browser.entries().is_empty());
    assert!(pad.app().browser.pending().is_none());
    assert_eq!(pad.app().tile_count(), 6);
}

#[test]
fn zoom_greys_out_at_its_limits() {
    let mut pad = Pad::new(folders);
    pad.go_to_sidebar_row(0);
    pad.press(A);
    pad.presses(&[A; 12]);
    assert_eq!(pad.app().scale.percent(), 200);
    assert!(
        !pad.app()
            .action_option(Action::Zoom(crate::ui::scale::ZoomAction::In))
            .2
    );
    assert!(
        pad.app()
            .action_option(Action::Zoom(crate::ui::scale::ZoomAction::Out))
            .2
    );
}

fn slow_listing(dir: &Path) -> std::io::Result<Vec<crate::files::entries::Entry>> {
    std::thread::sleep(Duration::from_millis(500));
    crate::files::entries::load_dir(dir)
}

#[test]
fn a_slow_folder_keeps_the_old_one_then_shows_a_spinner_in_both_bars_together() {
    let mut pad = Pad::new(folders);
    let ctx = pad.harness.ctx.clone();
    pad.harness.state_mut().lister = crate::files::listing::Lister::spawn_with(ctx, slow_listing);
    let alpha = pad.path("alpha");
    for pressed in [true, false] {
        pad.buttons.send(PadEvent { button: A, pressed }).unwrap();
        pad.harness.run_steps(2);
    }
    assert_eq!(pad.app().shown_path(), pad.home.path());
    assert!(pad.harness.query_by_label("beta").is_some());
    assert_eq!(pad.app().browser.cwd(), pad.home.path());

    std::thread::sleep(Duration::from_millis(200));
    pad.harness.run_steps(2);
    assert_eq!(pad.app().shown_path(), alpha);
    assert_eq!(pad.app().highlighted().0, "Loading…");
    assert!(pad.harness.query_by_label("beta").is_none());

    pad.settle();
    assert_eq!(pad.app().browser.cwd(), alpha);
    assert!(pad.harness.query_by_label("note.txt").is_some());
    assert_eq!(pad.app().shown_path(), alpha);
}

#[test]
fn presses_queued_while_a_folder_opens_never_reach_the_folder_left_behind() {
    let mut pad = Pad::new(|home| {
        folders(home);
        fs::write(home.join("beta/note.txt"), "beta's own\n").unwrap();
    });
    pad.presses(&[A, Start, Right, A]);
    assert!(pad.app().staged.is_some());
    pad.presses(&[B, Right]);
    assert_eq!(pad.selected_name(), "beta");
    let ctx = pad.harness.ctx.clone();
    pad.harness.state_mut().lister = crate::files::listing::Lister::spawn_with(ctx, slow_listing);
    for button in [A, Up, Right, Right, Right, A] {
        for pressed in [true, false] {
            pad.buttons.send(PadEvent { button, pressed }).unwrap();
        }
    }
    pad.harness.step();
    assert!(!pad.stage_popup_open());
    pad.settle();
    assert_eq!(pad.app().browser.cwd(), pad.path("beta"));
    assert!(!pad.stage_popup_open());
    pad.press(A);
    std::thread::sleep(Duration::from_millis(300));
    pad.harness.run_steps(4);
    assert_eq!(
        fs::read_to_string(pad.path("beta/note.txt")).unwrap(),
        "beta's own\n"
    );
}

#[test]
fn a_click_on_the_folder_left_behind_does_nothing_while_another_opens() {
    let mut pad = Pad::new(folders);
    let ctx = pad.harness.ctx.clone();
    pad.harness.state_mut().lister = crate::files::listing::Lister::spawn_with(ctx, slow_listing);
    pad.harness
        .state_mut()
        .open(pad.home.path().join("beta"), None);
    pad.harness.step();
    pad.harness.get_by_label("alpha").click();
    pad.harness.run_steps(2);
    pad.settle();
    assert_eq!(pad.app().browser.cwd(), pad.path("beta"));
}

#[test]
fn a_click_pressed_in_one_folder_and_released_in_the_next_does_nothing() {
    let mut pad = Pad::at_60_fps(|home| {
        folders(home);
        fs::write(home.join("beta/note.txt"), "original").unwrap();
    });
    pad.presses(&[A, Start, Right, A]);
    pad.presses(&[B, Right]);
    assert_eq!(pad.selected_name(), "beta");
    let at = pad.harness.get_by_label("Paste…").rect().center();
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::default(),
    };
    pad.harness
        .input_mut()
        .events
        .push(egui::Event::PointerMoved(at));
    pad.harness.input_mut().events.push(button(true));
    pad.harness.step();
    pad.press(A);
    assert_eq!(pad.app().browser.cwd(), pad.path("beta"));
    assert!(!pad.stage_popup_open());
    pad.harness.input_mut().events.push(button(false));
    pad.harness.step();
    assert!(!pad.stage_popup_open());
    pad.harness.run_steps(30);
    pad.harness.get_by_label("Paste…").click();
    pad.harness.run_steps(2);
    assert!(pad.stage_popup_open());
}

#[rstest]
#[case::before_the_spinner(0)]
#[case::with_the_spinner(200)]
fn back_while_a_folder_loads_goes_up_from_the_folder_being_loaded(#[case] wait: u64) {
    let mut pad = Pad::new(folders);
    pad.press(A);
    assert_eq!(pad.app().browser.cwd(), pad.path("alpha"));
    let ctx = pad.harness.ctx.clone();
    pad.harness.state_mut().lister = crate::files::listing::Lister::spawn_with(ctx, slow_listing);
    pad.harness
        .state_mut()
        .open(pad.home.path().join("beta"), None);
    std::thread::sleep(Duration::from_millis(wait));
    pad.harness.run_steps(2);
    assert!(pad.app().opening());
    pad.press(B);
    assert_eq!(pad.app().browser.cwd(), pad.home.path());
    assert_eq!(pad.selected_name(), "beta");
}

#[derive(Clone, Copy, Debug)]
enum Before {
    Nothing,
    Opening,
    Refreshing,
    Selecting,
    Popup,
    Mover,
}

#[derive(Clone, Copy, Debug)]
enum Gesture {
    Press,
    Click,
    Start,
    RightClick,
}

fn click_at(pad: &mut Pad, at: egui::Pos2, button: egui::PointerButton) {
    let event = |pressed| egui::Event::PointerButton {
        pos: at,
        button,
        pressed,
        modifiers: egui::Modifiers::default(),
    };
    pad.harness
        .input_mut()
        .events
        .push(egui::Event::PointerMoved(at));
    pad.harness.step();
    pad.harness.input_mut().events.push(event(true));
    pad.harness.step();
    pad.harness.input_mut().events.push(event(false));
    pad.harness.step();
}

fn on_alpha(before: Before, gesture: Gesture) -> (Pad, mpsc::Sender<()>) {
    let mut pad = Pad::new(|home| {
        folders(home);
        let made = std::process::Command::new("mkfifo")
            .arg(home.join("slow.tar"))
            .status()
            .unwrap();
        assert!(made.success());
    });
    assert_eq!(pad.selected_name(), "alpha");
    let at = pad.harness.get_by_label("alpha").rect().center();
    let (release, gate) = mpsc::channel::<()>();
    let gate = std::sync::Mutex::new(gate);
    let slow = match before {
        Before::Opening => Some(pad.path("beta")),
        Before::Refreshing => Some(pad.home.path().to_path_buf()),
        _ => None,
    };
    let ctx = pad.harness.ctx.clone();
    pad.harness.state_mut().lister = crate::files::listing::Lister::spawn_with(ctx, move |dir| {
        if slow.as_deref() == Some(dir) {
            let _ = gate.lock().unwrap().recv();
        }
        crate::files::entries::load_dir(dir)
    });
    let state = pad.harness.state_mut();
    match before {
        Before::Nothing => {}
        Before::Opening => state.open(pad.home.path().join("beta"), None),
        Before::Refreshing => state.reload(),
        Before::Selecting => state.select_mode = true,
        Before::Popup => state.open_popup(),
        Before::Mover => state.start(crate::files::operation::Operation::Extract {
            archives: vec![pad.home.path().join("slow.tar")],
            into: pad.home.path().to_path_buf(),
            conflict: crate::files::ops::Conflict::Fail,
        }),
    }
    pad.harness.step();
    match gesture {
        Gesture::Press | Gesture::Start => {
            let button = if let Gesture::Press = gesture {
                A
            } else {
                Start
            };
            send(&mut pad, button, true);
            send(&mut pad, button, false);
        }
        Gesture::Click => click_at(&mut pad, at, egui::PointerButton::Primary),
        Gesture::RightClick => click_at(&mut pad, at, egui::PointerButton::Secondary),
    }
    (pad, release)
}

fn let_go(pad: &mut Pad, before: Before, release: mpsc::Sender<()>) {
    drop(release);
    if let Before::Mover = before {
        drop(
            fs::OpenOptions::new()
                .write(true)
                .open(pad.path("slow.tar")),
        );
    }
    pad.settle();
    if let Before::Opening = before {
        assert_eq!(pad.app().browser.cwd(), pad.path("beta"));
    }
}

#[rstest]
#[case::idle_press(Before::Nothing, Gesture::Press, true)]
#[case::idle_click(Before::Nothing, Gesture::Click, true)]
#[case::opening_press(Before::Opening, Gesture::Press, false)]
#[case::opening_click(Before::Opening, Gesture::Click, false)]
#[case::refreshing_press(Before::Refreshing, Gesture::Press, true)]
#[case::refreshing_click(Before::Refreshing, Gesture::Click, true)]
#[case::selecting_press(Before::Selecting, Gesture::Press, false)]
#[case::selecting_click(Before::Selecting, Gesture::Click, false)]
#[case::popup_press(Before::Popup, Gesture::Press, false)]
#[case::popup_click(Before::Popup, Gesture::Click, false)]
#[case::mover_press(Before::Mover, Gesture::Press, false)]
#[case::mover_click(Before::Mover, Gesture::Click, false)]
fn a_press_and_a_click_on_a_folder_open_it_in_the_same_states(
    #[case] before: Before,
    #[case] gesture: Gesture,
    #[case] opens: bool,
) {
    let (mut pad, release) = on_alpha(before, gesture);
    let ticked = pad.app().selected.contains(&pad.path("alpha"));
    assert_eq!(ticked, matches!(before, Before::Selecting));
    let_go(&mut pad, before, release);
    assert_eq!(pad.app().browser.cwd() == pad.path("alpha"), opens);
}

#[rstest]
#[case::idle_start(Before::Nothing, Gesture::Start, true)]
#[case::idle_right_click(Before::Nothing, Gesture::RightClick, true)]
#[case::opening_start(Before::Opening, Gesture::Start, false)]
#[case::opening_right_click(Before::Opening, Gesture::RightClick, false)]
#[case::refreshing_start(Before::Refreshing, Gesture::Start, true)]
#[case::refreshing_right_click(Before::Refreshing, Gesture::RightClick, true)]
#[case::selecting_start(Before::Selecting, Gesture::Start, true)]
#[case::selecting_right_click(Before::Selecting, Gesture::RightClick, true)]
#[case::mover_start(Before::Mover, Gesture::Start, false)]
#[case::mover_right_click(Before::Mover, Gesture::RightClick, false)]
fn start_and_a_right_click_on_a_folder_open_its_popup_in_the_same_states(
    #[case] before: Before,
    #[case] gesture: Gesture,
    #[case] opens: bool,
) {
    let (mut pad, release) = on_alpha(before, gesture);
    let popup = match &pad.app().screen {
        Screen::Browser(Overlay::Item(menu)) => Some(menu.targets.clone()),
        _ => None,
    };
    assert_eq!(popup.is_some(), opens);
    if let Some(targets) = popup {
        assert_eq!(targets, [pad.path("alpha")]);
    }
    assert!(pad.app().selected.is_empty());
    let_go(&mut pad, before, release);
    assert_ne!(pad.app().browser.cwd(), pad.path("alpha"));
}

#[test]
fn moving_to_the_sidebar_while_a_folder_loads_keeps_the_sidebar() {
    let mut pad = Pad::new(folders);
    let ctx = pad.harness.ctx.clone();
    pad.harness.state_mut().lister = crate::files::listing::Lister::spawn_with(ctx, slow_listing);
    pad.harness
        .state_mut()
        .open(pad.home.path().join("beta"), None);
    std::thread::sleep(Duration::from_millis(200));
    pad.harness.run_steps(2);
    assert!(pad.app().loading().is_some());
    pad.press(Left);
    assert_eq!(pad.app().browser.cwd(), pad.path("beta"));
    assert_eq!(pad.app().focus, Focus::Sidebar);
}

#[test]
fn the_old_folder_vanishing_doesnt_cancel_a_navigation_in_flight() {
    let mut pad = Pad::new(folders);
    pad.press(A);
    assert_eq!(pad.app().browser.cwd(), pad.path("alpha"));
    let ctx = pad.harness.ctx.clone();
    pad.harness.state_mut().lister = crate::files::listing::Lister::spawn_with(ctx, slow_listing);
    pad.harness
        .state_mut()
        .open(pad.home.path().join("beta"), None);
    fs::remove_dir_all(pad.path("alpha")).unwrap();
    pad.harness.state_mut().reload();
    pad.settle();
    assert_eq!(pad.app().browser.cwd(), pad.path("beta"));
}

fn fake_steam(home: &Path) -> crate::platform::steam_client::Steam {
    use std::os::unix::fs::PermissionsExt;
    let fake = home.join(".fake-steam");
    fs::write(
        &fake,
        format!(
            "#!/bin/sh\nprintf '%s' \"$*\" > '{}'\n",
            home.join(".steam-url").display()
        ),
    )
    .unwrap();
    fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();
    crate::platform::steam_client::Steam::Native(fake)
}

#[test]
fn make_executable_then_add_to_steam_for_a_downloaded_appimage() {
    let mut pad = Pad::new(|home| {
        fs::write(home.join("Game.AppImage"), b"\x7fELF\x02\x01\x01").unwrap();
        fs::write(home.join("notes.txt"), "hello").unwrap();
    });
    let steam = fake_steam(pad.home.path());
    pad.harness.state_mut().steam = Some(steam);
    assert_eq!(pad.selected_name(), "Game.AppImage");

    pad.press(Start);
    pad.harness.run_steps(3);
    let enabled = pad.item_popup().unwrap().enabled_labels();
    assert!(enabled.contains(&"Make executable"));
    assert!(!enabled.contains(&"Add to Steam"));
    pad.pick("Make executable");
    pad.press(A);
    assert_eq!(
        pad.notice().as_deref(),
        Some("Made Game.AppImage executable")
    );
    assert!(crate::files::ops::is_executable(&pad.path("Game.AppImage")));

    pad.press(Start);
    pad.harness.run_steps(3);
    assert!(
        !pad.item_popup()
            .unwrap()
            .enabled_labels()
            .contains(&"Make executable")
    );
    assert_eq!(pad.item_popup().unwrap().selected_label(), "Run");
    pad.pick("Add to Steam");
    pad.press(A);
    assert_eq!(
        pad.notice().as_deref(),
        Some("Asked Steam to add Game.AppImage")
    );
    let url = pad.path(".steam-url");
    pad.until("the fake steam to run", |_| {
        fs::read_to_string(&url).is_ok_and(|text| !text.is_empty())
    });
    assert!(
        fs::read_to_string(&url)
            .unwrap()
            .starts_with("steam://addnonsteamgame/%2F")
    );

    pad.press(Right);
    pad.press(Start);
    pad.harness.run_steps(3);
    assert_eq!(pad.selected_name(), "notes.txt");
    let enabled = pad.item_popup().unwrap().enabled_labels();
    assert!(!enabled.contains(&"Make executable"));
    assert!(!enabled.contains(&"Add to Steam"));
}

#[test]
fn without_steam_add_to_steam_is_never_offered() {
    let mut pad = Pad::new(|home| {
        use std::os::unix::fs::PermissionsExt;
        let game = home.join("run.sh");
        fs::write(&game, "#!/bin/sh\n").unwrap();
        fs::set_permissions(&game, fs::Permissions::from_mode(0o755)).unwrap();
    });
    pad.harness.state_mut().steam = None;
    pad.press(Start);
    pad.harness.run_steps(3);
    let enabled = pad.item_popup().unwrap().enabled_labels();
    assert!(!enabled.contains(&"Add to Steam"));
    assert!(!enabled.contains(&"Make executable"));
}

#[test]
fn the_top_bar_says_when_a_runnable_file_is_already_executable() {
    use std::os::unix::fs::PermissionsExt;
    let mut pad = Pad::new(|home| {
        for (name, contents, mode) in [
            ("ready.sh", &b"#!/bin/sh\n"[..], 0o755),
            ("fresh.sh", &b"#!/bin/sh\n"[..], 0o644),
            ("photo.png", &b"\x89PNG\r\n"[..], 0o755),
            ("oddly.png", &b"#!/bin/sh\n"[..], 0o755),
            ("others.sh", &b"#!/bin/sh\n"[..], 0o645),
        ] {
            fs::write(home.join(name), contents).unwrap();
            fs::set_permissions(home.join(name), fs::Permissions::from_mode(mode)).unwrap();
        }
    });
    let detail = |pad: &Pad, name: &str| {
        let app = pad.app();
        let entry = app
            .browser
            .entries()
            .iter()
            .find(|e| e.name == name)
            .unwrap();
        app.detail(entry)
    };
    assert_eq!(detail(&pad, "ready.sh"), "10 B · executable");
    assert_eq!(detail(&pad, "fresh.sh"), "10 B");
    assert_eq!(detail(&pad, "photo.png"), "6 B");
    assert_eq!(detail(&pad, "oddly.png"), "10 B");
    assert_eq!(detail(&pad, "others.sh"), "10 B");

    fs::set_permissions(pad.path("fresh.sh"), fs::Permissions::from_mode(0o755)).unwrap();
    pad.harness.state_mut().reload();
    pad.settle();
    assert_eq!(detail(&pad, "fresh.sh"), "10 B · executable");
}

#[test]
fn settings_and_its_updates_file_carry_a_dot_when_a_release_is_out() {
    let mut pad = Pad::new(folders);
    assert!((0..pad.app().sidebar_rows()).all(|row| !pad.app().sidebar_dot(row)));
    pad.harness.state_mut().update = newer("9.9.9");
    pad.settle();
    let dotted: Vec<usize> = (0..pad.app().sidebar_rows())
        .filter(|&row| pad.app().sidebar_dot(row))
        .collect();
    assert_eq!(dotted, [0]);
    pad.go_to_sidebar_row(0);
    assert!(pad.app().highlighted().1.contains("9.9.9 is out"));
    pad.press(A);
    assert!(matches!(
        pad.app().browser.view(),
        View::Settings(Page::Main)
    ));
    pad.go_to_action(Action::Updates);
    assert!(pad.harness.query_by_label("Updates").is_some());
    assert!(pad.app().action_dot(Action::Updates));
    assert_eq!(pad.app().highlighted().0, "Filepad 9.9.9 is out");
    pad.press(A);
    let Some(EmbeddedApp::Updater(updater)) = pad.app().app() else {
        panic!("Updates didn't open the updater");
    };
    assert_eq!(updater.title(), "Updates · Filepad 9.9.9");
    assert!(updater.target.is_none());
    assert_eq!(updater.controls(), [Control::SkipVersion, Control::Close]);
    pad.press(B);
    assert!(pad.app().app().is_none());
}

fn newer(version: &str) -> crate::update::Update {
    crate::update::Update::with(crate::update::Checked::Newer(crate::update::Release {
        version: version.to_owned(),
        ..crate::update::Release::default()
    }))
}

#[test]
fn skip_this_version_hides_the_dot_until_a_newer_release() {
    let mut pad = Pad::new(folders);
    pad.harness.state_mut().update = newer("9.9.9");
    pad.go_to_sidebar_row(0);
    pad.press(A);
    pad.go_to_action(Action::Updates);
    pad.press(A);
    pad.press(A);
    assert_eq!(pad.app().settings.ignore_until(), Some("9.9.9"));
    assert!(!pad.app().update_dot());
    let Some(EmbeddedApp::Updater(updater)) = pad.app().app() else {
        panic!("the updater closed");
    };
    assert_eq!(updater.controls(), [Control::Unskip, Control::Close]);
    pad.press(B);
    assert!(!pad.app().action_dot(Action::Updates));
    assert!(pad.app().highlighted().1.contains("You skipped 9.9.9"));

    pad.harness.state_mut().update = newer("9.9.10");
    pad.settle();
    assert!(pad.app().action_dot(Action::Updates));
    pad.harness.state_mut().update = newer("9.9.9");
    pad.settle();
    pad.press(A);
    pad.press(A);
    assert_eq!(pad.app().settings.ignore_until(), None);
    assert!(pad.app().update_dot());
}

#[test]
fn an_installed_update_offers_a_restart_and_keeps_the_dot() {
    let mut pad = Pad::new(folders);
    let (inhibit, held) = crate::platform::inhibit::Inhibitor::recording();
    pad.harness.state_mut().inhibit = Some(inhibit);
    pad.harness.state_mut().update =
        crate::update::Update::with(crate::update::Checked::Newer(crate::update::Release {
            version: "9.9.9".to_owned(),
            highlights: vec!["Faster".to_owned()],
            ..crate::update::Release::default()
        }));
    pad.harness
        .state_mut()
        .settings
        .set_ignore_until(Some("9.9.9".to_owned()))
        .unwrap();
    pad.go_to_sidebar_row(0);
    pad.press(A);
    pad.go_to_action(Action::Updates);
    pad.press(A);
    let ctx = pad.harness.ctx.clone();
    let Some(EmbeddedApp::Updater(updater)) = pad.harness.state_mut().app_mut() else {
        panic!("Updates didn't open the updater");
    };
    updater.phase = Phase::Updating {
        job: Job::spawn(
            "test-update",
            wake(&ctx),
            |_, _| Ok(()),
            || Err(crate::update::install::Error::Crashed),
        ),
        bytes: (0, 0),
        stopping: false,
    };
    std::thread::sleep(Duration::from_millis(200));
    pad.until("the update to finish", |app| {
        matches!(app.app(), Some(EmbeddedApp::Updater(u)) if matches!(u.phase, Phase::Installed))
    });
    assert_eq!(held.try_iter().collect::<Vec<_>>(), [false; 0]);
    assert_eq!(pad.app().settings.ignore_until(), None);
    let Some(EmbeddedApp::Updater(updater)) = pad.app().app() else {
        panic!("the updater closed");
    };
    assert_eq!(updater.controls(), [Control::Restart, Control::Later]);
    pad.press(B);
    assert!(pad.app().update_dot());
    assert!(
        pad.app()
            .settings_update_detail()
            .unwrap()
            .contains("9.9.9 is installed")
    );
    pad.press(A);
    let Some(EmbeddedApp::Updater(updater)) = pad.app().app() else {
        panic!("Updates didn't reopen the updater");
    };
    assert!(matches!(updater.phase, Phase::Installed));
    assert_eq!(updater.release.highlights, ["Faster"]);
}

#[test]
fn updates_says_whether_it_checked_when_nothing_newer_is_shown() {
    use crate::update::{Checked, Update};
    for (update, said) in [
        (Update::default(), "Still checking for a newer release"),
        (Update::with(Checked::Latest), "This is the latest version"),
        (
            Update::with(Checked::Failed),
            "Couldn't check for a newer release",
        ),
    ] {
        let mut pad = Pad::new(folders);
        pad.harness.state_mut().update = update;
        pad.go_to_sidebar_row(0);
        assert!(!pad.app().sidebar_dot(pad.app().sidebar_sel));
        pad.press(A);
        pad.go_to_action(Action::Updates);
        assert!(!pad.app().action_dot(Action::Updates));
        assert!(pad.app().highlighted().1.ends_with(said), "{said}");
        pad.press(A);
        let notice = pad.notice().unwrap_or_default();
        assert!(notice.starts_with(said), "{notice}");
        assert!(
            notice.contains("github.com/ryanhossain9797/filepad/releases"),
            "{notice}"
        );
    }
}

#[test]
fn diagnostics_is_a_folder_in_settings_with_the_log_and_back() {
    let mut pad = Pad::new(folders);
    pad.go_to_sidebar_row(0);
    pad.press(A);
    pad.go_to_action(Action::Diagnostics);
    assert_eq!(pad.app().highlighted().0, "Diagnostics");
    pad.press(A);
    assert!(matches!(
        pad.app().browser.view(),
        View::Settings(Page::Diagnostics)
    ));
    assert!(matches!(
        pad.app().tile(pad.app().grid_sel),
        Some(Tile::Action(Action::Log))
    ));
    assert!(pad.harness.query_by_label("back ../").is_some());
    assert_eq!(
        pad.app().highlighted().1,
        "Filepad couldn't write its log this time"
    );
    pad.press(A);
    assert!(matches!(
        pad.app().browser.view(),
        View::Settings(Page::Diagnostics)
    ));
    pad.press(B);
    assert!(matches!(
        pad.app().browser.view(),
        View::Settings(Page::Main)
    ));
    assert!(matches!(
        pad.app().tile(pad.app().grid_sel),
        Some(Tile::Action(Action::Diagnostics))
    ));
    pad.press(A);
    pad.press(Left);
    assert_eq!(pad.app().grid_sel, 0);
    pad.press(A);
    assert!(matches!(
        pad.app().browser.view(),
        View::Settings(Page::Main)
    ));
    pad.press(B);
    assert!(matches!(
        pad.app().browser.view(),
        View::Settings(Page::Main)
    ));
}

#[test]
fn the_decks_screen_fits_seven_tiles_a_row_with_nothing_left_over() {
    let pad = Pad::new(|home| {
        for i in 0..9 {
            fs::create_dir(home.join(format!("folder {i}"))).unwrap();
        }
    });
    assert_eq!(pad.app().cols, 7);
    let mut rows: Vec<egui::Rect> = Vec::new();
    let mut tile = 0.0;
    for rect in pad
        .harness
        .query_all_by_role(egui::accesskit::Role::Button)
        .map(|node| node.rect())
        .filter(|rect| (rect.height() - widgets::TILE.y).abs() < 0.5)
    {
        tile = rect.width();
        match rows
            .iter_mut()
            .find(|row| (row.top() - rect.top()).abs() < 0.5)
        {
            Some(row) => *row = row.union(rect),
            None => rows.push(rect),
        }
    }
    assert!(tile >= widgets::TILE_MIN_WIDTH);
    let widest = rows.iter().map(egui::Rect::width).fold(0.0, f32::max);
    assert!(
        (widest - (tile * 7.0 + 12.0 * 6.0)).abs() < 0.5,
        "rows: {rows:?}"
    );
}

#[test]
fn the_menu_goes_by_name_and_reads_a_file_only_when_its_name_says_nothing() {
    let mut pad = Pad::new(|home| {
        let mut zip = zip::ZipWriter::new(fs::File::create(home.join("backup")).unwrap());
        zip.start_file("notes/a.txt", zip::write::SimpleFileOptions::default())
            .unwrap();
        std::io::Write::write_all(&mut zip, b"hello").unwrap();
        zip.finish().unwrap();
        fs::write(home.join("photo.png"), "not a picture").unwrap();
    });
    assert_eq!(pad.selected_name(), "backup");
    pad.press(Start);
    let enabled = pad.item_popup().unwrap().enabled_labels();
    assert!(enabled.contains(&"Extract"), "{enabled:?}");
    assert!(!enabled.contains(&"Edit"), "{enabled:?}");
    pad.presses(&[B, Right, Start]);
    assert_eq!(pad.selected_name(), "photo.png");
    let enabled = pad.item_popup().unwrap().enabled_labels();
    assert!(enabled.contains(&"View"), "{enabled:?}");
    assert!(!enabled.contains(&"Edit"), "{enabled:?}");
}

fn executable(home: &Path, name: &str, contents: &[u8]) {
    use std::os::unix::fs::PermissionsExt;
    let path = home.join(name);
    fs::write(&path, contents).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn run_folder(home: &Path) {
    executable(home, "game.x86_64", &fs::read("/bin/true").unwrap());
    executable(home, "broken.AppImage", b"not a program\n");
    executable(home, "install.sh", b"#!/bin/sh\necho \"$PWD\" >ran\n");
}

fn message_open(pad: &Pad) -> bool {
    matches!(pad.app().screen, Screen::Browser(Overlay::Message(_)))
}

fn run(pad: &mut Pad, name: &str) {
    pad.go_to_first_entry();
    while pad.selected_name() != name {
        pad.press(Right);
    }
    pad.press(Start);
    assert_eq!(pad.item_popup().unwrap().selected_label(), "Run");
    pad.press(A);
}

#[test]
fn run_asks_once_must_be_answered_and_then_starts_the_program() {
    let mut pad = Pad::new(run_folder);
    run(&mut pad, "game.x86_64");
    assert!(message_open(&pad));
    pad.harness.get_by_label("Run game.x86_64?");
    assert!(!pad.app().settings.run_warning());
    pad.presses(&[B, Start]);
    assert!(message_open(&pad));
    pad.presses(&[Right, A]);
    assert!(!message_open(&pad));
    assert!(pad.app().app().is_none());
    assert_eq!(pad.notice(), None);
    run(&mut pad, "game.x86_64");
    assert!(!message_open(&pad));
    assert_eq!(pad.notice(), None);
    run(&mut pad, "broken.AppImage");
    let notice = pad.notice().unwrap();
    assert!(
        notice.starts_with("Couldn't run broken.AppImage:"),
        "{notice}"
    );
}

#[test]
fn cancelling_the_run_warning_starts_nothing_and_settings_can_bring_it_back() {
    let mut pad = Pad::new(run_folder);
    run(&mut pad, "broken.AppImage");
    pad.press(A);
    assert!(!message_open(&pad));
    assert_eq!(pad.notice(), None);
    pad.go_to_sidebar_row(0);
    pad.press(A);
    assert_eq!(pad.app().tile_count(), 7);
    pad.go_to_action(Action::RunWarning);
    pad.press(A);
    assert!(pad.app().settings.run_warning());
    assert_eq!(pad.app().tile_count(), 6);
    let (reloaded, _) = Settings::load_from(pad.path(".config/filepad/settings.toml"));
    assert!(reloaded.run_warning());
}

#[rstest]
fn a_script_runs_in_the_terminal_without_asking(#[values(false, true)] shell_running: bool) {
    let mut pad = Pad::new(run_folder);
    if shell_running {
        pad.go_to_action(Action::Terminal);
        pad.press(A);
        pad.presses(&[B, A]);
        assert!(pad.app().app().is_none());
        assert!(pad.app().terminal.running());
    }
    run(&mut pad, "install.sh");
    assert!(!message_open(&pad));
    assert!(matches!(pad.app().app(), Some(EmbeddedApp::Terminal)));
    assert!(pad.app().settings.run_warning());
    let ran = pad.path("ran");
    pad.until("the script to run in the terminal", |_| ran.exists());
    pad.until("the script to finish", |_| {
        fs::read_to_string(&ran).is_ok_and(|text| text.ends_with('\n'))
    });
    assert_eq!(
        fs::read_to_string(&ran).unwrap().trim(),
        pad.path("").canonicalize().unwrap().to_str().unwrap()
    );
}

#[test]
fn the_controller_is_ignored_while_another_window_has_focus() {
    let mut pad = Pad::new(folders);
    let start = pad.app().grid_sel;
    pad.harness.input_mut().focused = false;
    pad.presses(&[Right, Right, Start]);
    assert_eq!(pad.app().grid_sel, start);
    assert!(pad.item_popup().is_none());
    pad.harness.input_mut().focused = true;
    pad.press(Right);
    assert_eq!(pad.app().grid_sel, start + 1);
}

#[test]
fn a_direction_held_when_focus_goes_stops_repeating() {
    let mut pad = Pad::new(folders);
    let start = pad.app().grid_sel;
    pad.harness
        .state_mut()
        .input
        .pad(Right, true, Instant::now());
    pad.harness.input_mut().focused = false;
    pad.harness.run_steps(2);
    pad.harness.input_mut().focused = true;
    pad.harness.run_steps(2);
    std::thread::sleep(Duration::from_millis(600));
    pad.harness.run_steps(2);
    assert_eq!(pad.app().grid_sel, start);
}

#[test]
fn a_window_that_never_reports_focus_still_takes_the_controller() {
    let mut pad = Pad::new(folders);
    pad.harness.state_mut().input = crate::input::Mapper::default();
    pad.harness.input_mut().focused = false;
    let start = pad.app().grid_sel;
    pad.press(Right);
    assert_eq!(pad.app().grid_sel, start + 1);
}

type Listing = std::io::Result<Vec<crate::files::entries::Entry>>;

fn gated(
    folder: &'static str,
) -> (
    impl Fn(&Path) -> Listing + Send + Sync + 'static,
    mpsc::Receiver<()>,
    Sender<()>,
) {
    let (read, was_read) = mpsc::channel();
    let (release, gate) = mpsc::channel::<()>();
    let gate = std::sync::Mutex::new(gate);
    let list = move |dir: &Path| {
        let entries = crate::files::entries::load_dir(dir);
        if dir.ends_with(folder) {
            let _ = read.send(());
            let _ = gate.lock().unwrap().recv();
        }
        entries
    };
    (list, was_read, release)
}

#[test]
fn a_change_after_the_folder_is_read_but_before_it_shows_still_shows() {
    let mut pad = Pad::new(folders);
    let (list, read, release) = gated("alpha");
    let ctx = pad.harness.ctx.clone();
    pad.harness.state_mut().lister = crate::files::listing::Lister::spawn_with(ctx, list);
    send(&mut pad, A, true);
    send(&mut pad, A, false);
    read.recv_timeout(Duration::from_secs(10)).unwrap();
    fs::write(pad.path("alpha/late.txt"), "late\n").unwrap();
    fs::write(pad.path("alpha/note.txt"), "hello, edited later\n").unwrap();
    release.send(()).unwrap();
    drop(release);
    pad.until("the late file and the edit to show", |app| {
        let entries = app.browser.entries();
        entries.iter().any(|e| e.name == "late.txt")
            && entries.iter().any(|e| e.name == "note.txt" && e.size == 20)
    });
    assert_eq!(pad.app().browser.cwd(), pad.path("alpha"));
}

#[test]
fn a_change_while_the_watch_is_still_elsewhere_shows_in_the_listing() {
    let mut pad = Pad::new(folders);
    let (list, read, release) = gated("beta");
    let ctx = pad.harness.ctx.clone();
    pad.harness.state_mut().lister = crate::files::listing::Lister::spawn_with(ctx, list);
    pad.press(Right);
    assert_eq!(pad.selected_name(), "beta");
    send(&mut pad, A, true);
    send(&mut pad, A, false);
    read.recv_timeout(Duration::from_secs(10)).unwrap();
    send(&mut pad, B, true);
    send(&mut pad, B, false);
    fs::write(pad.path("late.txt"), "late\n").unwrap();
    release.send(()).unwrap();
    drop(release);
    let (home, beta) = (pad.home.path().to_path_buf(), pad.path("beta"));
    pad.until("home to show with the late file", |app| {
        assert_ne!(app.browser.cwd(), beta);
        app.browser.pending().is_none()
            && app.browser.cwd() == home
            && app.browser.entries().iter().any(|e| e.name == "late.txt")
    });
    assert_eq!(pad.selected_name(), "beta");
    fs::write(pad.path("later.txt"), "later\n").unwrap();
    pad.until("a later file to show", |app| {
        app.browser.entries().iter().any(|e| e.name == "later.txt")
    });
}

fn beta_fails(dir: &Path) -> std::io::Result<Vec<crate::files::entries::Entry>> {
    if dir.ends_with("beta") {
        return Err(std::io::ErrorKind::PermissionDenied.into());
    }
    crate::files::entries::load_dir(dir)
}

#[test]
fn a_folder_that_fails_to_open_leaves_the_shown_one_watched() {
    let mut pad = Pad::new(folders);
    let ctx = pad.harness.ctx.clone();
    pad.harness.state_mut().lister = crate::files::listing::Lister::spawn_with(ctx, beta_fails);
    pad.presses(&[Right, A]);
    assert_eq!(pad.app().browser.cwd(), pad.home.path());
    fs::write(pad.path("late.txt"), "late\n").unwrap();
    pad.until("the new file to show", |app| {
        app.browser.entries().iter().any(|e| e.name == "late.txt")
    });
}

#[test]
fn pasting_a_folder_back_through_a_link_to_its_own_folder_keeps_it() {
    let mut pad = Pad::new(|home| {
        fs::create_dir_all(home.join("alpha/empty")).unwrap();
        std::os::unix::fs::symlink("alpha", home.join("beta")).unwrap();
    });
    pad.press(A);
    assert_eq!(pad.selected_name(), "empty");
    pad.press(Start);
    pad.pick("Cut");
    pad.press(A);
    assert!(pad.app().staged.is_some());
    pad.presses(&[B, Right, A]);
    assert_eq!(pad.app().browser.cwd(), pad.path("beta"));
    pad.go_to_action(Action::Clipboard);
    pad.press(A);
    assert!(pad.stage_popup_open());
    pad.press(A);
    pad.until("the refusal", |app| {
        app.app().is_none() && app.notice.is_some()
    });
    assert!(pad.path("alpha/empty").is_dir());
    assert_eq!(pad.notice().as_deref(), Some("empty already here"));
    assert!(pad.app().staged.is_some());
}

#[test]
fn a_named_pipe_named_like_a_program_is_never_run() {
    let mut pad = Pad::new(|home| {
        let made = std::process::Command::new("mkfifo")
            .args(["-m", "700"])
            .arg(home.join("pipe.run"))
            .status()
            .unwrap();
        assert!(made.success());
    });
    assert_eq!(pad.selected_name(), "pipe.run");
    pad.press(Start);
    assert!(!pad.item_popup().unwrap().enabled_labels().contains(&"Run"));
    pad.press(B);
    let pipe = pad.path("pipe.run");
    let unblock = pipe.clone();
    let (done, finished) = mpsc::channel::<()>();
    let watchdog = std::thread::spawn(move || {
        let stuck = finished.recv_timeout(Duration::from_secs(5)).is_err();
        if stuck {
            let _ = fs::OpenOptions::new().read(true).write(true).open(unblock);
        }
        stuck
    });
    pad.harness.state_mut().run_program(pipe, "pipe.run");
    pad.settle();
    let _ = done.send(());
    assert!(!watchdog.join().unwrap(), "Run opened the pipe and hung");
    assert_eq!(
        pad.notice().as_deref(),
        Some("Couldn't run pipe.run: it isn't a regular file")
    );
}

#[rstest]
#[case::run("Run")]
#[case::make_executable("Make executable")]
#[case::edit("Edit")]
fn enable_all_on_a_named_pipe_refuses_before_opening_or_changing_it(#[case] action: &str) {
    let mut pad = Pad::new(|home| {
        let made = std::process::Command::new("mkfifo")
            .args(["-m", "644"])
            .arg(home.join("pipe.run"))
            .status()
            .unwrap();
        assert!(made.success());
    });
    assert_eq!(pad.selected_name(), "pipe.run");
    pad.press(Start);
    assert!(!pad.item_popup().unwrap().enabled_labels().contains(&action));
    pad.pick("Enable all");
    pad.press(A);
    pad.pick(action);
    pad.press(A);
    assert!(matches!(pad.app().screen, Screen::Browser(Overlay::None)));
    assert_eq!(
        pad.notice(),
        Some(format!(
            "{action} works on regular files, and pipe.run isn't one"
        ))
    );
    let meta = fs::symlink_metadata(pad.path("pipe.run")).unwrap();
    assert_eq!(
        std::os::unix::fs::PermissionsExt::mode(&meta.permissions()) & 0o777,
        0o644
    );
}

#[test]
fn a_folder_replaced_while_open_keeps_updating() {
    let mut pad = Pad::new(folders);
    pad.press(Right);
    pad.press(A);
    assert_eq!(pad.app().browser.cwd(), pad.path("beta"));
    fs::rename(pad.path("beta"), pad.path("old")).unwrap();
    fs::create_dir(pad.path("beta")).unwrap();
    fs::write(pad.path("beta/one"), "1").unwrap();
    pad.until("the replacement's file to show", |app| {
        app.browser.entries().iter().any(|e| e.name == "one")
    });
    fs::write(pad.path("beta/two"), "2").unwrap();
    pad.until("a later file to show", |app| {
        app.browser.entries().iter().any(|e| e.name == "two")
    });
}

fn beta_fails_after_a_change(dir: &Path) -> std::io::Result<Vec<crate::files::entries::Entry>> {
    if dir.ends_with("beta") {
        fs::write(dir.parent().unwrap().join("during.txt"), "x").unwrap();
        return Err(std::io::ErrorKind::PermissionDenied.into());
    }
    crate::files::entries::load_dir(dir)
}

#[test]
fn a_folder_that_fails_to_open_refreshes_the_one_still_shown() {
    let mut pad = Pad::new(folders);
    let ctx = pad.harness.ctx.clone();
    pad.harness.state_mut().lister =
        crate::files::listing::Lister::spawn_with(ctx, beta_fails_after_a_change);
    pad.presses(&[Right, A]);
    assert_eq!(pad.app().browser.cwd(), pad.home.path());
    pad.until("the file made meanwhile to show", |app| {
        app.browser.entries().iter().any(|e| e.name == "during.txt")
    });
    assert!(pad.notice().unwrap().starts_with("Can't open"));
}

fn home_fails(dir: &Path) -> std::io::Result<Vec<crate::files::entries::Entry>> {
    if !dir.ends_with("alpha") {
        return Err(std::io::ErrorKind::PermissionDenied.into());
    }
    crate::files::entries::load_dir(dir)
}

#[test]
fn a_gone_folder_whose_parent_cant_be_listed_doesnt_retry_forever() {
    let mut pad = Pad::new(folders);
    let ctx = pad.harness.ctx.clone();
    pad.harness.state_mut().lister = crate::files::listing::Lister::spawn_with(ctx, home_fails);
    pad.press(A);
    assert_eq!(pad.app().browser.cwd(), pad.path("alpha"));
    fs::remove_dir_all(pad.path("alpha")).unwrap();
    let before = pad.app().browser.issued();
    pad.until("the refresh and the climb to fail", |app| {
        app.browser.issued() - before >= 2 && app.browser.pending().is_none()
    });
    assert_eq!(pad.app().browser.issued() - before, 2);
    assert!(pad.notice().is_some_and(|n| n.starts_with("Can't open")));
    pad.harness.run_steps(5);
    assert_eq!(pad.app().browser.issued() - before, 2);
    assert!(pad.app().browser.pending().is_none());
}

#[test]
fn an_edit_that_cant_open_returns_to_the_files_with_the_reason() {
    let mut pad = Pad::new(|home| {
        fs::write(home.join("photo.png"), [0x89, b'P', b'N', b'G', 0xff, 0x00]).unwrap();
    });
    assert_eq!(pad.selected_name(), "photo.png");
    pad.press(Start);
    pad.pick("Enable all");
    pad.press(A);
    pad.pick("Edit");
    pad.press(A);
    assert!(pad.app().app().is_none());
    assert!(matches!(pad.app().screen, Screen::Browser(Overlay::None)));
    assert_eq!(pad.notice().as_deref(), Some("photo.png isn't a text file"));
    assert!(pad.app().notice.as_ref().unwrap().is_error);
    assert_eq!(
        fs::read(pad.path("photo.png")).unwrap(),
        [0x89, b'P', b'N', b'G', 0xff, 0x00]
    );
}

#[test]
fn create_runs_on_a_worker_and_the_controls_wait_for_it() {
    let mut pad = Pad::new(folders);
    let (release, gate) = std::sync::mpsc::channel::<()>();
    let gate = std::sync::Mutex::new(gate);
    let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counted = std::sync::Arc::clone(&calls);
    let mut name = crate::embedded::NameApp::create(pad.home.path().to_owned(), true);
    name.text = "Photos".to_owned();
    name.start_with(crate::embedded::wake(&pad.harness.ctx), move |dir, name| {
        counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        gate.lock().unwrap().recv().unwrap();
        crate::files::ops::create(dir, name, true)
    });
    pad.harness.state_mut().open_app(EmbeddedApp::Name(name));
    pad.harness.run_steps(2);
    for button in [B, B, A, B] {
        for pressed in [true, false] {
            pad.buttons.send(PadEvent { button, pressed }).unwrap();
            pad.harness.run_steps(2);
        }
    }
    assert!(matches!(pad.app().app(), Some(EmbeddedApp::Name(name)) if name.busy()));
    assert!(!pad.path("Photos").exists());
    release.send(()).unwrap();
    pad.settle();
    assert!(pad.app().app().is_none());
    assert!(pad.path("Photos").is_dir());
    assert_eq!(pad.selected_name(), "Photos");
    assert_eq!(pad.notice().as_deref(), Some("Created Photos"));
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
}

#[test]
fn work_takes_no_presses_and_b_closes_it_dropping_its_late_result() {
    let mut pad = Pad::new(folders);
    let wakes = pad.count_wakes();
    let start = pad.app().grid_sel;
    let target = pad.path("alpha");
    let (release, gate) = mpsc::channel::<()>();
    let gate = std::sync::Mutex::new(gate);
    let (stopped_tx, stopped) = mpsc::channel();
    pad.harness.state_mut().work(
        target.clone(),
        "alpha",
        "Working",
        || crate::app::working::Done::Nothing,
        move |stop| {
            gate.lock().unwrap().recv().unwrap();
            stopped_tx.send(stop.requested()).unwrap();
            crate::app::working::Done::Error("late".to_owned())
        },
    );
    let press = |pad: &mut Pad, button| {
        for pressed in [true, false] {
            pad.buttons.send(PadEvent { button, pressed }).unwrap();
            pad.harness.run_steps(2);
        }
    };
    press(&mut pad, A);
    press(&mut pad, Right);
    assert!(matches!(
        pad.app().screen,
        Screen::Browser(Overlay::Working(_))
    ));
    assert_eq!(pad.app().grid_sel, start);
    press(&mut pad, B);
    assert!(matches!(pad.app().screen, Screen::Browser(Overlay::None)));
    assert_eq!(pad.app().browser.cwd(), pad.home.path());
    pad.harness.state_mut().work(
        target,
        "alpha",
        "Working",
        || crate::app::working::Done::Nothing,
        |_| crate::app::working::Done::Error("landed".to_owned()),
    );
    pad.settle();
    assert_eq!(pad.notice().as_deref(), Some("landed"));
    release.send(()).unwrap();
    assert!(stopped.recv_timeout(Duration::from_secs(10)).unwrap());
    pad.until("the abandoned job to deliver", |_| {
        wakes.load(std::sync::atomic::Ordering::SeqCst) >= 2
    });
    assert_eq!(pad.notice().as_deref(), Some("landed"));
}

#[test]
fn enter_while_a_rename_runs_never_closes_it() {
    let mut pad = Pad::new(|home| {
        folders(home);
        fs::write(home.join("note.txt"), "note").unwrap();
    });
    let (release, gate) = mpsc::channel::<()>();
    let gate = std::sync::Mutex::new(gate);
    let from = pad.path("note.txt");
    let mut name = crate::embedded::NameApp::rename(from.clone(), "note.txt".to_owned(), true);
    name.text = "renamed.txt".to_owned();
    name.start_with(crate::embedded::wake(&pad.harness.ctx), move |_, wanted| {
        gate.lock().unwrap().recv().unwrap();
        crate::files::ops::rename(&from, wanted)
    });
    name.text = "note.txt".to_owned();
    pad.harness.state_mut().open_app(EmbeddedApp::Name(name));
    pad.harness.run_steps(2);
    for button in [Right, Right, Right, Right, Right, Right, Right, A] {
        for pressed in [true, false] {
            pad.buttons.send(PadEvent { button, pressed }).unwrap();
            pad.harness.run_steps(2);
        }
    }
    assert!(matches!(pad.app().app(), Some(EmbeddedApp::Name(name)) if name.busy()));
    release.send(()).unwrap();
    pad.settle();
    assert!(pad.app().app().is_none());
    assert_eq!(pad.selected_name(), "renamed.txt");
    assert_eq!(
        pad.notice().as_deref(),
        Some("Renamed note.txt to renamed.txt")
    );
}

struct HeldLoad(std::sync::Mutex<mpsc::Receiver<()>>);

impl Disk for HeldLoad {
    fn load(&self, path: &Path, name: &str) -> Result<Loaded, editor::Error> {
        let _ = self.0.lock().unwrap().recv();
        editor::load(path, name)
    }

    fn write(&self, draft: &Draft) -> Result<(), editor::Error> {
        editor::write(draft)
    }
}

#[test]
fn a_slow_open_offers_only_close_and_closing_drops_the_late_load() {
    let mut pad = Pad::new(folders);
    let (release, held) = mpsc::channel();
    let wakes = pad.count_wakes();
    pad.harness.state_mut().disk = std::sync::Arc::new(HeldLoad(std::sync::Mutex::new(held)));
    pad.presses(&[A, Start]);
    pad.pick("Edit");
    send(&mut pad, A, true);
    send(&mut pad, A, false);
    assert!(editor(&pad).opening());
    assert_eq!(
        editor(&pad).controls(),
        [crate::embedded::editor::Control::Close]
    );
    assert_eq!(editor(&pad).title(), "Edit · note.txt · opening");
    pad.until(
        "the opening screen",
        |app| matches!(app.app(), Some(EmbeddedApp::Editor(editor)) if editor.shown()),
    );
    send(&mut pad, B, true);
    send(&mut pad, B, false);
    assert!(pad.app().app().is_none());
    release.send(()).unwrap();
    pad.until("the abandoned load to deliver", |_| {
        wakes.load(std::sync::atomic::Ordering::SeqCst) >= 1
    });
    assert!(pad.app().app().is_none());
    assert_eq!(pad.selected_name(), "note.txt");
}

struct HeldKind {
    gate: std::sync::Mutex<mpsc::Receiver<()>>,
    started: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl super::run::Programs for HeldKind {
    fn kind(&self, _: &Path) -> super::run::Kind {
        let _ = self.gate.lock().unwrap().recv();
        super::run::Kind::Program
    }

    fn start(&self, _: &Path) -> std::io::Result<()> {
        self.started
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(())
    }
}

#[rstest]
#[case::closed(true, 0)]
#[case::waited(false, 1)]
fn closing_runs_card_before_the_check_finishes_never_starts_the_program(
    #[case] close: bool,
    #[case] starts: usize,
) {
    let mut pad = Pad::new(|home| fs::write(home.join("game.x86_64"), "x").unwrap());
    let (release, gate) = mpsc::channel();
    let started = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let wakes = pad.count_wakes();
    let state = pad.harness.state_mut();
    state.settings.set_run_warning(false).unwrap();
    state.programs = std::sync::Arc::new(HeldKind {
        gate: std::sync::Mutex::new(gate),
        started: std::sync::Arc::clone(&started),
    });
    let program = pad.path("game.x86_64");
    pad.harness.state_mut().run_program(program, "game.x86_64");
    pad.harness.run_steps(2);
    assert!(matches!(
        pad.app().screen,
        Screen::Browser(Overlay::Working(_))
    ));
    if close {
        send(&mut pad, B, true);
        send(&mut pad, B, false);
        assert!(matches!(pad.app().screen, Screen::Browser(Overlay::None)));
    }
    release.send(()).unwrap();
    pad.until("the check to deliver", |_| {
        wakes.load(std::sync::atomic::Ordering::SeqCst) >= 1
    });
    pad.harness.run_steps(2);
    assert_eq!(started.load(std::sync::atomic::Ordering::SeqCst), starts);
    assert!(matches!(pad.app().screen, Screen::Browser(Overlay::None)));
}

#[rstest]
#[case::installed(true)]
#[case::failed(false)]
fn a_press_in_the_frame_an_update_ends_goes_to_cancel_not_what_replaces_it(
    #[case] installs: bool,
    #[values(false, true)] same_time: bool,
) {
    let mut pad = Pad::new(folders);
    pad.harness.state_mut().update =
        crate::update::Update::with(crate::update::Checked::Newer(crate::update::Release {
            version: "9.9.9".to_owned(),
            ..crate::update::Release::default()
        }));
    pad.go_to_sidebar_row(0);
    pad.press(A);
    pad.go_to_action(Action::Updates);
    pad.press(A);
    let (release, gate) = mpsc::channel::<()>();
    let gate = std::sync::Mutex::new(gate);
    let delivered = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let (seen, ctx) = (std::sync::Arc::clone(&delivered), pad.harness.ctx.clone());
    let Some(EmbeddedApp::Updater(updater)) = pad.harness.state_mut().app_mut() else {
        panic!("Updates didn't open the updater");
    };
    updater.phase = Phase::Updating {
        job: Job::spawn(
            "test-update",
            std::sync::Arc::new(move || {
                seen.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                ctx.request_repaint();
            }),
            move |_, _| {
                gate.lock().unwrap().recv().unwrap();
                if installs {
                    Ok(())
                } else {
                    Err(crate::update::install::Error::Crashed)
                }
            },
            || Err(crate::update::install::Error::Crashed),
        ),
        bytes: (0, 0),
        stopping: false,
    };
    pad.harness.run_steps(2);
    release.send(()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while delivered.load(std::sync::atomic::Ordering::SeqCst) == 0 {
        assert!(Instant::now() < deadline, "the update never finished");
        std::thread::sleep(Duration::from_millis(5));
    }
    if same_time {
        same_input_time(&mut pad);
    }
    send(&mut pad, A, true);
    send(&mut pad, A, false);
    let Some(EmbeddedApp::Updater(updater)) = pad.app().app() else {
        panic!("the updater closed");
    };
    assert_eq!(matches!(updater.phase, Phase::Installed), installs);
    assert_eq!(matches!(updater.phase, Phase::Failed(_)), !installs);
    assert_eq!(pad.notice(), None);
    assert_eq!(pad.app().settings.ignore_until(), None);
}

#[test]
fn an_update_ending_after_the_frame_was_drawn_asks_for_another() {
    let mut pad = Pad::new(folders);
    pad.harness.state_mut().update =
        crate::update::Update::with(crate::update::Checked::Newer(crate::update::Release {
            version: "9.9.9".to_owned(),
            ..crate::update::Release::default()
        }));
    pad.go_to_sidebar_row(0);
    pad.press(A);
    pad.go_to_action(Action::Updates);
    pad.press(A);
    let (release, gate) = mpsc::channel::<()>();
    let gate = std::sync::Mutex::new(gate);
    let delivered = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let seen = std::sync::Arc::clone(&delivered);
    let Some(EmbeddedApp::Updater(updater)) = pad.harness.state_mut().app_mut() else {
        panic!("Updates didn't open the updater");
    };
    updater.phase = Phase::Updating {
        job: Job::spawn(
            "test-update",
            std::sync::Arc::new(move || {
                seen.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }),
            move |_, _| {
                gate.lock().unwrap().recv().unwrap();
                Ok(())
            },
            || Err(crate::update::install::Error::Crashed),
        ),
        bytes: (0, 0),
        stopping: false,
    };
    pad.harness.run_steps(3);
    release.send(()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while delivered.load(std::sync::atomic::Ordering::SeqCst) == 0 {
        assert!(Instant::now() < deadline, "the update never finished");
        std::thread::sleep(Duration::from_millis(5));
    }
    pad.harness.step();
    assert!(matches!(
        pad.app().app(),
        Some(EmbeddedApp::Updater(updater)) if matches!(updater.phase, Phase::Installed)
    ));
    assert_eq!(
        pad.harness.output().viewport_output[&egui::ViewportId::ROOT].repaint_delay,
        Duration::ZERO,
        "the end landed after the frame was drawn and asked for no other"
    );
}

#[test]
fn a_shell_that_fails_to_start_says_why_and_stays_in_the_browser() {
    let mut pad = Pad::new(folders);
    let dir = pad.home.path().to_path_buf();
    pad.harness.state_mut().work(
        dir,
        "Terminal",
        "Starting the terminal",
        || crate::app::working::Done::Nothing,
        |_| crate::app::working::Done::Shell {
            started: Box::new(Err(std::io::Error::other("no pty").into())),
            then: crate::app::working::AfterShell::Show,
        },
    );
    pad.settle();
    assert!(matches!(pad.app().screen, Screen::Browser(Overlay::None)));
    assert!(pad.app().app().is_none());
    assert!(!pad.app().terminal.running());
    assert!(pad.notice().unwrap().contains("no pty"));
}

#[test]
fn make_executable_that_fails_says_why() {
    let mut pad = Pad::new(folders);
    pad.harness
        .state_mut()
        .apply_done(crate::app::working::Done::MadeExecutable {
            name: "tool.sh".to_owned(),
            made: Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied)),
        });
    assert!(
        pad.app().browser.pending().is_some(),
        "a failure still refreshes the folder"
    );
    assert_eq!(
        pad.notice().as_deref(),
        Some("Couldn't make tool.sh executable: permission denied")
    );
}

#[test]
fn a_worker_that_crashes_reading_a_file_opens_the_menu_from_its_name() {
    let mut pad = Pad::new(|home| fs::write(home.join("notes.txt"), "x").unwrap());
    let entry = pad
        .app()
        .browser
        .entries()
        .iter()
        .find(|entry| entry.name == "notes.txt")
        .unwrap()
        .clone();
    let named = crate::files::facts::Facts::from_name(&entry);
    let targets = vec![entry.path.clone()];
    pad.harness.state_mut().work(
        entry.path.clone(),
        "notes.txt",
        "Reading the file",
        move || crate::app::working::Done::Menu {
            targets,
            facts: named,
            context: crate::app::item_menu::Context { steam: false },
        },
        |_| panic!("reading crashed"),
    );
    pad.settle();
    assert_eq!(pad.item_menu().unwrap().targets, [pad.path("notes.txt")]);
    assert!(pad.item_popup().unwrap().enabled_labels().contains(&"Edit"));
}
