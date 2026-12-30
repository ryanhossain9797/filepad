use std::io::Write;
use std::thread::JoinHandle;

use super::*;
use crate::embedded::mover::{Mover, Phase};
use crate::files::operation::{Operation, State};
use crate::files::ops::Conflict;
use crate::platform::inhibit::Inhibitor;

fn mover(pad: &Pad) -> Option<&Mover> {
    match pad.app().app() {
        Some(EmbeddedApp::Mover(mover)) => Some(mover),
        _ => None,
    }
}

fn slow_tar(home: &Path) {
    let made = std::process::Command::new("mkfifo")
        .arg(home.join("slow.tar"))
        .status()
        .unwrap();
    assert!(made.success());
}

fn extract(pad: &mut Pad, archive: &str) {
    let operation = Operation::Extract {
        archives: vec![pad.path(archive)],
        into: pad.home.path().to_path_buf(),
        conflict: Conflict::Fail,
    };
    pad.harness.state_mut().start(operation);
}

fn release(pad: &Pad, bytes: Vec<u8>) -> JoinHandle<()> {
    let fifo = pad.path("slow.tar");
    std::thread::spawn(move || {
        let mut writer = fs::OpenOptions::new().write(true).open(fifo).unwrap();
        writer.write_all(&bytes).unwrap();
    })
}

fn a_tar() -> Vec<u8> {
    let mut builder = tar::Builder::new(Vec::new());
    let mut header = tar::Header::new_gnu();
    header.set_size(5);
    header.set_mode(0o644);
    header.set_cksum();
    builder
        .append_data(&mut header, "a.txt", &b"alpha"[..])
        .unwrap();
    builder.into_inner().unwrap()
}

fn until_shown(pad: &mut Pad) {
    pad.until(
        "the Mover to show",
        |app| matches!(app.app(), Some(EmbeddedApp::Mover(mover)) if mover.shown()),
    );
    pad.harness.run_steps(2);
}

fn until_ended(pad: &mut Pad) {
    pad.until(
        "the task to end",
        |app| matches!(app.app(), Some(EmbeddedApp::Mover(mover)) if !mover.working()),
    );
    pad.harness.run_steps(2);
}

#[test]
fn paste_runs_in_the_mover_and_comes_back_with_the_message_and_selection() {
    let mut pad = Pad::new(folders);
    pad.presses(&[A, Start, Right, A]);
    assert!(pad.app().staged.is_some());
    assert!(pad.app().app().is_none());
    pad.presses(&[B, Right, A, Right, Right, Right, A]);
    let tile = pad.app().grid_sel;
    pad.press(A);
    pad.until("the paste", |app| {
        app.app().is_none() && app.notice.is_some()
    });
    pad.settle();
    assert_eq!(pad.notice().as_deref(), Some("Copied note.txt"));
    assert_eq!(pad.app().browser.cwd(), pad.path("beta"));
    assert_eq!(pad.app().grid_sel, tile);
    assert!(
        pad.app()
            .browser
            .entries()
            .iter()
            .any(|e| e.name == "note.txt")
    );
}

#[test]
fn a_quick_task_never_shows_the_mover() {
    let mut pad = Pad::new(folders);
    let beta = pad.path("beta");
    pad.harness
        .state_mut()
        .start(Operation::Delete(vec![beta.clone()]));
    pad.harness.step();
    assert!(mover(&pad).is_none_or(|mover| !mover.shown()));
    assert!(pad.harness.query_by_label("Home").is_some());
    pad.until("the delete", |app| {
        app.app().is_none() && app.notice.is_some()
    });
    assert_eq!(pad.notice().as_deref(), Some("Deleted beta"));
    assert!(!beta.exists());
}

