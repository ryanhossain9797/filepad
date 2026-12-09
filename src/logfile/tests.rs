use std::fs;
use std::sync::mpsc;
use std::thread;

use log::Level;

use super::{CAP, FILE, FULL, Message, OLD, line, open, ours, without_home, write_lines};

#[test]
fn the_home_folder_reads_as_a_tilde_only_where_it_ends() {
    let home = "/home/deck";
    assert_eq!(
        without_home("/home/deck/Filepad.AppImage", home),
        "~/Filepad.AppImage"
    );
    assert_eq!(without_home("in /home/deck", home), "in ~");
    assert_eq!(without_home("/home/deck2/a", home), "/home/deck2/a");
    assert_eq!(
        without_home("/home/deck/a and /home/deck/b", home),
        "~/a and ~/b"
    );
    assert_eq!(without_home("nothing here", home), "nothing here");
}

#[test]
fn only_filepads_own_lines_are_kept() {
    assert!(ours("filepad"));
    assert!(ours("filepad::update::install"));
    assert!(!ours("filepadx"));
    assert!(!ours("winit::platform"));
}

#[test]
fn a_line_has_its_time_level_place_and_one_line_of_text() {
    assert_eq!(
        line(
            "2026-12-09T10:00:00.000Z",
            Level::Warn,
            "filepad::update",
            "first\nsecond"
        ),
        "2026-12-09T10:00:00.000Z WARN  update: first | second\n"
    );
}

#[test]
fn each_start_keeps_the_last_runs_log() {
    let dir = tempfile::tempdir().unwrap();
    let logs = dir.path().join("filepad");
    drop(open(&logs).unwrap());
    fs::write(logs.join(FILE), "first run\n").unwrap();
    drop(open(&logs).unwrap());
    assert_eq!(fs::read_to_string(logs.join(OLD)).unwrap(), "first run\n");
    assert_eq!(fs::read_to_string(logs.join(FILE)).unwrap(), "");
}

#[test]
fn writing_stops_at_the_cap_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let file = open(dir.path()).unwrap();
    let (sender, receiver) = mpsc::channel();
    let writer = thread::spawn(move || write_lines(file, &receiver));
    let text = format!("{}\n", "x".repeat(1023));
    for _ in 0..1100 {
        sender.send(Message::Line(text.clone())).unwrap();
    }
    let (done, wait) = mpsc::sync_channel(1);
    sender.send(Message::Flush(done)).unwrap();
    wait.recv().unwrap();
    drop(sender);
    writer.join().unwrap();
    let written = fs::read_to_string(dir.path().join(FILE)).unwrap();
    assert!(written.len() as u64 <= CAP, "{}", written.len());
    assert!(written.ends_with(FULL));
    assert_eq!(written.matches(FULL).count(), 1);
}
