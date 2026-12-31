use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rstest::rstest;

use super::{Closing, Control, Disk, Draft, Editor, Error, Files, Loaded, MAX_SIZE, Outcome};
use crate::embedded::Quit;

fn open_on(path: &Path, disk: Arc<dyn Disk>) -> Editor {
    Editor::open_on(path, "file".into(), disk, Arc::new(|| {}))
}

fn finish(editor: &mut Editor) -> Option<Outcome> {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut last = None;
    while editor.busy() {
        assert!(Instant::now() < deadline, "the editor's job never finished");
        if let Some(outcome) = editor.poll() {
            last = Some(outcome);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    last
}

fn open(path: &Path) -> Editor {
    let mut editor = open_on(path, Arc::new(Files));
    assert_eq!(finish(&mut editor), Some(Outcome::Opened));
    editor
}

fn save(editor: &mut Editor) -> Option<Outcome> {
    assert_eq!(editor.run(Control::Save), Outcome::Stay);
    finish(editor)
}

#[derive(Default)]
struct Gate {
    load: Option<Mutex<Receiver<()>>>,
    write: Option<Mutex<Receiver<()>>>,
    writes: AtomicUsize,
}

impl Gate {
    fn on_load() -> (Arc<Self>, Sender<()>) {
        let (release, held) = mpsc::channel();
        let gate = Self {
            load: Some(Mutex::new(held)),
            ..Self::default()
        };
        (Arc::new(gate), release)
    }

    fn on_write() -> (Arc<Self>, Sender<()>) {
        let (release, held) = mpsc::channel();
        let gate = Self {
            write: Some(Mutex::new(held)),
            ..Self::default()
        };
        (Arc::new(gate), release)
    }

    fn writes(&self) -> usize {
        self.writes.load(Ordering::SeqCst)
    }
}

fn wait(held: Option<&Mutex<Receiver<()>>>) {
    if let Some(held) = held {
        let _ = held.lock().unwrap().recv();
    }
}

impl Disk for Gate {
    fn load(&self, path: &Path, name: &str) -> Result<Loaded, Error> {
        wait(self.load.as_ref());
        super::load(path, name)
    }

    fn write(&self, draft: &Draft) -> Result<(), Error> {
        self.writes.fetch_add(1, Ordering::SeqCst);
        wait(self.write.as_ref());
        super::write(draft)
    }
}

fn held_save(dir: &Path) -> (Editor, Arc<Gate>, Sender<()>) {
    let path = dir.join("notes.txt");
    fs::write(&path, "saved").unwrap();
    let (gate, release) = Gate::on_write();
    let mut editor = open_on(&path, gate.clone());
    assert_eq!(finish(&mut editor), Some(Outcome::Opened));
    editor.text.push_str(" and more");
    (editor, gate, release)
}

#[test]
fn opening_waits_on_the_worker_and_close_drops_it() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("notes.txt");
    fs::write(&path, "hello\n").unwrap();
    let (gate, release) = Gate::on_load();
    let mut editor = open_on(&path, gate);
    assert_eq!(editor.controls(), [Control::Close]);
    assert!(!editor.typing());
    assert!(editor.title().contains("opening"), "{}", editor.title());
    assert!(!editor.is_dirty());
    assert_eq!(editor.poll(), None);
    assert_eq!(
        editor.back(),
        Outcome::Close {
            closing: Closing::Screen,
            saved: None
        }
    );
    drop(editor);
    release.send(()).unwrap();

    let (gate, release) = Gate::on_load();
    let mut editor = open_on(&path, gate);
    release.send(()).unwrap();
    assert_eq!(finish(&mut editor), Some(Outcome::Opened));
    assert_eq!(editor.text, "hello\n");
    assert!(editor.typing());
    assert!(!editor.is_dirty());
    assert_eq!(
        editor.controls(),
        [Control::Save, Control::Close, Control::Keyboard]
    );
}

#[test]
fn a_file_that_cant_be_opened_comes_back_as_unopened() {
    let tmp = tempfile::tempdir().unwrap();
    let mut editor = open_on(&tmp.path().join("gone.txt"), Arc::new(Files));
    let Some(Outcome::Unopened(why)) = finish(&mut editor) else {
        panic!("a missing file opened");
    };
    assert!(why.contains("No such file"), "{why}");
}

#[test]
fn a_save_in_flight_keeps_later_edits_unsaved() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut editor, _gate, release) = held_save(tmp.path());
    assert_eq!(editor.run(Control::Save), Outcome::Stay);
    assert!(editor.title().contains("saving"), "{}", editor.title());
    editor.text.push_str(" later");
    assert_eq!(editor.poll(), None);
    release.send(()).unwrap();
    assert_eq!(
        finish(&mut editor),
        Some(Outcome::Saved("Saved file".into()))
    );
    assert_eq!(
        fs::read_to_string(tmp.path().join("notes.txt")).unwrap(),
        "saved and more"
    );
    assert!(editor.is_dirty());
    assert!(!editor.title().contains("saving"));
    release.send(()).unwrap();
    assert_eq!(save(&mut editor), Some(Outcome::Saved("Saved file".into())));
    assert_eq!(
        fs::read_to_string(tmp.path().join("notes.txt")).unwrap(),
        "saved and more later"
    );
}

