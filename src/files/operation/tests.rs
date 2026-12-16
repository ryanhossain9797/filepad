use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::task::guarded;
use super::{Error, Event, Operation, State, Task};
use crate::files::ops::Conflict;

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}

struct Ran {
    result: Result<String, Error>,
    states: Vec<State>,
    log: Vec<String>,
}

fn run(operation: Operation, mut passwords: Vec<&str>) -> Ran {
    let mut states = vec![State::Waiting; operation.items().len()];
    let task = Task::start(operation, egui::Context::default());
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut log = Vec::new();
    loop {
        for event in task.poll() {
            match event {
                Event::Bytes { .. } => {}
                Event::Item(index, state) => {
                    log.push(format!("{index} {state:?}"));
                    states[index] = state;
                }
                Event::Password { index, wrong } => {
                    log.push(format!("{index} asked, wrong {wrong}"));
                    let answer = (!passwords.is_empty()).then(|| passwords.remove(0).to_owned());
                    task.answer(answer);
                }
                Event::Finished(result) => {
                    return Ran {
                        result,
                        states,
                        log,
                    };
                }
            }
        }
        assert!(Instant::now() < deadline, "the operation never finished");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_copy_reports_each_item_and_says_what_it_did() {
    let tmp = tempfile::tempdir().unwrap();
    let (a, b) = (tmp.path().join("a.txt"), tmp.path().join("b.txt"));
    fs::write(&a, "alpha").unwrap();
    fs::write(&b, "beta").unwrap();
    fs::create_dir(tmp.path().join("to")).unwrap();
    let operation = Operation::Copy {
        pairs: vec![
            (a.clone(), tmp.path().join("to/a.txt")),
            (b.clone(), tmp.path().join("to/b.txt")),
        ],
        conflict: Conflict::Fail,
    };
    assert_eq!(operation.title(), "Copying 2 items to to");
    let ran = run(operation, vec![]);
    assert_eq!(ran.result.unwrap(), "Copied 2 items");
    assert_eq!(ran.states, [State::Done, State::Done]);
    assert_eq!(ran.log, ["0 Working", "0 Done", "1 Working", "1 Done"]);
    assert_eq!(
        fs::read_to_string(tmp.path().join("to/b.txt")).unwrap(),
        "beta"
    );
}

#[test]
fn a_failure_marks_its_item_and_leaves_the_rest_undone() {
    let tmp = tempfile::tempdir().unwrap();
    let there = tmp.path().join("there.txt");
    fs::write(&there, "x").unwrap();
    let ran = run(
        Operation::Copy {
            pairs: vec![
                (tmp.path().join("missing"), tmp.path().join("to")),
                (there, tmp.path().join("copy.txt")),
            ],
            conflict: Conflict::Fail,
        },
        vec![],
    );
    let Err(err @ Error::Copy { source, .. }) = &ran.result else {
        panic!("{:?}", ran.result);
    };
    assert_eq!(source.kind(), std::io::ErrorKind::NotFound);
    assert!(err.to_string().starts_with("Couldn't copy missing: "));
    assert!(matches!(&ran.states[0], State::Failed(why) if *why == err.reason()));
    assert_eq!(ran.states[1], State::Waiting);
    assert!(!tmp.path().join("copy.txt").exists());
}

#[test]
fn delete_removes_folders_with_their_contents() {
    let tmp = tempfile::tempdir().unwrap();
    let folder: PathBuf = tmp.path().join("folder");
    fs::create_dir_all(folder.join("sub")).unwrap();
    fs::write(folder.join("sub/file"), "x").unwrap();
    let ran = run(Operation::Delete(vec![folder.clone()]), vec![]);
    assert_eq!(ran.result.unwrap(), "Deleted folder");
    assert_eq!(ran.states, [State::Done]);
    assert!(!folder.exists());
}

#[test]
fn a_copy_with_rename_picks_a_free_name_and_says_so() {
    let tmp = tempfile::tempdir().unwrap();
    let from = tmp.path().join("a.txt");
    fs::write(&from, "alpha").unwrap();
    let ran = run(
        Operation::Copy {
            pairs: vec![(from.clone(), from.clone())],
            conflict: Conflict::Rename,
        },
        vec![],
    );
    assert!(ran.result.unwrap().ends_with("as a (2).txt"));
    assert_eq!(ran.states, [State::As("a (2).txt".to_owned())]);
    assert_eq!(
        fs::read_to_string(tmp.path().join("a (2).txt")).unwrap(),
        "alpha"
    );
    assert_eq!(fs::read_to_string(&from).unwrap(), "alpha");
}

#[test]
fn a_partly_failed_extract_says_how_many_worked_and_why_the_first_failed() {
    let tmp = tempfile::tempdir().unwrap();
    let good = tmp.path().join("good.zip");
    let mut zip = zip::ZipWriter::new(fs::File::create(&good).unwrap());
    zip.start_file("a.txt", zip::write::SimpleFileOptions::default())
        .unwrap();
    std::io::Write::write_all(&mut zip, b"alpha").unwrap();
    zip.finish().unwrap();
    let bad = ["bad.zip", "worse.zip"].map(|name| {
        fs::write(tmp.path().join(name), "not a zip at all").unwrap();
        tmp.path().join(name)
    });
    let ran = run(
        Operation::Extract {
            archives: vec![bad[0].clone(), good, bad[1].clone()],
            into: tmp.path().to_path_buf(),
            conflict: Conflict::Fail,
        },
        vec![],
    );
    let err = ran.result.unwrap_err().to_string();
    assert!(
        err.starts_with("Extracted 1 of 3. Couldn't extract bad.zip: "),
        "{err}"
    );
    assert!(err.ends_with(" (+1 more failed)"), "{err}");
    assert!(
        matches!(&ran.states[0], State::Failed(_)),
        "{:?}",
        ran.states
    );
    assert_eq!(ran.states[1], State::As("good".to_owned()));
    assert!(
        matches!(&ran.states[2], State::Failed(_)),
        "{:?}",
        ran.states
    );
    assert_eq!(read(&tmp.path().join("good/a.txt")), "alpha");
}

#[test]
fn an_operation_that_panics_finishes_with_an_error() {
    let result = guarded("photos.zip", || panic!("a bad archive"));
    let Err(err @ Error::Crashed { .. }) = result else {
        panic!("{result:?}");
    };
    assert_eq!(
        err.to_string(),
        "Something went wrong inside Filepad while working on photos.zip, so it stopped and may have left a partial copy"
    );
    assert_eq!(guarded("x", || Ok("done".to_owned())).unwrap(), "done");
}

struct CancelAfterFirstChunk {
    cancelled: bool,
    log: Vec<String>,
}

impl super::Report for CancelAfterFirstChunk {
    fn bytes(&mut self, done: u64, _: u64) -> std::io::Result<()> {
        if done == 0 {
            return Ok(());
        }
        self.log.push(format!("{done} bytes"));
        self.cancelled = true;
        Err(std::io::Error::other(crate::files::ops::Cancelled))
    }

    fn item(&mut self, index: usize, state: State) {
        self.log.push(format!("{index} {state:?}"));
    }

    fn password(&mut self, _: usize, _: bool) -> Option<String> {
        None
    }

    fn stopped(&self) -> bool {
        self.cancelled
    }
}

#[test]
fn cancel_stops_a_copy_and_removes_what_it_partly_wrote() {
    let tmp = tempfile::tempdir().unwrap();
    let from = tmp.path().join("photos");
    fs::create_dir(&from).unwrap();
    fs::write(from.join("a.jpg"), "alpha").unwrap();
    fs::write(from.join("b.jpg"), "beta").unwrap();
    let to = tmp.path().join("copy");
    let mut report = CancelAfterFirstChunk {
        cancelled: false,
        log: Vec::new(),
    };
    let result = Operation::Copy {
        pairs: vec![(from.clone(), to.clone())],
        conflict: Conflict::Fail,
    }
    .run(&mut report);
    let Err(err @ Error::Cancelled(_)) = &result else {
        panic!("{result:?}");
    };
    assert_eq!(err.to_string(), "Cancelled copying photos");
    let [working, bytes, unfinished] = report.log.as_slice() else {
        panic!("{:?}", report.log);
    };
    assert_eq!(working, "0 Working");
    assert!(bytes.ends_with(" bytes"));
    assert_eq!(unfinished, "0 Waiting");
    assert!(!to.exists(), "the partial copy was left behind");
    assert_eq!(read(&from.join("a.jpg")), "alpha");
}

#[test]
fn a_cancelled_task_finishes_as_cancelled() {
    let tmp = tempfile::tempdir().unwrap();
    let from = tmp.path().join("a.txt");
    fs::write(&from, "alpha").unwrap();
    let task = Task::start(
        Operation::Copy {
            pairs: vec![(from, tmp.path().join("b.txt"))],
            conflict: Conflict::Fail,
        },
        egui::Context::default(),
    );
    task.cancel();
    let deadline = Instant::now() + Duration::from_secs(10);
    let result = loop {
        if let Some(Event::Finished(result)) = task
            .poll()
            .into_iter()
            .find(|e| matches!(e, Event::Finished(_)))
        {
            break result;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    };
    let Err(err @ Error::Cancelled(_)) = result else {
        panic!("{result:?}");
    };
    assert_eq!(err.to_string(), "Cancelled copying a.txt");
}

fn locked_zip(path: &Path, password: &str) {
    use std::io::Write;
    let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
    let options = zip::write::SimpleFileOptions::default()
        .with_aes_encryption(zip::AesMode::Aes256, password);
    zip.start_file("secret.txt", options).unwrap();
    zip.write_all(b"hidden").unwrap();
    zip.finish().unwrap();
}

fn locked_and_open(tmp: &Path) -> Operation {
    locked_zip(&tmp.join("locked.zip"), "hunter2");
    let mut zip = zip::ZipWriter::new(fs::File::create(tmp.join("open.zip")).unwrap());
    zip.start_file("a.txt", zip::write::SimpleFileOptions::default())
        .unwrap();
    std::io::Write::write_all(&mut zip, b"alpha").unwrap();
    zip.finish().unwrap();
    Operation::Extract {
        archives: vec![tmp.join("locked.zip"), tmp.join("open.zip")],
        into: tmp.to_path_buf(),
        conflict: Conflict::Fail,
    }
}

#[test]
fn a_locked_archive_is_asked_about_after_the_others_until_the_password_is_right() {
    let tmp = tempfile::tempdir().unwrap();
    let ran = run(locked_and_open(tmp.path()), vec!["nope", "hunter2"]);
    assert_eq!(ran.result.unwrap(), "Extracted 2 archives");
    assert_eq!(
        ran.log,
        [
            "0 Working",
            "0 Locked",
            "1 Working",
            "1 As(\"open\")",
            "0 asked, wrong false",
            "0 Working",
            "0 Locked",
            "0 asked, wrong true",
            "0 Working",
            "0 As(\"locked\")",
        ]
    );
    assert_eq!(
        fs::read_to_string(tmp.path().join("locked/secret.txt")).unwrap(),
        "hidden"
    );
}

#[test]
fn a_locked_archive_left_without_a_password_is_skipped() {
    let tmp = tempfile::tempdir().unwrap();
    let ran = run(locked_and_open(tmp.path()), vec![]);
    assert_eq!(
        ran.result.unwrap(),
        "Extracted open.zip into open (1 left out without a password)"
    );
    assert!(matches!(ran.states[0], State::Skipped(_)));
    assert!(!tmp.path().join("locked").exists());
}

struct StopAfterFirst {
    stopped: bool,
    log: Vec<String>,
}

impl super::Report for StopAfterFirst {
    fn bytes(&mut self, _: u64, _: u64) -> std::io::Result<()> {
        Ok(())
    }

    fn item(&mut self, index: usize, state: State) {
        self.stopped |= index == 0 && !matches!(state, State::Working);
        self.log.push(format!("{index} {state:?}"));
    }

    fn password(&mut self, index: usize, _: bool) -> Option<String> {
        self.log.push(format!("{index} asked"));
        None
    }

    fn stopped(&self) -> bool {
        self.stopped
    }
}

fn stopping() -> StopAfterFirst {
    StopAfterFirst {
        stopped: false,
        log: Vec::new(),
    }
}

#[test]
fn stop_takes_effect_between_items_of_a_rename_only_move() {
    let tmp = tempfile::tempdir().unwrap();
    fs::create_dir(tmp.path().join("to")).unwrap();
    let pairs = ["a", "b"].map(|n| {
        fs::write(tmp.path().join(n), n).unwrap();
        (tmp.path().join(n), tmp.path().join("to").join(n))
    });
    let mut report = stopping();
    let result = Operation::Move {
        pairs: pairs.to_vec(),
        conflict: Conflict::Fail,
    }
    .run(&mut report);
    assert!(matches!(result, Err(Error::Cancelled(_))), "{result:?}");
    assert_eq!(report.log, ["0 Working", "0 Done"]);
    assert!(tmp.path().join("to/a").exists());
    assert!(tmp.path().join("b").exists());
}

#[test]
fn stop_ends_an_extract_before_asking_for_passwords() {
    let tmp = tempfile::tempdir().unwrap();
    let mut report = stopping();
    let result = locked_and_open(tmp.path()).run(&mut report);
    assert!(matches!(result, Err(Error::Cancelled(_))), "{result:?}");
    assert_eq!(report.log, ["0 Working", "0 Locked"]);
    assert!(!tmp.path().join("open").exists());
}

fn rar_parts(tmp: &Path) -> Vec<PathBuf> {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/rar");
    (1..=3)
        .map(|n| {
            let name = format!("multivol.part{n}.rar");
            fs::copy(data.join(&name), tmp.join(&name)).unwrap();
            tmp.join(name)
        })
        .collect()
}

#[test]
fn every_part_of_a_rar_set_ticked_together_extracts_once() {
    let tmp = tempfile::tempdir().unwrap();
    let parts = rar_parts(tmp.path());
    let ran = run(
        Operation::Extract {
            archives: parts,
            into: tmp.path().to_path_buf(),
            conflict: Conflict::Fail,
        },
        vec![],
    );
    assert_eq!(
        ran.result.unwrap(),
        "Extracted multivol.part1.rar into multivol"
    );
    let skipped = State::Skipped("Part of multivol.part1.rar".to_owned());
    assert_eq!(
        ran.states,
        [State::As("multivol".to_owned()), skipped.clone(), skipped]
    );
    assert!(tmp.path().join("multivol").is_dir());
}

#[test]
fn every_volume_of_an_old_style_rar_set_ticked_together_extracts_once() {
    let tmp = tempfile::tempdir().unwrap();
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/rar");
    let volumes: Vec<PathBuf> = ["rar", "r00", "r01", "r02"]
        .iter()
        .map(|extension| {
            let name = format!("stored_multivol_rar300.{extension}");
            fs::copy(data.join(&name), tmp.path().join(&name)).unwrap();
            tmp.path().join(name)
        })
        .collect();
    let ran = run(
        Operation::Extract {
            archives: volumes,
            into: tmp.path().to_path_buf(),
            conflict: Conflict::Fail,
        },
        vec![],
    );
    assert!(ran.result.is_ok(), "{:?}", ran.result);
    let skipped = State::Skipped("Part of stored_multivol_rar300.rar".to_owned());
    assert_eq!(ran.states[1..], [skipped.clone(), skipped.clone(), skipped]);
}

#[test]
fn a_merge_that_leaves_its_source_behind_is_never_done() {
    let tmp = tempfile::tempdir().unwrap();
    let (from, to) = (tmp.path().join("from/tree"), tmp.path().join("to/tree"));
    fs::create_dir_all(&from).unwrap();
    fs::create_dir_all(&to).unwrap();
    fs::write(from.join("a"), "linked").unwrap();
    fs::hard_link(from.join("a"), to.join("a")).unwrap();
    let ran = run(
        Operation::Move {
            pairs: vec![(from.clone(), to)],
            conflict: Conflict::Overwrite,
        },
        vec![],
    );
    assert!(
        matches!(ran.result, Err(Error::Move { .. })),
        "{:?}",
        ran.result
    );
    assert!(
        matches!(ran.states[0], State::Failed(_)),
        "{:?}",
        ran.states
    );
    assert_eq!(read(&from.join("a")), "linked");
}

#[test]
fn a_special_file_skipped_on_its_own_is_never_done() {
    let tmp = tempfile::tempdir().unwrap();
    let socket = tmp.path().join("queue");
    let _listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
    fs::create_dir(tmp.path().join("to")).unwrap();
    let ran = run(
        Operation::Copy {
            pairs: vec![(socket, tmp.path().join("to/queue"))],
            conflict: Conflict::Fail,
        },
        vec![],
    );
    assert_eq!(
        ran.result.unwrap(),
        "Didn't copy queue: special files are skipped"
    );
    assert!(
        matches!(ran.states[0], State::Skipped(_)),
        "{:?}",
        ran.states
    );
}

#[test]
fn what_stayed_behind_is_noted() {
    assert_eq!(super::left_note(false), "");
    assert_eq!(super::left_note(true), " (some items stayed behind)");
}

struct StopWhileWorking {
    stopped: bool,
}

impl super::Report for StopWhileWorking {
    fn bytes(&mut self, _: u64, _: u64) -> std::io::Result<()> {
        Ok(())
    }

    fn item(&mut self, _: usize, state: State) {
        self.stopped |= matches!(state, State::Working);
    }

    fn password(&mut self, _: usize, _: bool) -> Option<String> {
        None
    }

    fn stopped(&self) -> bool {
        self.stopped
    }
}

#[test]
fn stop_takes_effect_inside_a_folder_merge() {
    let tmp = tempfile::tempdir().unwrap();
    let from = tmp.path().join("source/other");
    fs::create_dir_all(&from).unwrap();
    for i in 0..100 {
        fs::write(from.join(format!("{i}.txt")), "x").unwrap();
    }
    let to = tmp.path().join("target/other");
    fs::create_dir_all(&to).unwrap();
    let result = Operation::Move {
        pairs: vec![(from.clone(), to.clone())],
        conflict: Conflict::Overwrite,
    }
    .run(&mut StopWhileWorking { stopped: false });
    assert!(matches!(&result, Err(Error::Cancelled(_))), "{result:?}");
    assert_eq!(fs::read_dir(&from).unwrap().count(), 100);
    assert_eq!(fs::read_dir(&to).unwrap().count(), 0);
}

struct StopsWhen<F> {
    when: F,
    stopped: bool,
    log: Vec<String>,
}

impl<F: FnMut(usize, &State) -> bool> super::Report for StopsWhen<F> {
    fn bytes(&mut self, _: u64, _: u64) -> std::io::Result<()> {
        if self.stopped {
            return Err(std::io::Error::other(crate::files::ops::Cancelled));
        }
        Ok(())
    }

    fn item(&mut self, index: usize, state: State) {
        self.log.push(format!("{index} {state:?}"));
        self.stopped |= (self.when)(index, &state);
    }

    fn password(&mut self, _: usize, _: bool) -> Option<String> {
        None
    }

    fn stopped(&self) -> bool {
        self.stopped
    }
}

fn stops_when<F: FnMut(usize, &State) -> bool>(when: F) -> StopsWhen<F> {
    StopsWhen {
        when,
        stopped: false,
        log: Vec::new(),
    }
}

fn open_zip(path: &Path) {
    let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
    zip.start_file("a.txt", zip::write::SimpleFileOptions::default())
        .unwrap();
    std::io::Write::write_all(&mut zip, b"alpha").unwrap();
    zip.finish().unwrap();
}

#[test]
fn a_failure_followed_by_stop_stays_a_failure_with_its_reason() {
    let tmp = tempfile::tempdir().unwrap();
    let (a, b) = (tmp.path().join("a.txt"), tmp.path().join("b.txt"));
    fs::write(&a, "alpha").unwrap();
    fs::write(&b, "beta").unwrap();
    fs::create_dir(tmp.path().join("to")).unwrap();
    fs::write(tmp.path().join("to/b.txt"), "taken").unwrap();
    let mut report = stops_when(|_, state| matches!(state, State::Failed(_)));
    let result = Operation::Copy {
        pairs: vec![
            (a, tmp.path().join("to/a.txt")),
            (b, tmp.path().join("to/b.txt")),
        ],
        conflict: Conflict::Fail,
    }
    .run(&mut report);
    let Err(Error::Copy { source, .. }) = &result else {
        panic!("{result:?}");
    };
    assert_eq!(source.kind(), std::io::ErrorKind::AlreadyExists);
    assert!(report.stopped);
    assert_eq!(report.log[..3], ["0 Working", "0 Done", "1 Working"]);
    assert!(report.log[3].starts_with("1 Failed("), "{:?}", report.log);
    assert_eq!(read(&tmp.path().join("to/a.txt")), "alpha");
    assert_eq!(read(&tmp.path().join("to/b.txt")), "taken");
}

#[test]
fn a_success_followed_by_stop_stays_a_success() {
    let tmp = tempfile::tempdir().unwrap();
    let a = tmp.path().join("a.txt");
    fs::write(&a, "alpha").unwrap();
    let mut report = stops_when(|_, state| *state == State::Done);
    let result = Operation::Copy {
        pairs: vec![(a, tmp.path().join("b.txt"))],
        conflict: Conflict::Fail,
    }
    .run(&mut report);
    assert_eq!(result.unwrap(), "Copied a.txt");
    assert!(report.stopped);
}

#[test]
fn a_stop_after_another_archive_failed_is_still_a_stop() {
    let tmp = tempfile::tempdir().unwrap();
    fs::write(tmp.path().join("bad.zip"), "not a zip").unwrap();
    open_zip(&tmp.path().join("open.zip"));
    let mut report = stops_when(|index, state| index == 1 && *state == State::Working);
    let result = Operation::Extract {
        archives: vec![tmp.path().join("bad.zip"), tmp.path().join("open.zip")],
        into: tmp.path().to_path_buf(),
        conflict: Conflict::Fail,
    }
    .run(&mut report);
    let Err(err @ Error::Cancelled(_)) = &result else {
        panic!("{result:?}");
    };
    assert_eq!(err.to_string(), "Cancelled extracting 2 items");
    assert_eq!(
        report.log,
        [
            "0 Working",
            "0 Failed(\"not an archive Filepad can extract\")",
            "1 Working",
            "1 Waiting",
        ]
    );
    let mut left: Vec<_> = fs::read_dir(tmp.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    left.sort();
    assert_eq!(left, ["bad.zip", "open.zip"]);
}

fn release() -> crate::update::Release {
    crate::update::Release {
        version: "9.9.9".to_owned(),
        appimage: None,
        sums: None,
        signature: None,
        highlights: Vec::new(),
    }
}

#[test]
fn a_failed_update_shows_its_failure_even_after_stop() {
    let mut report = stops_when(|_, _| false);
    report.stopped = true;
    let result = super::updated(
        &release(),
        Err(crate::update::install::Error::BadChecksum),
        &mut report,
    );
    let Err(Error::Update(why)) = &result else {
        panic!("{result:?}");
    };
    assert_eq!(why, "the download doesn't match its signed checksum");
    assert_eq!(
        report.log,
        ["0 Failed(\"the download doesn't match its signed checksum\")"]
    );
}

#[test]
fn a_stopped_download_is_a_stop() {
    let mut report = stops_when(|_, _| false);
    let stopped = std::io::Error::other(crate::files::ops::Cancelled);
    let result = super::updated(
        &release(),
        Err(crate::update::install::Error::Io(stopped)),
        &mut report,
    );
    assert!(result.is_err_and(|err| err.is_cancelled()));
    assert_eq!(report.log, ["0 Waiting"]);
}

#[test]
fn stop_while_asked_for_a_password_ends_the_extract() {
    let tmp = tempfile::tempdir().unwrap();
    let task = Task::start(locked_and_open(tmp.path()), egui::Context::default());
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut states = vec![State::Waiting; 2];
    let result = 'finished: loop {
        for event in task.poll() {
            match event {
                Event::Item(index, state) => states[index] = state,
                Event::Password { .. } => task.cancel(),
                Event::Finished(result) => break 'finished result,
                Event::Bytes { .. } => {}
            }
        }
        assert!(Instant::now() < deadline, "the prompt never let go");
        std::thread::sleep(Duration::from_millis(5));
    };
    let Err(err @ Error::Cancelled(_)) = &result else {
        panic!("{result:?}");
    };
    assert_eq!(err.to_string(), "Cancelled extracting 2 items");
    assert_eq!(states[1], State::As("open".to_owned()));
    assert!(!tmp.path().join("locked").exists());
}

#[test]
fn stopping_a_compress_is_a_stop_and_leaves_no_zip() {
    let tmp = tempfile::tempdir().unwrap();
    let a = tmp.path().join("a.txt");
    fs::write(&a, "alpha").unwrap();
    let to = tmp.path().join("a.zip");
    let mut report = stops_when(|_, state| *state == State::Working);
    let result = Operation::Compress {
        items: vec![a],
        to: to.clone(),
    }
    .run(&mut report);
    let Err(err @ Error::Cancelled(_)) = &result else {
        panic!("{result:?}");
    };
    assert_eq!(err.to_string(), "Cancelled compressing a.txt");
    assert_eq!(report.log, ["0 Working", "0 Waiting"]);
    assert!(!to.exists());
}

struct StopsAfterChecks {
    checks: std::cell::Cell<usize>,
    after: usize,
}

impl super::Report for StopsAfterChecks {
    fn bytes(&mut self, _: u64, _: u64) -> std::io::Result<()> {
        Ok(())
    }

    fn item(&mut self, _: usize, _: State) {}

    fn password(&mut self, _: usize, _: bool) -> Option<String> {
        None
    }

    fn stopped(&self) -> bool {
        self.checks.set(self.checks.get() + 1);
        self.checks.get() > self.after
    }
}

#[test]
fn a_merge_stopped_partway_keeps_what_moved_and_says_it_stopped() {
    let tmp = tempfile::tempdir().unwrap();
    let from = tmp.path().join("source/other");
    fs::create_dir_all(&from).unwrap();
    for i in 0..20 {
        fs::write(from.join(format!("{i}.txt")), i.to_string()).unwrap();
    }
    let to = tmp.path().join("target/other");
    fs::create_dir_all(&to).unwrap();
    let mut report = StopsAfterChecks {
        checks: std::cell::Cell::new(0),
        after: 6,
    };
    let result = Operation::Move {
        pairs: vec![(from.clone(), to.clone())],
        conflict: Conflict::Overwrite,
    }
    .run(&mut report);
    assert!(matches!(&result, Err(Error::Cancelled(_))), "{result:?}");
    let names = |dir: &Path| -> Vec<String> {
        fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect()
    };
    let (moved, left) = (names(&to), names(&from));
    assert_eq!((moved.len(), left.len()), (5, 15));
    for name in moved {
        assert!(!left.contains(&name));
        assert_eq!(read(&to.join(&name)), name.trim_end_matches(".txt"));
    }
}

struct StopsAfterCalls {
    calls: usize,
    after: usize,
    log: Vec<String>,
}

impl super::Report for StopsAfterCalls {
    fn bytes(&mut self, _: u64, _: u64) -> std::io::Result<()> {
        self.calls += 1;
        if self.calls > self.after {
            return Err(std::io::Error::other(crate::files::ops::Cancelled));
        }
        Ok(())
    }

    fn item(&mut self, index: usize, state: State) {
        self.log.push(format!("{index} {state:?}"));
    }

    fn password(&mut self, _: usize, _: bool) -> Option<String> {
        None
    }

    fn stopped(&self) -> bool {
        self.calls > self.after
    }
}

fn tar_with_a_broken_second_header(path: &Path) {
    let mut builder = tar::Builder::new(Vec::new());
    for (name, text) in [("a.txt", "alpha"), ("b.txt", "beta")] {
        let mut header = tar::Header::new_gnu();
        header.set_size(text.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        builder
            .append_data(&mut header, name, text.as_bytes())
            .unwrap();
    }
    let mut bytes = builder.into_inner().unwrap();
    bytes[1024] ^= 0xff;
    fs::write(path, bytes).unwrap();
}

#[test]
fn a_broken_tar_header_read_before_stop_stays_a_failure() {
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("broken.tar");
    tar_with_a_broken_second_header(&archive);
    let mut report = StopsAfterCalls {
        calls: 0,
        after: 2,
        log: Vec::new(),
    };
    let result = Operation::Extract {
        archives: vec![archive],
        into: tmp.path().to_path_buf(),
        conflict: Conflict::Fail,
    }
    .run(&mut report);
    let Err(Error::Extract { source, .. }) = &result else {
        panic!("{result:?}");
    };
    let why = source.to_string();
    assert!(why.contains("checksum"), "{why}");
    assert_eq!(
        report.log,
        ["0 Working".to_owned(), format!("0 Failed({why:?})")]
    );
    let left: Vec<_> = fs::read_dir(tmp.path()).unwrap().collect();
    assert_eq!(left.len(), 1);
}
