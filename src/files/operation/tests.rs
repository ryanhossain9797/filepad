use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::task::guarded;
use super::{Error, Event, Operation, State, Task};
use crate::files::ops::Conflict;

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
fn a_partly_failed_extract_reads_as_before() {
    let failed = |name: &str| Error::Extract {
        name: name.to_owned(),
        source: crate::files::archive::Error::Unreadable("Zip", "bad header".to_owned()),
    };
    let some = |more| Error::SomeExtracted {
        done: 2,
        total: 4,
        first: Box::new(failed("b.zip")),
        more,
    };
    assert_eq!(
        some(0).to_string(),
        "Extracted 2 of 4. Couldn't extract b.zip: not a readable Zip archive (bad header)"
    );
    assert!(
        some(1)
            .to_string()
            .ends_with("(bad header) (+1 more failed)")
    );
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

#[test]
fn cancel_stops_a_copy_and_removes_what_it_partly_wrote() {
    let tmp = tempfile::tempdir().unwrap();
    let from = tmp.path().join("big.bin");
    fs::write(&from, vec![7u8; 64 << 20]).unwrap();
    let operation = Operation::Copy {
        pairs: vec![(from, tmp.path().join("one.bin"))],
        conflict: Conflict::Fail,
    };
    let task = Task::start(operation, egui::Context::default());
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
    assert_eq!(err.to_string(), "Cancelled copying big.bin");
    assert!(!tmp.path().join("one.bin").exists());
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
    let skipped = State::Skipped("Extracted with its first part".to_owned());
    assert_eq!(
        ran.states,
        [State::As("multivol".to_owned()), skipped.clone(), skipped]
    );
    assert!(tmp.path().join("multivol").is_dir());
}

#[test]
fn a_later_rar_part_alone_says_to_extract_the_first() {
    let tmp = tempfile::tempdir().unwrap();
    let parts = rar_parts(tmp.path());
    let ran = run(
        Operation::Extract {
            archives: vec![parts[1].clone()],
            into: tmp.path().to_path_buf(),
            conflict: Conflict::Fail,
        },
        vec![],
    );
    let err = ran.result.unwrap_err().to_string();
    assert!(err.contains("extract its first part instead"), "{err}");
}