#[test]
fn repeated_save_writes_once() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut editor, gate, release) = held_save(tmp.path());
    for _ in 0..3 {
        assert_eq!(editor.run(Control::Save), Outcome::Stay);
    }
    for _ in 0..3 {
        release.send(()).unwrap();
    }
    assert_eq!(
        finish(&mut editor),
        Some(Outcome::Saved("Saved file".into()))
    );
    assert_eq!(gate.writes(), 1);
    assert_eq!(
        fs::read_to_string(tmp.path().join("notes.txt")).unwrap(),
        "saved and more"
    );
}

#[test]
fn a_save_that_fails_in_flight_keeps_the_draft_and_the_question() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut editor, _gate, release) = held_save(tmp.path());
    assert_eq!(editor.run(Control::Close), Outcome::Asked);
    assert_eq!(editor.run(Control::Save), Outcome::Stay);
    assert_eq!(editor.question().as_deref(), Some("Saving file…"));
    let path = tmp.path().join("notes.txt");
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    release.send(()).unwrap();
    let Some(Outcome::Failed(why)) = finish(&mut editor) else {
        panic!("the save didn't fail");
    };
    assert!(why.starts_with("Couldn't save file"), "{why}");
    assert_eq!(editor.text, "saved and more");
    assert!(editor.is_dirty());
    assert_eq!(
        editor.controls(),
        [Control::Save, Control::Discard, Control::Cancel]
    );
    assert_eq!(
        editor.question().as_deref(),
        Some("Save the changes to file?")
    );
    assert_eq!(
        editor.run(Control::Discard),
        Outcome::Close {
            closing: Closing::Screen,
            saved: None
        }
    );
}