#[test]
fn cancel_asks_first_and_then_shows_what_wasnt_done() {
    let mut pad = Pad::new(slow_tar);
    let (inhibit, held) = Inhibitor::recording();
    pad.harness.state_mut().inhibit = Some(inhibit);
    let browsing = (pad.app().focus, pad.selected_name());
    extract(&mut pad, "slow.tar");
    until_shown(&mut pad);
    assert_eq!(held.try_iter().collect::<Vec<_>>(), [true]);
    assert_eq!(mover(&pad).unwrap().title, "Extracting slow.tar");

    pad.presses(&[Down, Right, Left]);
    assert_eq!((pad.app().focus, pad.selected_name()), browsing);
    pad.press(B);
    assert!(matches!(mover(&pad).unwrap().phase, Phase::Confirming));
    assert_eq!(
        mover(&pad).unwrap().question().as_deref(),
        Some("Stop extracting? What's already done stays done")
    );
    pad.press(B);
    assert!(matches!(mover(&pad).unwrap().phase, Phase::Running));
    pad.presses(&[A, A]);
    assert!(
        matches!(mover(&pad).unwrap().phase, Phase::Running),
        "Keep going is focused first"
    );
    pad.presses(&[A, Right, A]);
    assert!(matches!(mover(&pad).unwrap().phase, Phase::Stopping));

    let writer = release(&pad, a_tar());
    until_ended(&mut pad);
    writer.join().unwrap();
    let mover = mover(&pad).unwrap();
    assert!(matches!(&mover.phase, Phase::Ended(why) if why == "Cancelled extracting slow.tar"));
    assert_eq!(mover.items[0].1, State::Waiting);
    assert_eq!(held.try_iter().collect::<Vec<_>>(), [false]);
    assert!(!pad.path("slow").exists());
    assert!(!pad.path("slow.tar.filepad-part").exists());
    pad.press(A);
    assert!(pad.app().app().is_none());
}

#[test]
fn a_failure_stays_on_the_mover_with_each_items_state() {
    let mut pad = Pad::new(slow_tar);
    let (inhibit, held) = Inhibitor::recording();
    pad.harness.state_mut().inhibit = Some(inhibit);
    extract(&mut pad, "slow.tar");
    until_shown(&mut pad);
    let writer = release(&pad, vec![1; 600]);
    until_ended(&mut pad);
    writer.join().unwrap();
    let mover = mover(&pad).unwrap();
    assert!(
        matches!(&mover.phase, Phase::Ended(why) if why.starts_with("Couldn't extract slow.tar"))
    );
    assert!(matches!(mover.items[0].1, State::Failed(_)));
    assert_eq!(held.try_iter().collect::<Vec<_>>(), [true, false]);
    assert!(pad.harness.query_by_label("Close").is_some());
    pad.press(B);
    assert!(pad.app().app().is_none());
}

fn password_prompt(pad: &Pad) -> Option<(bool, Option<String>)> {
    match &mover(pad)?.phase {
        Phase::Asking(name) => Some((name.revealed(), name.error.clone())),
        _ => None,
    }
}

fn type_password(pad: &mut Pad, text: &str) {
    if let Some(EmbeddedApp::Mover(mover)) = pad.harness.state_mut().app_mut()
        && let Some(name) = mover.asking()
    {
        name.text = text.to_owned();
    }
}

fn secret_zip(home: &Path) {
    let options = zip::write::SimpleFileOptions::default()
        .with_aes_encryption(zip::AesMode::Aes256, "hunter2");
    let mut zip = zip::ZipWriter::new(fs::File::create(home.join("secret.zip")).unwrap());
    zip.start_file("a.txt", options).unwrap();
    zip.write_all(b"hidden").unwrap();
    zip.finish().unwrap();
}

fn until_asked(pad: &mut Pad) {
    pad.until(
        "the password prompt",
        |app| matches!(app.app(), Some(EmbeddedApp::Mover(mover)) if mover.is_asking()),
    );
    pad.harness.run_steps(2);
}

