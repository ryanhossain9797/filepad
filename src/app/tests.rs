mod layout;
mod storage;
mod trash;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::time::{Duration, Instant};

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use super::{Filepad, Focus, Overlay, Screen};
use crate::embedded::EmbeddedApp;
use crate::input::gamepad::{Gamepads, PadButton, PadEvent};
use crate::settings::Settings;
use crate::ui::popup::{ItemPopup, ZoomPopup};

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
        let home = tempfile::tempdir().unwrap();
        setup(home.path());
        let (buttons, events) = mpsc::channel();
        let dir = home.path().to_path_buf();
        let (settings, _) = Settings::load_from(dir.join(".config/filepad/settings.toml"));
        let mut harness = Harness::builder().with_size(size).build_eframe(move |cc| {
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
        self.until("the folder listing", |app| app.listing.is_none());
        self.harness.run_steps(2);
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

    fn item_popup(&self) -> Option<&ItemPopup> {
        match &self.app().screen {
            Screen::Browser(Overlay::Item(popup)) => Some(popup),
            _ => None,
        }
    }

    fn stage_popup_open(&self) -> bool {
        matches!(self.app().screen, Screen::Browser(Overlay::Stage(_)))
    }

    fn zoom_popup_open(&self) -> bool {
        matches!(self.app().screen, Screen::Browser(Overlay::Zoom(_)))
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

    fn go_to_sidebar_row_from_root(&mut self, ups: usize) {
        self.presses(&[Left; 8]);
        assert_eq!(self.app().focus, Focus::Sidebar);
        assert_eq!(
            self.app().sidebar_sel,
            0,
            "the sidebar should start on Root"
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
fn starts_in_home_on_the_first_item() {
    let pad = Pad::new(folders);
    assert_eq!(pad.app().cwd, pad.home.path());
    assert_eq!(pad.app().focus, Focus::Grid);
    assert_eq!(pad.selected_name(), "alpha");
}

#[test]
fn shows_the_version_from_cargo_toml() {
    let pad = Pad::new(folders);
    let version = concat!("Filepad ", env!("CARGO_PKG_VERSION"));
    assert!(pad.harness.query_by_label(version).is_some());
}

#[test]
fn a_opens_a_folder_and_b_comes_back_to_it() {
    let mut pad = Pad::new(folders);
    pad.press(Right);
    assert_eq!(pad.selected_name(), "beta");
    pad.press(A);
    assert_eq!(pad.app().cwd, pad.path("beta"));
    pad.press(B);
    assert_eq!(pad.app().cwd, pad.home.path());
    assert_eq!(pad.selected_name(), "beta");
}

#[test]
fn copy_and_paste_through_the_popup_and_the_clipboard_tile() {
    let mut pad = Pad::new(folders);
    pad.presses(&[A, Start, Right, A]);
    assert!(pad.app().staged.is_some());
    assert!(pad.item_popup().is_none());

    pad.presses(&[B, Right, A]);
    assert_eq!(pad.app().cwd, pad.path("beta"));
    pad.presses(&[Right, Right, Right, A]);
    assert!(pad.stage_popup_open());
    pad.press(A);
    pad.until("the paste job", |app| {
        !app.jobs.is_busy() && app.notice.is_some()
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
    pad.presses(&[Start, Down, Right, Right, A]);
    assert!(pad.item_popup().is_some());
    pad.press(A);
    assert!(pad.item_popup().is_some());
    pad.press(B);
    assert!(pad.item_popup().is_none());
    assert_eq!(pad.app().cwd, pad.home.path());
    assert!(pad.path("alpha").exists());

    pad.presses(&[Start, Down, Right, Right, A, Right, A]);
    pad.until("the delete job", |app| {
        !app.jobs.is_busy() && app.notice.is_some()
    });
    assert!(!pad.path("alpha").exists());
    assert_eq!(pad.selected_name(), "beta");
}

#[test]
fn select_mode_ticks_items_and_b_leaves_it() {
    let mut pad = Pad::new(folders);
    pad.go_to_sidebar_row_from_root(4);
    pad.press(A);
    assert!(pad.app().select_mode);
    assert_eq!(pad.app().focus, Focus::Grid);
    pad.presses(&[A, Right, A]);
    assert_eq!(pad.app().selected.len(), 2);
    pad.press(B);
    assert!(!pad.app().select_mode);
    assert!(pad.app().selected.is_empty());
    assert_eq!(pad.app().cwd, pad.home.path());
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
    assert!(pad.app().settings.keyboard_visible);
    assert_eq!(pad.selected_name(), "New folder");
}

#[test]
fn new_folder_suggests_and_takes_a_free_name() {
    let mut pad = Pad::new(|home| {
        folders(home);
        fs::create_dir(home.join("New folder")).unwrap();
    });
    pad.presses(&[Up, Right, Right, A]);
    let Some(EmbeddedApp::Name(name)) = pad.app().app() else {
        panic!("the Name app didn't open");
    };
    assert_eq!(name.text, "New folder (2)");
    pad.presses(&[Right; 7]);
    pad.press(A);
    assert!(pad.app().app().is_none());
    assert!(pad.path("New folder (2)").is_dir());
    assert_eq!(pad.selected_name(), "New folder (2)");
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
        !app.jobs.is_busy() && app.notice.is_some()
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
    pad.presses(&[A, Start, Down, A]);
    assert!(matches!(pad.app().app(), Some(EmbeddedApp::Editor(_))));
    pad.harness.event(egui::Event::Text("more ".into()));
    pad.harness.run_steps(2);
    pad.settle();
    pad.presses(&[B, B]);
    let Some(EmbeddedApp::Editor(editor)) = pad.app().app() else {
        panic!("the editor closed with unsaved changes");
    };
    assert!(editor.confirming_close);
    pad.press(A);
    assert!(pad.app().app().is_none());
    assert_eq!(
        fs::read_to_string(pad.path("alpha/note.txt")).unwrap(),
        "more hello\n"
    );
}

#[test]
fn undo_in_a_newly_opened_file_never_brings_back_the_last_files_text() {
    let mut pad = Pad::new(|home| {
        folders(home);
        fs::write(home.join("alpha/other.txt"), "other\n").unwrap();
    });
    pad.presses(&[A, Start, Down, A]);
    pad.harness.event(egui::Event::Text("more ".into()));
    pad.harness.run_steps(2);
    pad.settle();
    pad.presses(&[B, B, A]);
    assert!(pad.app().app().is_none());
    pad.presses(&[Right, Start, Down, A]);
    pad.harness.event(egui::Event::Key {
        key: egui::Key::Z,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    });
    pad.harness.run_steps(2);
    pad.settle();
    let Some(EmbeddedApp::Editor(editor)) = pad.app().app() else {
        panic!("the editor isn't open");
    };
    assert!(!editor.is_dirty());
}

#[test]
fn quitting_with_unsaved_changes_is_refused() {
    let mut pad = Pad::new(folders);
    pad.presses(&[A, Start, Down, A]);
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
    assert!(pad.app().session().unwrap().quit_after_close);
    assert!(pad.notice().is_some_and(|n| n.contains("before quitting")));
    assert!(matches!(pad.app().app(), Some(EmbeddedApp::Editor(_))));
}

#[test]
fn action_tiles_come_after_back_and_cant_be_ticked() {
    let mut pad = Pad::new(folders);
    pad.presses(&[Up, Right]);
    assert_eq!(pad.selected_name(), "");
    pad.press(Start);
    assert!(pad.item_popup().is_none());
    pad.go_to_sidebar_row_from_root(4);
    pad.press(A);
    pad.presses(&[Up, Right, Right, Right, Right, A]);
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
    assert!(pad.app().entries.iter().any(|e| e.name == ".dotfile"));
    pad.go_to_sidebar_row_from_root(3);
    pad.press(A);
    assert!(!pad.app().entries.iter().any(|e| e.name == ".dotfile"));
    let saved = fs::read_to_string(pad.path(".config/filepad/settings.toml")).unwrap();
    assert!(saved.contains("show_hidden = false"));
    pad.press(A);
    assert!(pad.app().entries.iter().any(|e| e.name == ".dotfile"));
}

#[test]
fn the_sidebar_wraps_around() {
    let mut pad = Pad::new(folders);
    pad.go_to_sidebar_row_from_root(1);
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
    assert_eq!(pad.app().cwd, pad.path("alpha"));
    fs::remove_dir_all(pad.path("alpha")).unwrap();
    pad.harness.state_mut().show_info("Deleted alpha");
    pad.harness.state_mut().reload();
    pad.settle();
    assert_eq!(pad.app().cwd, pad.home.path());
    assert_eq!(pad.notice().as_deref(), Some("Deleted alpha"));
    assert!(pad.app().entries.iter().all(|e| e.name != "alpha"));
}

fn one_file(name: &'static str) -> impl FnOnce(&Path) {
    move |home: &Path| fs::write(home.join(name), "").unwrap()
}

#[test]
fn play_comes_first_for_video_and_audio_and_needs_opengl() {
    for name in [
        "clip.mp4",
        "clip.mkv",
        "song.flac",
        "song.MP3",
        "song.m4a",
        "song.wav",
    ] {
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
fn zoom_popup_applies_live_reflows_and_saves_without_closing_or_opening_a_folder() {
    let mut pad = Pad::new(folders);
    let cols = pad.app().cols;
    pad.go_to_sidebar_row_from_root(2);
    pad.presses(&[A, Right, A]);
    assert!(pad.zoom_popup_open());
    assert_eq!(pad.app().scale.percent(), 110);
    assert!(pad.app().cols < cols);
    assert_eq!(pad.app().cwd, pad.home.path());
    assert!(
        fs::read_to_string(pad.path(".config/filepad/settings.toml"))
            .unwrap()
            .contains("= 110")
    );
    pad.press(Left);
    pad.press(A);
    assert_eq!(pad.app().scale.percent(), 100);
    pad.presses(&[Left, A]);
    assert_eq!(pad.app().scale.percent(), 90);
    pad.press(B);
    assert!(!pad.zoom_popup_open());
    assert!(!pad.harness.ctx.options(|o| o.zoom_with_keyboard));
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
    pad.presses(&[Start, Down, Down]);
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
    pad.presses(&[Up, Up]);
    pad.harness.run_steps(30);
    pad.settle();
    visible(&pad, "Cut", "A  Select    B  Close");
    pad.presses(&[Down, Down, A]);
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
    pad.go_to_sidebar_row_from_root(2);
    pad.harness.run_steps(30);
    pad.settle();
    let visible = |pad: &Pad| {
        pad.harness
            .ctx
            .content_rect()
            .contains_rect(pad.harness.get_by_label("Zoom 200%").rect())
    };
    assert!(visible(&pad));
    pad.harness.set_size(egui::vec2(320.0, 200.0));
    pad.harness.run_steps(30);
    pad.settle();
    assert!(visible(&pad), "resizing hid the selected Zoom row");
    assert_eq!(pad.app().focus, Focus::Sidebar);
    assert_eq!(pad.app().sidebar_sel, pad.app().places.len() + 2);
    pad.harness.get_by_label("Zoom 200%").hover();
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
        "enlarging the window hid the selected Zoom row"
    );
    pad.press(A);
    assert!(pad.zoom_popup_open());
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
fn b_leaves_player_fullscreen_and_returns_to_the_video_in_the_explorer() {
    let mut pad = Pad::new(|home| fs::write(home.join("clip.mp4"), []).unwrap());
    pad.harness
        .ctx
        .set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
    let player = crate::embedded::player::Player::with_engine(
        Box::new(WindowEngine { events: Vec::new() }),
        &pad.path("clip.mp4"),
        "clip.mp4".to_owned(),
    );
    pad.harness
        .state_mut()
        .open_app(EmbeddedApp::Player(player));
    let viewport = pad
        .harness
        .input_mut()
        .viewports
        .get_mut(&egui::ViewportId::ROOT)
        .unwrap();
    viewport.fullscreen = Some(true);
    viewport.maximized = Some(true);
    pad.harness.step();
    assert!(pad.app().app().is_some());
    assert!(!window_commands(&pad).contains(&egui::ViewportCommand::Fullscreen(false)));
    pad.buttons
        .send(PadEvent {
            button: B,
            pressed: true,
        })
        .unwrap();
    pad.harness.step();
    assert!(pad.app().app().is_some());
    assert!(!window_commands(&pad).contains(&egui::ViewportCommand::Fullscreen(false)));
    pad.buttons
        .send(PadEvent {
            button: B,
            pressed: false,
        })
        .unwrap();
    pad.harness.step();
    pad.buttons
        .send(PadEvent {
            button: B,
            pressed: true,
        })
        .unwrap();
    pad.harness.step();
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

#[test]
fn controller_enters_fullscreen_through_the_player_controls_and_b_leaves_it() {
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
    pad.buttons
        .send(PadEvent {
            button: A,
            pressed: true,
        })
        .unwrap();
    pad.harness.step();
    assert!(window_commands(&pad).contains(&egui::ViewportCommand::Fullscreen(true)));
    pad.buttons
        .send(PadEvent {
            button: A,
            pressed: false,
        })
        .unwrap();
    pad.harness
        .input_mut()
        .viewports
        .get_mut(&egui::ViewportId::ROOT)
        .unwrap()
        .fullscreen = Some(true);
    pad.harness.step();
    pad.buttons
        .send(PadEvent {
            button: B,
            pressed: true,
        })
        .unwrap();
    pad.harness.step();
    assert!(pad.app().app().is_some());
    assert!(!window_commands(&pad).contains(&egui::ViewportCommand::Fullscreen(false)));
    pad.buttons
        .send(PadEvent {
            button: B,
            pressed: false,
        })
        .unwrap();
    pad.harness.step();
    pad.buttons
        .send(PadEvent {
            button: B,
            pressed: true,
        })
        .unwrap();
    pad.harness.step();
    assert!(pad.app().app().is_none());
    assert!(window_commands(&pad).contains(&egui::ViewportCommand::Fullscreen(false)));
}

#[test]
fn a_on_a_file_opens_the_same_menu_as_start() {
    let mut pad = Pad::new(one_file("notes.txt"));
    pad.press(A);
    let targets = pad.item_popup().unwrap().targets.clone();
    assert_eq!(targets, [pad.path("notes.txt")]);
    assert!(pad.app().app().is_none());
    pad.press(B);
    pad.press(Start);
    assert_eq!(pad.item_popup().unwrap().targets, targets);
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
    let cut = pad.harness.get_by_label("Cut").rect();
    let edit = pad.harness.get_by_label("Edit").rect();
    let delete = pad.harness.get_by_label("Delete").rect();
    assert!((cut.left() - delete.left()).abs() < 1.0);
    assert!((edit.right() - delete.right()).abs() < 1.0);
    pad.presses(&[Down, Down, Up, Right, A]);
    let Some(EmbeddedApp::Name(name)) = pad.app().app() else {
        panic!("the aligned navigation should reach Compress");
    };
    assert!(matches!(
        name.purpose,
        crate::embedded::Purpose::Compress { .. }
    ));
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
        app.entries.iter().any(|e| e.name == "aardvark.txt")
    });
    assert_eq!(pad.selected_name(), "beta");
}

#[test]
fn up_from_the_top_row_reaches_cancel_and_stops_the_job() {
    use crate::files::jobs::{Job, Jobs};
    let mut pad = Pad::new(folders);
    pad.press(Up);
    assert_eq!(pad.app().focus, Focus::Grid);
    let mut jobs = Jobs::without_worker();
    for name in ["alpha", "beta"] {
        jobs.submit(Job::Delete(vec![pad.path(name)]));
    }
    pad.harness.state_mut().jobs = jobs;
    pad.harness.run_steps(2);
    pad.settle();
    pad.press(Up);
    assert_eq!(pad.app().focus, Focus::Jobs);
    assert!(pad.harness.query_by_label("Cancel all").is_some());
    pad.press(Right);
    assert_eq!(pad.app().highlighted().0, "Cancel all");
    pad.press(Left);
    pad.press(A);
    let status = pad.app().jobs.status().unwrap().text;
    assert_eq!(status, "Stopping: Deleting alpha… (+1 queued)");
    pad.press(Down);
    assert_eq!(pad.app().focus, Focus::Grid);
}

#[test]
fn leaving_the_folder_or_opening_an_app_closes_the_zoom_popup() {
    let mut pad = Pad::new(folders);
    pad.go_to_sidebar_row_from_root(2);
    pad.press(A);
    assert!(pad.zoom_popup_open());
    let home = pad.path("beta");
    pad.harness.state_mut().open(home, None);
    assert!(!pad.zoom_popup_open());

    pad.harness
        .state_mut()
        .show_overlay(Overlay::Zoom(ZoomPopup::new()));
    let cwd = pad.app().cwd.clone();
    pad.harness
        .state_mut()
        .open_app(EmbeddedApp::Name(crate::embedded::NameApp::create(
            cwd, true,
        )));
    assert!(!pad.zoom_popup_open());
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
    assert_eq!(pad.app().cwd, pad.home.path());

    std::thread::sleep(Duration::from_millis(200));
    pad.harness.run_steps(2);
    assert_eq!(pad.app().shown_path(), alpha);
    assert_eq!(pad.app().highlighted().0, "Loading…");
    assert!(pad.harness.query_by_label("beta").is_none());

    pad.settle();
    assert_eq!(pad.app().cwd, alpha);
    assert!(pad.harness.query_by_label("note.txt").is_some());
    assert_eq!(pad.app().shown_path(), alpha);
}

#[test]
fn back_while_a_folder_loads_goes_up_from_the_folder_being_loaded() {
    let mut pad = Pad::new(folders);
    pad.press(A);
    assert_eq!(pad.app().cwd, pad.path("alpha"));
    let ctx = pad.harness.ctx.clone();
    pad.harness.state_mut().lister = crate::files::listing::Lister::spawn_with(ctx, slow_listing);
    let note = pad.path("alpha/note.txt");
    pad.harness
        .state_mut()
        .open(pad.home.path().join("beta"), None);
    std::thread::sleep(Duration::from_millis(200));
    pad.harness.run_steps(2);
    assert!(pad.app().loading().is_some());
    pad.press(B);
    assert_eq!(pad.app().cwd, pad.home.path());
    assert_eq!(pad.selected_name(), "beta");
    assert!(note.exists());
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
    assert_eq!(pad.app().cwd, pad.path("beta"));
    assert_eq!(pad.app().focus, Focus::Sidebar);
}

#[test]
fn the_old_folder_vanishing_doesnt_cancel_a_navigation_in_flight() {
    let mut pad = Pad::new(folders);
    pad.press(A);
    assert_eq!(pad.app().cwd, pad.path("alpha"));
    let ctx = pad.harness.ctx.clone();
    pad.harness.state_mut().lister = crate::files::listing::Lister::spawn_with(ctx, slow_listing);
    pad.harness
        .state_mut()
        .open(pad.home.path().join("beta"), None);
    fs::remove_dir_all(pad.path("alpha")).unwrap();
    pad.harness.state_mut().reload();
    pad.settle();
    assert_eq!(pad.app().cwd, pad.path("beta"));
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
    assert!(pad.harness.query_by_label("Make executable").is_some());
    assert!(pad.harness.query_by_label("Add to Steam").is_none());
    let index = |pad: &Pad, label: &str| {
        let popup = pad.item_popup().unwrap();
        popup.labels().iter().position(|l| *l == label).unwrap()
    };
    for _ in 0..index(&pad, "Make executable") {
        pad.press(Right);
    }
    pad.press(A);
    assert_eq!(
        pad.notice().as_deref(),
        Some("Made Game.AppImage executable")
    );
    assert!(crate::files::ops::is_executable(&pad.path("Game.AppImage")));

    pad.press(Start);
    pad.harness.run_steps(3);
    assert!(pad.harness.query_by_label("Make executable").is_none());
    assert_eq!(index(&pad, "Add to Steam"), 0);
    pad.press(A);
    assert_eq!(
        pad.notice().as_deref(),
        Some("Asked Steam to add Game.AppImage")
    );
    let url = pad.path(".steam-url");
    pad.until("the fake steam to run", |_| url.exists());
    std::thread::sleep(Duration::from_millis(50));
    assert!(
        fs::read_to_string(&url)
            .unwrap()
            .starts_with("steam://addnonsteamgame/%2F")
    );

    pad.press(Right);
    pad.press(Start);
    pad.harness.run_steps(3);
    assert_eq!(pad.selected_name(), "notes.txt");
    assert!(pad.harness.query_by_label("Make executable").is_none());
    assert!(pad.harness.query_by_label("Add to Steam").is_none());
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
    assert!(pad.harness.query_by_label("Add to Steam").is_none());
    assert!(pad.harness.query_by_label("Make executable").is_none());
}

fn password_prompt(pad: &Pad) -> Option<(bool, Option<String>)> {
    match pad.app().app() {
        Some(EmbeddedApp::Name(name)) => match &name.purpose {
            crate::embedded::Purpose::Password { reveal, .. } => {
                Some((*reveal, name.error.clone()))
            }
            _ => None,
        },
        _ => None,
    }
}

fn type_password(pad: &mut Pad, text: &str) {
    if let Some(EmbeddedApp::Name(name)) = pad.harness.state_mut().app_mut() {
        name.text = text.to_owned();
    }
}

#[test]
fn a_locked_archive_asks_for_its_password_until_it_is_right() {
    use std::io::Write;
    let mut pad = Pad::new(|home| {
        let options = zip::write::SimpleFileOptions::default()
            .with_aes_encryption(zip::AesMode::Aes256, "hunter2");
        let mut zip = zip::ZipWriter::new(fs::File::create(home.join("secret.zip")).unwrap());
        zip.start_file("a.txt", options).unwrap();
        zip.write_all(b"hidden").unwrap();
        zip.finish().unwrap();
    });
    let archive = pad.path("secret.zip");
    let into = pad.home.path().to_path_buf();
    pad.harness
        .state_mut()
        .jobs
        .submit(crate::files::jobs::Job::Extract {
            archives: vec![archive],
            into,
            conflict: crate::files::ops::Conflict::Fail,
            password: None,
        });
    pad.until("the password prompt", |app| app.app().is_some());
    assert_eq!(password_prompt(&pad), Some((false, None)));

    pad.presses(&[B, Right, A]);
    assert_eq!(password_prompt(&pad), Some((true, None)));
    pad.presses(&[Left, Left]);

    type_password(&mut pad, "nope");
    pad.press(A);
    pad.until("the prompt to come back", |app| {
        app.app().is_some() && !app.jobs.is_busy()
    });
    assert_eq!(
        password_prompt(&pad),
        Some((false, Some("Wrong password, try again".to_owned())))
    );
    assert!(!pad.path("secret").exists());

    type_password(&mut pad, "hunter2");
    pad.press(A);
    pad.until("the extraction", |app| {
        app.app().is_none() && !app.jobs.is_busy() && app.notice.is_some()
    });
    assert_eq!(
        fs::read_to_string(pad.path("secret/a.txt")).unwrap(),
        "hidden"
    );
}