#[test]
fn a_close_or_quit_finishes_only_after_its_save_succeeds() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut editor, _gate, release) = held_save(tmp.path());
    assert_eq!(editor.run(Control::Close), Outcome::Asked);
    assert_eq!(editor.run(Control::Save), Outcome::Stay);
    assert_eq!(
        editor.run(Control::Discard),
        Outcome::Busy("Still saving file".into())
    );
    let Quit::Asked(why) = editor.quit() else {
        panic!("quitting during a save didn't wait for it");
    };
    assert!(why.contains("quits once"), "{why}");
    assert_eq!(editor.poll(), None);
    release.send(()).unwrap();
    assert_eq!(
        finish(&mut editor),
        Some(Outcome::Close {
            closing: Closing::Quit,
            saved: Some("Saved file".into())
        })
    );

    let (mut editor, _gate, release) = held_save(tmp.path());
    assert_eq!(editor.run(Control::Save), Outcome::Stay);
    assert_eq!(editor.run(Control::Close), Outcome::Asked);
    assert_eq!(editor.question().as_deref(), Some("Saving file…"));
    assert_eq!(
        editor.controls(),
        [Control::Save, Control::Discard, Control::Cancel]
    );
    assert!(!editor.typing());
    release.send(()).unwrap();
    assert_eq!(
        finish(&mut editor),
        Some(Outcome::Close {
            closing: Closing::Screen,
            saved: Some("Saved file".into())
        })
    );

    let (mut editor, _gate, release) = held_save(tmp.path());
    assert_eq!(editor.run(Control::Save), Outcome::Stay);
    editor.text.push_str(" later");
    assert_eq!(
        editor.run(Control::Save),
        Outcome::Busy("Still saving file".into())
    );
    assert_eq!(editor.run(Control::Close), Outcome::Asked);
    assert_eq!(
        editor.question().as_deref(),
        Some("Save the changes to file?")
    );
    assert!(matches!(editor.quit(), Quit::Asked(why) if why.contains("before quitting")));
    release.send(()).unwrap();
    assert_eq!(finish(&mut editor), Some(Outcome::Asked));
    assert_eq!(
        editor.question().as_deref(),
        Some("Save the changes to file?")
    );
    assert!(editor.is_dirty());

    let (mut editor, _gate, release) = held_save(tmp.path());
    assert_eq!(editor.run(Control::Save), Outcome::Stay);
    assert_eq!(editor.back(), Outcome::Asked);
    assert_eq!(editor.back(), Outcome::Resumed);
    assert!(editor.typing());
    release.send(()).unwrap();
    assert_eq!(
        finish(&mut editor),
        Some(Outcome::Saved("Saved file".into()))
    );
}

#[test]
fn a_failed_quit_save_stays_open_and_discard_still_quits() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut editor, _gate, release) = held_save(tmp.path());
    assert_eq!(editor.run(Control::Close), Outcome::Asked);
    assert_eq!(editor.run(Control::Save), Outcome::Stay);
    assert!(matches!(editor.quit(), Quit::Asked(_)));
    let path = tmp.path().join("notes.txt");
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    release.send(()).unwrap();
    assert!(matches!(finish(&mut editor), Some(Outcome::Failed(_))));
    assert_eq!(
        editor.question().as_deref(),
        Some("Save the changes to file?")
    );
    assert_eq!(
        editor.run(Control::Discard),
        Outcome::Close {
            closing: Closing::Quit,
            saved: None
        }
    );
}

#[test]
fn crlf_files_are_edited_with_lf_and_saved_with_crlf() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("dos.txt");
    fs::write(&path, "one\r\ntwo\r\n").unwrap();
    let mut editor = open(&path);
    assert_eq!(editor.text, "one\ntwo\n");
    editor.text.push_str("three\n");
    assert!(editor.is_dirty());
    assert_eq!(save(&mut editor), Some(Outcome::Saved("Saved file".into())));
    assert!(!editor.is_dirty());
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "one\r\ntwo\r\nthree\r\n"
    );
    editor.text.push_str("four\n");
    assert_eq!(save(&mut editor), Some(Outcome::Saved("Saved file".into())));
    fs::write(&path, "one\r\nchanged\r\n").unwrap();
    editor.text.push_str("five\n");
    assert_eq!(save(&mut editor), Some(Outcome::Asked));
    assert_eq!(fs::read_to_string(&path).unwrap(), "one\r\nchanged\r\n");
}

#[test]
fn saving_an_unchanged_file_leaves_what_another_program_wrote() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("notes.txt");
    fs::write(&path, "original").unwrap();
    let gate = Arc::new(Gate::default());
    let mut editor = open_on(&path, gate.clone());
    assert_eq!(finish(&mut editor), Some(Outcome::Opened));
    fs::write(&path, "new external contents").unwrap();
    assert_eq!(
        editor.run(Control::Save),
        Outcome::Saved("No changes to save in file".into())
    );
    assert_eq!(gate.writes(), 0);
    assert_eq!(fs::read_to_string(&path).unwrap(), "new external contents");
}