#[test]
fn a_locked_archive_is_asked_about_inside_the_mover_until_the_password_is_right() {
    let mut pad = Pad::new(secret_zip);
    extract(&mut pad, "secret.zip");
    until_asked(&mut pad);
    assert_eq!(password_prompt(&pad), Some((false, None)));
    assert!(pad.app().keyboard_shown());

    pad.presses(&[B, Right, A]);
    assert_eq!(password_prompt(&pad), Some((true, None)));
    pad.presses(&[Left, Left]);

    type_password(&mut pad, "nope");
    pad.press(A);
    pad.until("the prompt to come back", |app| {
        matches!(app.app(), Some(EmbeddedApp::Mover(mover))
            if matches!(&mover.phase, Phase::Asking(name) if name.error.is_some()))
    });
    assert_eq!(
        password_prompt(&pad),
        Some((false, Some("Wrong password, try again".to_owned())))
    );
    assert!(!pad.path("secret").exists());

    type_password(&mut pad, "hunter2");
    pad.press(A);
    pad.until("the extraction", |app| {
        app.app().is_none() && app.notice.is_some()
    });
    assert_eq!(
        pad.notice().as_deref(),
        Some("Extracted secret.zip into secret")
    );
    assert_eq!(
        fs::read_to_string(pad.path("secret/a.txt")).unwrap(),
        "hidden"
    );
}

#[test]
fn enter_on_the_keyboard_tries_the_password_like_extract() {
    let mut pad = Pad::new(secret_zip);
    extract(&mut pad, "secret.zip");
    until_asked(&mut pad);
    type_password(&mut pad, "hunter2");
    pad.presses(&[Right; 10]);
    pad.press(A);
    pad.until("the extraction", |app| {
        app.app().is_none() && app.notice.is_some()
    });
    assert_eq!(
        pad.notice().as_deref(),
        Some("Extracted secret.zip into secret")
    );
}

#[test]
fn skip_leaves_a_locked_archive_out() {
    let mut pad = Pad::new(secret_zip);
    extract(&mut pad, "secret.zip");
    until_asked(&mut pad);
    pad.presses(&[B, B]);
    pad.until("the task to finish", |app| {
        app.app().is_none() && app.notice.is_some()
    });
    assert_eq!(
        pad.notice().as_deref(),
        Some("Nothing extracted (1 left out without a password)")
    );
    assert!(!pad.path("secret").exists());
}

fn cut_note_into_beta(pad: &mut Pad) {
    pad.presses(&[A, Start]);
    pad.pick("Cut");
    pad.press(A);
    assert!(pad.app().staged.is_some());
    pad.presses(&[B, Right, A]);
    assert_eq!(pad.app().browser.cwd(), pad.path("beta"));
    pad.go_to_action(Action::Clipboard);
    pad.press(A);
    assert!(pad.stage_popup_open());
}

#[test]
fn a_refused_paste_keeps_the_cut_and_says_why_in_the_top_bar() {
    let mut pad = Pad::new(|home| {
        folders(home);
        fs::write(home.join("beta/note.txt"), "kept").unwrap();
    });
    cut_note_into_beta(&mut pad);
    pad.presses(&[Right, A]);
    pad.until("the refusal", |app| {
        app.app().is_none() && app.notice.is_some()
    });
    assert_eq!(
        pad.notice().as_deref(),
        Some("Something called note.txt is already here")
    );
    assert!(pad.app().notice.as_ref().unwrap().is_error);
    assert!(
        pad.app()
            .staged
            .as_ref()
            .is_some_and(|s| s.op == crate::app::staging::StageOp::Cut)
    );
    assert!(pad.path("alpha/note.txt").exists());
    assert_eq!(
        fs::read_to_string(pad.path("beta/note.txt")).unwrap(),
        "kept"
    );
}

