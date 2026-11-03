use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::{Error, Finished, Job, Jobs, guarded};
use crate::files::ops::Conflict;

fn finish(jobs: &mut Jobs) -> Vec<Result<String, Error>> {
    finished(jobs).into_iter().map(|done| done.result).collect()
}

fn finished(jobs: &mut Jobs) -> Vec<Finished> {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let results = jobs.poll();
        if !results.is_empty() {
            return results;
        }
        assert!(Instant::now() < deadline, "the job never finished");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_copy_job_runs_in_the_background_and_reports_back() {
    let tmp = tempfile::tempdir().unwrap();
    let from = tmp.path().join("a.txt");
    fs::write(&from, "alpha").unwrap();
    let to = tmp.path().join("b.txt");
    let mut jobs = Jobs::spawn(egui::Context::default());
    jobs.submit(Job::Copy {
        pairs: vec![(from.clone(), to.clone())],
        conflict: Conflict::Fail,
    });
    assert!(jobs.is_busy());
    assert!(jobs.is_pending(&from));
    let results = finish(&mut jobs);
    assert!(matches!(results.as_slice(), [Ok(_)]), "{results:?}");
    assert_eq!(fs::read_to_string(&to).unwrap(), "alpha");
    assert!(!jobs.is_busy());
}

#[test]
fn a_failing_job_reports_an_error() {
    let tmp = tempfile::tempdir().unwrap();
    let missing = tmp.path().join("missing");
    let mut jobs = Jobs::spawn(egui::Context::default());
    jobs.submit(Job::Copy {
        pairs: vec![(missing, tmp.path().join("to"))],
        conflict: Conflict::Fail,
    });
    let results = finish(&mut jobs);
    let [Err(err @ Error::Copy { source, .. })] = results.as_slice() else {
        panic!("{results:?}");
    };
    assert_eq!(source.kind(), std::io::ErrorKind::NotFound);
    assert!(err.to_string().starts_with("Couldn't copy missing: "));
}

#[test]
fn delete_removes_folders_with_their_contents() {
    let tmp = tempfile::tempdir().unwrap();
    let folder: PathBuf = tmp.path().join("folder");
    fs::create_dir_all(folder.join("sub")).unwrap();
    fs::write(folder.join("sub/file"), "x").unwrap();
    let mut jobs = Jobs::spawn(egui::Context::default());
    jobs.submit(Job::Delete(vec![folder.clone()]));
    let results = finish(&mut jobs);
    assert!(matches!(results.as_slice(), [Ok(_)]), "{results:?}");
    assert!(!folder.exists());
}

#[test]
fn a_copy_with_rename_picks_a_free_name_and_says_so() {
    let tmp = tempfile::tempdir().unwrap();
    let from = tmp.path().join("a.txt");
    fs::write(&from, "alpha").unwrap();
    let mut jobs = Jobs::spawn(egui::Context::default());
    jobs.submit(Job::Copy {
        pairs: vec![(from.clone(), from.clone())],
        conflict: Conflict::Rename,
    });
    let results = finish(&mut jobs);
    assert!(
        matches!(results.as_slice(), [Ok(text)] if text.ends_with("as a (2).txt")),
        "{results:?}"
    );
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
fn a_job_that_panics_finishes_with_an_error_instead_of_killing_the_worker() {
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
fn anything_inside_or_around_a_job_counts_as_pending() {
    let tmp = tempfile::tempdir().unwrap();
    let docs = tmp.path().join("Docs");
    let mut jobs = Jobs::spawn(egui::Context::default());
    jobs.submit(Job::Delete(vec![docs.clone()]));
    assert!(jobs.is_pending(&docs));
    assert!(jobs.is_pending(&docs.join("notes.txt")));
    assert!(jobs.is_pending(tmp.path()));
    assert!(!jobs.is_pending(&tmp.path().join("Docsets")));
    assert!(!jobs.is_pending(&tmp.path().join("Music")));

    assert!(jobs.is_inside_pending(&docs.join("sub")));
    assert!(!jobs.is_inside_pending(tmp.path()));
}

#[test]
fn a_claimed_path_stays_pending_until_its_job_finishes() {
    let (submit, _jobs) = std::sync::mpsc::channel();
    let (events_tx, events) = std::sync::mpsc::channel();
    let mut jobs = Jobs {
        submit,
        events,
        pending: vec![super::Pending {
            paths: vec![PathBuf::from("/a/photos.zip")],
            text: "Extracting".into(),
            cancel: std::sync::Arc::default(),
        }],
        progress: None,
    };
    let folder = PathBuf::from("/a/photos (2)");
    assert!(!jobs.is_pending(&folder.join("x.jpg")));
    events_tx
        .send(super::Event::Claimed(folder.clone()))
        .unwrap();
    jobs.poll();
    assert!(jobs.is_pending(&folder.join("x.jpg")));
    assert!(jobs.is_inside_pending(&folder));
    assert!(!jobs.is_pending(&PathBuf::from("/a/other")));
    events_tx
        .send(super::Event::Finished(Finished {
            result: Ok(String::new()),
            locked: Vec::new(),
        }))
        .unwrap();
    jobs.poll();
    assert!(!jobs.is_pending(&folder));
}

#[test]
fn cancel_all_stops_the_running_job_and_drops_the_queued_ones() {
    let tmp = tempfile::tempdir().unwrap();
    let from = tmp.path().join("big.bin");
    fs::write(&from, vec![7u8; 32 << 20]).unwrap();
    let mut jobs = Jobs::spawn(egui::Context::default());
    for name in ["one.bin", "two.bin"] {
        jobs.submit(Job::Copy {
            pairs: vec![(from.clone(), tmp.path().join(name))],
            conflict: Conflict::Fail,
        });
    }
    assert_eq!(jobs.queued(), 1);
    jobs.cancel_all();
    assert!(
        jobs.status()
            .unwrap()
            .text
            .starts_with("Stopping: Copying big.bin")
    );
    let mut results = Vec::new();
    while results.len() < 2 {
        results.extend(finish(&mut jobs));
    }
    for result in &results {
        let Err(err @ Error::Cancelled(_)) = result else {
            panic!("{results:?}");
        };
        assert_eq!(err.to_string(), "Cancelled copying big.bin");
    }
    assert!(!tmp.path().join("one.bin").exists());
    assert!(!tmp.path().join("two.bin").exists());
    assert!(!jobs.is_busy());
}

#[test]
fn paste_with_rename_claims_the_free_name_before_writing_it() {
    let tmp = tempfile::tempdir().unwrap();
    let from = tmp.path().join("src/photo.jpg");
    fs::create_dir(tmp.path().join("src")).unwrap();
    fs::write(&from, "new").unwrap();
    let to = tmp.path().join("photo.jpg");
    fs::write(&to, "old").unwrap();
    for job in [
        Job::Copy {
            pairs: vec![(from.clone(), to.clone())],
            conflict: Conflict::Rename,
        },
        Job::Move {
            pairs: vec![(from.clone(), to.clone())],
            conflict: Conflict::Rename,
        },
    ] {
        let mut claimed = Vec::new();
        job.run(
            &mut |path| claimed.push((path.to_path_buf(), path.exists())),
            &mut |_, _| Ok(()),
            &mut Vec::new(),
        )
        .unwrap();
        let free = tmp.path().join("photo (2).jpg");
        assert_eq!(claimed, [(free.clone(), false)]);
        if from.exists() {
            fs::remove_file(&free).unwrap();
        }
    }
}

fn locked_zip(path: &std::path::Path, password: &str) {
    use std::io::Write;
    let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
    let options = zip::write::SimpleFileOptions::default()
        .with_aes_encryption(zip::AesMode::Aes256, password);
    zip.start_file("secret.txt", options).unwrap();
    zip.write_all(b"hidden").unwrap();
    zip.finish().unwrap();
}

#[test]
fn a_locked_archive_comes_back_for_a_password_instead_of_failing() {
    let tmp = tempfile::tempdir().unwrap();
    let locked = tmp.path().join("locked.zip");
    locked_zip(&locked, "hunter2");
    let open = tmp.path().join("open.zip");
    let mut zip = zip::ZipWriter::new(fs::File::create(&open).unwrap());
    zip.start_file("a.txt", zip::write::SimpleFileOptions::default())
        .unwrap();
    std::io::Write::write_all(&mut zip, b"alpha").unwrap();
    zip.finish().unwrap();

    let mut jobs = Jobs::spawn(egui::Context::default());
    jobs.submit(Job::Extract {
        archives: vec![locked.clone(), open],
        into: tmp.path().to_path_buf(),
        conflict: Conflict::Fail,
        password: None,
    });
    let [done] = finished(&mut jobs).try_into().ok().unwrap();
    assert!(
        matches!(&done.result, Ok(text) if text == "Extracted open.zip into open"),
        "{:?}",
        done.result
    );
    let [asked] = done.locked.as_slice() else {
        panic!("expected one locked archive");
    };
    assert_eq!(asked.archive, locked);
    assert!(!asked.wrong);

    jobs.submit(Job::Extract {
        archives: vec![locked.clone()],
        into: tmp.path().to_path_buf(),
        conflict: Conflict::Fail,
        password: Some("nope".to_owned()),
    });
    let [done] = finished(&mut jobs).try_into().ok().unwrap();
    assert!(matches!(&done.result, Ok(text) if text.is_empty()));
    assert!(done.locked[0].wrong);

    jobs.submit(Job::Extract {
        archives: vec![locked],
        into: tmp.path().to_path_buf(),
        conflict: Conflict::Fail,
        password: Some("hunter2".to_owned()),
    });
    let [done] = finished(&mut jobs).try_into().ok().unwrap();
    assert!(done.result.is_ok() && done.locked.is_empty());
    assert_eq!(
        fs::read_to_string(tmp.path().join("locked/secret.txt")).unwrap(),
        "hidden"
    );
}