fn changed_elsewhere(dir: &Path) -> (Editor, PathBuf) {
    let path = dir.join("notes.txt");
    fs::write(&path, "original").unwrap();
    let mut editor = open(&path);
    editor.text.push_str(" and mine");
    fs::write(&path, "theirs").unwrap();
    (editor, path)
}

#[test]
fn a_file_changed_elsewhere_asks_before_saving_and_cancel_keeps_the_draft() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut editor, path) = changed_elsewhere(tmp.path());
    assert_eq!(save(&mut editor), Some(Outcome::Asked));
    assert_eq!(fs::read_to_string(&path).unwrap(), "theirs");
    assert_eq!(
        editor.controls(),
        [Control::Cancel, Control::Reload, Control::Overwrite]
    );
    assert!(!editor.typing());
    assert_eq!(
        editor.question().as_deref(),
        Some(
            "file was changed by another program. Reload it and lose your changes, or overwrite it?"
        )
    );
    assert_eq!(editor.back(), Outcome::Resumed);
    assert_eq!(editor.text, "original and mine");
    assert!(editor.is_dirty() && editor.typing());
    assert_eq!(
        editor.controls(),
        [Control::Save, Control::Close, Control::Keyboard]
    );
    assert_eq!(save(&mut editor), Some(Outcome::Asked));
    assert_eq!(fs::read_to_string(&path).unwrap(), "theirs");
}

#[test]
fn overwrite_writes_the_draft_and_later_saves_check_against_it() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut editor, path) = changed_elsewhere(tmp.path());
    assert_eq!(save(&mut editor), Some(Outcome::Asked));
    assert_eq!(editor.run(Control::Overwrite), Outcome::Resumed);
    assert_eq!(
        finish(&mut editor),
        Some(Outcome::Saved("Saved file".into()))
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "original and mine");
    assert!(!editor.is_dirty());
    editor.text.push_str(" again");
    assert_eq!(save(&mut editor), Some(Outcome::Saved("Saved file".into())));
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "original and mine again"
    );
}

#[test]
fn reload_takes_the_new_contents_and_later_saves_check_against_them() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut editor, path) = changed_elsewhere(tmp.path());
    assert_eq!(save(&mut editor), Some(Outcome::Asked));
    assert_eq!(editor.run(Control::Reload), Outcome::Asked);
    assert!(editor.shown(), "a reload keeps the editor on screen");
    assert!(!editor.is_dirty());
    assert_eq!(
        finish(&mut editor),
        Some(Outcome::Reloaded("Reloaded file".into()))
    );
    assert_eq!(editor.text, "theirs");
    assert!(!editor.is_dirty() && editor.typing());
    editor.text.push_str(" and mine");
    assert_eq!(save(&mut editor), Some(Outcome::Saved("Saved file".into())));
    assert_eq!(fs::read_to_string(&path).unwrap(), "theirs and mine");
}

#[test]
fn quitting_during_the_conflict_question_asks_for_its_answer() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut editor, path) = changed_elsewhere(tmp.path());
    assert_eq!(save(&mut editor), Some(Outcome::Asked));
    assert!(
        matches!(editor.quit(), Quit::Asked(why) if why == "Reload or overwrite file before quitting")
    );
    assert_eq!(editor.run(Control::Overwrite), Outcome::Resumed);
    assert_eq!(
        finish(&mut editor),
        Some(Outcome::Saved("Saved file".into()))
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "original and mine");
}