#[test]
fn a_moved_cut_leaves_the_clipboard_empty() {
    let mut pad = Pad::new(folders);
    cut_note_into_beta(&mut pad);
    pad.press(A);
    pad.until("the move", |app| {
        app.app().is_none() && app.notice.is_some()
    });
    assert_eq!(pad.notice().as_deref(), Some("Moved note.txt"));
    assert!(pad.app().staged.is_none());
    assert!(!pad.path("alpha/note.txt").exists());
    assert!(pad.path("beta/note.txt").exists());
}

#[test]
fn a_paste_lands_where_it_was_confirmed() {
    let mut pad = Pad::new(folders);
    pad.presses(&[A, Start]);
    pad.pick("Copy");
    pad.presses(&[A, B, Right, A]);
    pad.go_to_action(Action::Clipboard);
    pad.press(A);
    assert!(pad.stage_popup_open());
    for pressed in [true, false] {
        pad.buttons.send(PadEvent { button: A, pressed }).unwrap();
        pad.harness.step();
    }
    let alpha = pad.path("alpha");
    pad.harness.state_mut().open(alpha, None);
    pad.until("the paste", |app| {
        app.app().is_none() && app.notice.is_some()
    });
    assert_eq!(
        fs::read_to_string(pad.path("beta/note.txt")).unwrap(),
        "hello\n"
    );
    assert_eq!(fs::read_dir(pad.path("alpha")).unwrap().count(), 1);
}

#[rstest::rstest]
#[case::first_item_fails("a.txt", true)]
#[case::second_item_fails_after_the_first_moved("b.txt", false)]
fn a_cut_stays_staged_only_until_something_has_moved(#[case] blocked: &str, #[case] kept: bool) {
    let mut pad = Pad::new(|home| {
        fs::create_dir_all(home.join("alpha")).unwrap();
        fs::write(home.join("alpha/a.txt"), "a").unwrap();
        fs::write(home.join("alpha/b.txt"), "b").unwrap();
        fs::create_dir_all(home.join("beta").join(blocked)).unwrap();
    });
    pad.press(A);
    let alpha = pad.path("alpha");
    assert_eq!(pad.app().browser.cwd(), alpha);
    let items: Vec<_> = pad
        .app()
        .browser
        .entries()
        .iter()
        .filter(|e| e.name == "a.txt" || e.name == "b.txt")
        .cloned()
        .collect();
    assert_eq!(items.len(), 2);
    pad.harness.state_mut().staged = Some(crate::app::staging::Staged {
        op: crate::app::staging::StageOp::Cut,
        from_dir: alpha.clone(),
        from_resolved: alpha,
        items,
    });
    pad.presses(&[B, Right, A]);
    assert_eq!(pad.app().browser.cwd(), pad.path("beta"));
    pad.go_to_action(Action::Clipboard);
    pad.press(A);
    assert!(pad.stage_popup_open());
    pad.press(A);
    until_ended(&mut pad);
    assert_eq!(pad.app().staged.is_some(), kept);
    assert_eq!(pad.path("beta/a.txt").is_file(), !kept);
    assert!(pad.path("alpha/b.txt").is_file());
}

