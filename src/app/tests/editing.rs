use super::*;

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
    assert!(open_editor(&pad).typing());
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
fn the_conflict_question_shows_as_a_warning_with_overwrite_in_red() {
    let mut pad = Pad::new(folders);
    conflict(&mut pad, b"theirs\n");
    pad.harness.run_steps(2);
    let visuals = pad.harness.ctx.global_style().visuals.clone();
    let color = |wanted: &str| {
        pad.harness
            .output()
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.job.text == wanted => {
                    Some(text.galley.job.sections[0].format.color)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("{wanted} wasn't drawn"))
    };
    assert_eq!(color("Reload"), crate::ui::widgets::WARN);
    assert_eq!(color("Overwrite"), visuals.error_fg_color);
    assert_eq!(
        color(
            "note.txt was changed by another program. Reload it and lose your changes, or overwrite it?"
        ),
        crate::ui::widgets::WARN
    );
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
    assert!(!open_editor(&pad).is_dirty());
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

fn open_editor(pad: &Pad) -> &crate::embedded::editor::Editor {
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
    assert!(open_editor(&pad).is_dirty());
    undo(&mut pad);
    assert!(
        !open_editor(&pad).is_dirty(),
        "undo didn't restore the file"
    );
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
    assert_eq!(open_editor(&pad).path, pad.path("alpha/other.txt"));
    undo(&mut pad);
    assert_eq!(open_editor(&pad).path, pad.path("alpha/other.txt"));
    assert!(!open_editor(&pad).is_dirty());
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
        self::open_editor(&pad).question().as_deref(),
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
    assert!(open_editor(&pad).opening());
    assert_eq!(
        open_editor(&pad).controls(),
        [crate::embedded::editor::Control::Close]
    );
    assert_eq!(open_editor(&pad).title(), "Edit · note.txt · opening");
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