#[rstest]
#[case::overwrite(Control::Overwrite, "saved and more later", true)]
#[case::reload(Control::Reload, "theirs", false)]
fn a_conflict_found_by_a_save_in_flight_answers_for_the_latest_text(
    #[case] answer: Control,
    #[case] on_disk: &str,
    #[case] writes_again: bool,
) {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("notes.txt");
    let (mut editor, gate, release) = held_save(tmp.path());
    assert_eq!(editor.run(Control::Save), Outcome::Stay);
    editor.text.push_str(" later");
    fs::write(&path, "theirs").unwrap();
    release.send(()).unwrap();
    assert_eq!(finish(&mut editor), Some(Outcome::Asked));
    assert_eq!(fs::read_to_string(&path).unwrap(), "theirs");
    if writes_again {
        release.send(()).unwrap();
    }
    editor.run(answer);
    finish(&mut editor);
    assert_eq!(fs::read_to_string(&path).unwrap(), on_disk);
    assert_eq!(editor.text, on_disk);
    assert!(!editor.is_dirty());
    assert_eq!(gate.writes(), if writes_again { 2 } else { 1 });
}

#[rstest]
#[case::close(Closing::Screen)]
#[case::quit(Closing::Quit)]
fn closing_over_a_file_changed_elsewhere_asks_and_cancel_stays(#[case] closing: Closing) {
    let tmp = tempfile::tempdir().unwrap();
    let (mut editor, path) = changed_elsewhere(tmp.path());
    match closing {
        Closing::Screen => assert_eq!(editor.run(Control::Close), Outcome::Asked),
        Closing::Quit => assert!(matches!(editor.quit(), Quit::Asked(_))),
    }
    assert_eq!(save(&mut editor), Some(Outcome::Asked));
    assert_eq!(
        editor.controls(),
        [Control::Cancel, Control::Reload, Control::Overwrite]
    );
    assert_eq!(editor.run(Control::Cancel), Outcome::Resumed);
    assert_eq!(fs::read_to_string(&path).unwrap(), "theirs");
    assert_eq!(
        editor.controls(),
        [Control::Save, Control::Close, Control::Keyboard]
    );
    assert!(editor.is_dirty());

    match closing {
        Closing::Screen => assert_eq!(editor.run(Control::Close), Outcome::Asked),
        Closing::Quit => assert!(matches!(editor.quit(), Quit::Asked(_))),
    }
    assert_eq!(save(&mut editor), Some(Outcome::Asked));
    assert_eq!(editor.run(Control::Overwrite), Outcome::Asked);
    assert_eq!(
        finish(&mut editor),
        Some(Outcome::Close {
            closing,
            saved: Some("Saved file".into())
        })
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "original and mine");
}

#[test]
fn mixed_line_endings_are_kept_as_they_are() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("mixed.txt");
    fs::write(&path, "one\r\ntwo\nthree").unwrap();
    let mut editor = open(&path);
    assert_eq!(editor.text, "one\r\ntwo\nthree");
    editor.text.push('!');
    assert_eq!(save(&mut editor), Some(Outcome::Saved("Saved file".into())));
    assert_eq!(fs::read_to_string(&path).unwrap(), "one\r\ntwo\nthree!");
}

#[test]
fn saving_keeps_permissions_and_follows_symlinks() {
    let tmp = tempfile::tempdir().unwrap();
    let target = tmp.path().join("script.sh");
    fs::write(&target, "echo hi\n").unwrap();
    fs::set_permissions(&target, fs::Permissions::from_mode(0o750)).unwrap();
    let link = tmp.path().join("link.sh");
    symlink(&target, &link).unwrap();
    let mut editor = open(&link);
    editor.text.push_str("echo bye\n");
    assert_eq!(save(&mut editor), Some(Outcome::Saved("Saved file".into())));
    assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_eq!(fs::read_to_string(&target).unwrap(), "echo hi\necho bye\n");
    let mode = fs::metadata(&target).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o750);
    assert!(!tmp.path().join("script.sh.filepad-part").exists());
}