#[test]
fn a_cut_folder_merge_that_fails_partway_unstages_and_says_part_of_it_moved() {
    let mut pad = Pad::new(|home| {
        let from = home.join("alpha/other");
        fs::create_dir_all(&from).unwrap();
        for i in 0..10 {
            fs::write(from.join(format!("{i}.txt")), i.to_string()).unwrap();
        }
        let last = fs::read_dir(&from)
            .unwrap()
            .last()
            .unwrap()
            .unwrap()
            .file_name();
        fs::create_dir_all(home.join("beta/other").join(last)).unwrap();
    });
    let alpha = pad.path("alpha");
    let alpha_dir = alpha.clone();
    let other = pad.path("alpha/other");
    pad.harness.state_mut().staged = Some(crate::app::staging::Staged {
        op: crate::app::staging::StageOp::Cut,
        from_dir: alpha.clone(),
        from_resolved: alpha,
        items: crate::files::entries::load_dir(&alpha_dir)
            .unwrap()
            .into_iter()
            .filter(|e| e.path == other)
            .collect(),
    });
    assert_eq!(pad.selected_name(), "alpha");
    pad.presses(&[Right, A]);
    assert_eq!(pad.app().browser.cwd(), pad.path("beta"));
    pad.go_to_action(Action::Clipboard);
    pad.press(A);
    assert!(pad.stage_popup_open());
    pad.press(A);
    until_ended(&mut pad);
    let mover = mover(&pad).unwrap();
    assert!(
        matches!(&mover.phase, Phase::Ended(why) if why.starts_with("Couldn't move other after part of it had moved"))
    );
    assert!(pad.app().staged.is_none());
    assert_eq!(fs::read_dir(&other).unwrap().count(), 1);
    assert_eq!(fs::read_dir(pad.path("beta/other")).unwrap().count(), 10);
}

fn fails_unseen(pad: &mut Pad) -> std::sync::mpsc::Receiver<bool> {
    let (inhibit, held) = Inhibitor::recording();
    pad.harness.state_mut().inhibit = Some(inhibit);
    pad.harness.state_mut().wake = std::sync::Arc::new(|| {});
    extract(pad, "slow.tar");
    until_shown(pad);
    release(pad, vec![1; 600]).join().unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while std::sync::Arc::strong_count(&pad.app().wake) > 1 {
        assert!(Instant::now() < deadline, "the extract never ended");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(matches!(mover(pad).unwrap().phase, Phase::Running));
    held
}

fn logic_only(pad: &mut Pad) {
    let mut raw = egui::RawInput::default();
    raw.viewports
        .entry(egui::ViewportId::ROOT)
        .or_default()
        .minimized = Some(false);
    let ctx = pad.harness.ctx.clone();
    let _ = ctx.run_logic(&raw, |ctx| {
        eframe::App::logic(
            pad.harness.state_mut(),
            ctx,
            &mut eframe::Frame::_new_kittest(),
        );
    });
}

#[rstest::rstest]
fn a_press_in_the_frame_an_operation_fails_goes_to_cancel_not_close(
    #[values(false, true)] same_time: bool,
) {
    let mut pad = Pad::new(slow_tar);
    fails_unseen(&mut pad);
    if same_time {
        same_input_time(&mut pad);
    }
    send(&mut pad, A, true);
    send(&mut pad, A, false);
    let mover = mover(&pad).expect("the press closed the Mover before its failure was shown");
    assert!(matches!(&mover.phase, Phase::Ended(_)));
}

#[test]
fn an_operation_failing_after_the_frame_was_drawn_asks_for_another() {
    let mut pad = Pad::new(slow_tar);
    fails_unseen(&mut pad);
    pad.harness.step();
    assert!(matches!(&mover(&pad).unwrap().phase, Phase::Ended(_)));
    assert_eq!(
        pad.harness.output().viewport_output[&egui::ViewportId::ROOT].repaint_delay,
        Duration::ZERO,
        "the failure landed after the frame was drawn and asked for no other"
    );
}

#[test]
fn a_pass_without_a_frame_still_takes_the_end_and_lets_the_device_sleep() {
    let mut pad = Pad::new(slow_tar);
    let held = fails_unseen(&mut pad);
    logic_only(&mut pad);
    assert!(matches!(&mover(&pad).unwrap().phase, Phase::Ended(_)));
    assert_eq!(held.try_iter().collect::<Vec<_>>(), [true, false]);
}

#[test]
fn closing_the_window_in_the_frame_an_operation_ends_sees_it_ended() {
    let mut pad = Pad::new(slow_tar);
    fails_unseen(&mut pad);
    close_window(&mut pad);
    assert!(!window_commands(&pad).contains(&egui::ViewportCommand::CancelClose));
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