#[test]
fn read_only_files_are_never_replaced() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("locked.txt");
    fs::write(&path, "original").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();
    let mut editor = open(&path);
    if fs::metadata("/proc/self").unwrap().uid() == 0 {
        eprintln!("skipped: root can write to read-only files");
        return;
    }
    assert!(editor.read_only);
    assert!(editor.title().contains("read-only"));
    editor.text.push_str(" changed");
    assert_eq!(
        save(&mut editor),
        Some(Outcome::Failed("file is read-only".into()))
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "original");
}

#[test]
fn binary_and_oversized_files_are_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let binary = tmp.path().join("binary");
    fs::write(&binary, [0xff, 0xfe, 0x00]).unwrap();
    let big = tmp.path().join("big.txt");
    fs::write(&big, "x".repeat(usize::try_from(MAX_SIZE).unwrap() + 1)).unwrap();
    let refused = |path: &Path| super::load(path, "name").err().unwrap();
    assert!(matches!(refused(&binary), Error::NotText(_)));
    assert!(matches!(refused(&big), Error::TooLarge(_)));
    assert!(matches!(refused(tmp.path()), Error::NotAFile(_)));
}

fn edited(dir: &Path) -> Editor {
    let path = dir.join("notes.txt");
    fs::write(&path, "saved").unwrap();
    let mut editor = open(&path);
    editor.text.push_str(" and more");
    editor
}

#[test]
fn closing_a_clean_editor_or_quitting_it_needs_no_question() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("notes.txt");
    fs::write(&path, "saved").unwrap();
    let mut editor = open(&path);
    assert!(matches!(editor.quit(), Quit::Allowed));
    assert!(editor.typing());
    assert_eq!(
        editor.run(Control::Close),
        Outcome::Close {
            closing: Closing::Screen,
            saved: None
        }
    );
    assert_eq!(
        editor.back(),
        Outcome::Close {
            closing: Closing::Screen,
            saved: None
        }
    );
}

#[test]
fn close_asks_about_unsaved_changes_and_cancel_goes_back_to_editing() {
    let tmp = tempfile::tempdir().unwrap();
    let mut editor = edited(tmp.path());
    assert_eq!(editor.back(), Outcome::Asked);
    assert!(!editor.typing());
    assert_eq!(
        editor.controls(),
        [Control::Save, Control::Discard, Control::Cancel]
    );
    assert_eq!(
        editor.question().as_deref(),
        Some("Save the changes to file?")
    );
    assert_eq!(editor.back(), Outcome::Resumed);
    assert!(editor.typing());
    assert_eq!(
        editor.controls(),
        [Control::Save, Control::Close, Control::Keyboard]
    );
    assert_eq!(editor.question(), None);
    assert_eq!(editor.text, "saved and more");
    assert_eq!(editor.run(Control::Close), Outcome::Asked);
    assert_eq!(editor.run(Control::Cancel), Outcome::Resumed);
    assert!(editor.is_dirty());
}

#[test]
fn save_and_discard_finish_the_close_or_the_quit_that_asked() {
    let tmp = tempfile::tempdir().unwrap();
    let mut editor = edited(tmp.path());
    let Quit::Asked(why) = editor.quit() else {
        panic!("quitting with unsaved changes didn't ask");
    };
    assert_eq!(why, "Save or discard the changes to file before quitting");
    assert_eq!(
        editor.run(Control::Discard),
        Outcome::Close {
            closing: Closing::Quit,
            saved: None
        }
    );
    assert_eq!(
        fs::read_to_string(tmp.path().join("notes.txt")).unwrap(),
        "saved"
    );

    let mut editor = edited(tmp.path());
    assert_eq!(editor.run(Control::Close), Outcome::Asked);
    assert_eq!(
        save(&mut editor),
        Some(Outcome::Close {
            closing: Closing::Screen,
            saved: Some("Saved file".into())
        })
    );
    assert_eq!(
        fs::read_to_string(tmp.path().join("notes.txt")).unwrap(),
        "saved and more"
    );

    let mut editor = edited(tmp.path());
    assert_eq!(editor.run(Control::Close), Outcome::Asked);
    assert!(matches!(editor.quit(), Quit::Asked(_)));
    assert_eq!(
        save(&mut editor),
        Some(Outcome::Close {
            closing: Closing::Quit,
            saved: Some("Saved file".into())
        })
    );
}

#[test]
fn saving_while_editing_stays_open() {
    let tmp = tempfile::tempdir().unwrap();
    let mut editor = edited(tmp.path());
    assert_eq!(save(&mut editor), Some(Outcome::Saved("Saved file".into())));
    assert!(editor.typing());
    assert!(!editor.is_dirty());
}

#[test]
fn a_failed_save_keeps_the_draft_and_the_question() {
    let tmp = tempfile::tempdir().unwrap();
    let mut editor = edited(tmp.path());
    assert!(matches!(editor.quit(), Quit::Asked(_)));
    fs::set_permissions(
        tmp.path().join("notes.txt"),
        fs::Permissions::from_mode(0o444),
    )
    .unwrap();
    assert_eq!(
        save(&mut editor),
        Some(Outcome::Failed("file is read-only".into()))
    );
    assert!(!editor.typing());
    assert_eq!(editor.text, "saved and more");
    assert!(editor.is_dirty());
    assert_eq!(
        editor.run(Control::Discard),
        Outcome::Close {
            closing: Closing::Quit,
            saved: None
        }
    );
}

#[test]
fn an_editor_that_couldnt_open_offers_only_close_and_never_saves() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("blob");
    fs::write(&path, [0xff, 0xfe, 0x00]).unwrap();
    let gate = Arc::new(Gate::default());
    let mut editor = open_on(&path, gate.clone());
    assert!(matches!(finish(&mut editor), Some(Outcome::Unopened(_))));
    assert_eq!(editor.controls(), [Control::Close]);
    assert!(!editor.typing());
    assert_eq!(editor.run(Control::Save), Outcome::Stay);
    assert_eq!(editor.poll(), None);
    assert_eq!(gate.writes(), 0);
    assert_eq!(fs::read(&path).unwrap(), [0xff, 0xfe, 0x00]);
}

#[test]
fn closing_or_quitting_after_undoing_back_to_the_saved_text_waits_for_the_save() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut editor, _gate, release) = held_save(tmp.path());
    assert_eq!(editor.run(Control::Save), Outcome::Stay);
    editor.text = "saved".into();
    assert!(editor.is_dirty());
    assert_eq!(editor.run(Control::Close), Outcome::Asked);
    assert_eq!(editor.run(Control::Cancel), Outcome::Resumed);
    assert!(matches!(editor.quit(), Quit::Asked(_)));
    release.send(()).unwrap();
    assert_eq!(finish(&mut editor), Some(Outcome::Asked));
    assert_eq!(
        fs::read_to_string(tmp.path().join("notes.txt")).unwrap(),
        "saved and more"
    );
    assert!(editor.is_dirty());
}

#[test]
fn the_conflict_marks_reload_as_a_warning_and_overwrite_as_a_danger() {
    use crate::ui::widgets::Ink;
    let tmp = tempfile::tempdir().unwrap();
    let (mut editor, _) = changed_elsewhere(tmp.path());
    assert_eq!(editor.question_ink(), Ink::Plain);
    assert_eq!(save(&mut editor), Some(Outcome::Asked));
    let inks: Vec<Ink> = editor.controls().iter().map(|c| c.button().ink).collect();
    assert_eq!(inks, [Ink::Plain, Ink::Warn, Ink::Danger]);
    assert_eq!(editor.question_ink(), Ink::Warn);
    assert_eq!(editor.back(), Outcome::Resumed);
    assert_eq!(editor.question_ink(), Ink::Plain);
    assert_eq!(Control::Discard.button().ink, Ink::Plain);
}
