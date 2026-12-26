use std::collections::HashMap;
use std::fs;
use std::io::{self, Cursor, Read};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use minisign::KeyPair;
use sha2::{Digest, Sha256};

use std::sync::Arc;

use super::{
    Error, Fetch, checksum, crashed, install, is_appimage, reporter, self_check, verified,
};
use crate::files::ops;
use crate::update::{Asset, Release, appimage_name};
use crate::worker::{Message, Outbox, Stop};

struct Served(HashMap<String, Vec<u8>>);

impl Fetch for Served {
    fn open(&self, url: &str) -> Result<(Box<dyn Read>, Option<u64>), Error> {
        let bytes = self
            .0
            .get(url)
            .cloned()
            .ok_or_else(|| Error::Download(format!("{url} not found")))?;
        let length = bytes.len() as u64;
        Ok((Box::new(Cursor::new(bytes)), Some(length)))
    }
}

#[derive(Default)]
struct Seen {
    bytes: Vec<(u64, u64)>,
    stop: bool,
}

impl Seen {
    fn progress(&mut self, done: u64, total: u64) -> io::Result<()> {
        self.bytes.push((done, total));
        if self.stop {
            return Err(io::Error::other(ops::Cancelled));
        }
        Ok(())
    }
}

struct Signer {
    keys: KeyPair,
    public: String,
}

impl Signer {
    fn new() -> Self {
        let keys = KeyPair::generate_unencrypted_keypair().unwrap();
        let public = keys.pk.to_box().unwrap().into_string();
        Self { keys, public }
    }

    fn sign(&self, data: &[u8], comment: &str) -> Vec<u8> {
        minisign::sign(None, &self.keys.sk, Cursor::new(data), Some(comment), None)
            .unwrap()
            .into_string()
            .into_bytes()
    }
}

fn sums_for(appimage: &[u8]) -> Vec<u8> {
    let hash = Sha256::digest(appimage)
        .iter()
        .fold(String::new(), |hex, b| hex + &format!("{b:02x}"));
    format!(
        "{}  SHA256SUMS.other\n{hash}  {}\n",
        "0".repeat(64),
        appimage_name()
    )
    .into_bytes()
}

fn release(size: u64) -> Release {
    let asset = |url: &str| {
        Some(Asset {
            url: url.to_owned(),
            size,
        })
    };
    Release {
        version: "9.9.9".to_owned(),
        appimage: asset("app"),
        sums: asset("sums"),
        signature: asset("sig"),
        highlights: Vec::new(),
    }
}

fn served(appimage: &[u8], sums: Vec<u8>, signature: Vec<u8>) -> Served {
    Served(HashMap::from([
        ("app".to_owned(), appimage.to_vec()),
        ("sums".to_owned(), sums),
        ("sig".to_owned(), signature),
    ]))
}

#[test]
fn only_the_release_key_and_this_release_pass() {
    let signer = Signer::new();
    let sums = b"abc  Filepad-x86_64.AppImage\n";
    let good = signer.sign(sums, "Filepad v9.9.9");
    assert!(verified(sums, &good, &[&signer.public], "9.9.9").is_ok());
    assert!(matches!(
        verified(sums, &good, &[&Signer::new().public], "9.9.9"),
        Err(Error::BadSignature)
    ));
    assert!(
        verified(
            sums,
            &good,
            &[&Signer::new().public, &signer.public],
            "9.9.9"
        )
        .is_ok()
    );
    assert!(matches!(
        verified(
            b"abd  Filepad-x86_64.AppImage\n",
            &good,
            &[&signer.public],
            "9.9.9"
        ),
        Err(Error::BadSignature)
    ));
    assert!(matches!(
        verified(sums, &good, &[&signer.public], "9.9.10"),
        Err(Error::WrongRelease(comment)) if comment == "Filepad v9.9.9"
    ));
    assert!(matches!(
        verified(sums, b"not a signature", &[&signer.public], "9.9.9"),
        Err(Error::BadSignature)
    ));
}

#[test]
fn the_shipped_key_is_a_minisign_public_key() {
    for key in super::KEYS {
        assert!(minisign_verify::PublicKey::decode(key).is_ok());
    }
}

#[test]
fn checksums_are_found_by_exact_name() {
    let hash = "ab".repeat(32);
    let sums = format!(
        "{}  Filepad-x86_64.AppImage.zsync\n{hash} *Filepad-x86_64.AppImage\n",
        "cd".repeat(32)
    );
    assert_eq!(checksum(&sums, "Filepad-x86_64.AppImage"), Some([0xab; 32]));
    assert_eq!(checksum(&sums, "Filepad.AppImage"), None);
    assert_eq!(
        checksum("xyz  Filepad-x86_64.AppImage", "Filepad-x86_64.AppImage"),
        None
    );
}

fn installed(
    served: &Served,
    signer: &Signer,
    report: &mut Seen,
) -> (Result<(), Error>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("Filepad.AppImage");
    fs::write(&target, b"old").unwrap();
    let result = install(
        &release(3),
        &target,
        served,
        &[&signer.public],
        &mut |done, total| report.progress(done, total),
    );
    (result, dir)
}

fn untouched(dir: &Path) {
    assert_eq!(fs::read(dir.join("Filepad.AppImage")).unwrap(), b"old");
    assert_eq!(fs::read_dir(dir).unwrap().count(), 1);
}

#[test]
fn a_download_that_doesnt_match_the_signed_checksum_changes_nothing() {
    let signer = Signer::new();
    let sums = sums_for(b"the real one");
    let signature = signer.sign(&sums, "Filepad v9.9.9");
    let (result, dir) = installed(
        &served(b"tampered", sums, signature),
        &signer,
        &mut Seen::default(),
    );
    assert!(matches!(result, Err(Error::BadChecksum)), "{result:?}");
    untouched(dir.path());
}

#[test]
fn a_signed_file_that_isnt_an_appimage_changes_nothing() {
    let signer = Signer::new();
    let sums = sums_for(b"#!/bin/sh\n");
    let signature = signer.sign(&sums, "Filepad v9.9.9");
    let mut seen = Seen::default();
    let (result, dir) = installed(&served(b"#!/bin/sh\n", sums, signature), &signer, &mut seen);
    assert!(matches!(result, Err(Error::NotAnAppImage)), "{result:?}");
    assert_eq!(seen.bytes.last(), Some(&(10, 10)));
    untouched(dir.path());
}

#[test]
fn a_wrong_signature_stops_before_downloading() {
    let signer = Signer::new();
    let sums = sums_for(b"app");
    let signature = Signer::new().sign(&sums, "Filepad v9.9.9");
    let mut seen = Seen::default();
    let (result, dir) = installed(&served(b"app", sums, signature), &signer, &mut seen);
    assert!(matches!(result, Err(Error::BadSignature)), "{result:?}");
    assert_eq!(seen.bytes, []);
    untouched(dir.path());
}

#[test]
fn stopping_removes_the_partial_download() {
    let signer = Signer::new();
    let sums = sums_for(b"app");
    let signature = signer.sign(&sums, "Filepad v9.9.9");
    let mut seen = Seen {
        stop: true,
        ..Seen::default()
    };
    let (result, dir) = installed(&served(b"app", sums, signature), &signer, &mut seen);
    assert!(result.is_err_and(|err| err.is_cancelled()));
    untouched(dir.path());
}

#[test]
fn a_release_without_its_files_is_refused() {
    let signer = Signer::new();
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("Filepad.AppImage");
    fs::write(&target, b"old").unwrap();
    let nothing = Served(HashMap::new());
    let bare = Release {
        version: "9.9.9".to_owned(),
        ..Release::default()
    };
    let result = install(&bare, &target, &nothing, &[&signer.public], &mut |_, _| {
        Ok(())
    });
    assert!(matches!(result, Err(Error::NoAppImage)));
    let unsigned = Release {
        sums: None,
        ..release(3)
    };
    let result = install(
        &unsigned,
        &target,
        &nothing,
        &[&signer.public],
        &mut |_, _| Ok(()),
    );
    assert!(matches!(result, Err(Error::Unsigned)));
    untouched(dir.path());
}

#[test]
fn an_appimage_is_an_elf_file_marked_ai_2() {
    let dir = tempfile::tempdir().unwrap();
    let file = |name: &str, bytes: &[u8]| {
        let path = dir.path().join(name);
        fs::write(&path, bytes).unwrap();
        is_appimage(&path).unwrap()
    };
    assert!(file("app", b"\x7fELF\x02\x01\x01\x00AI\x02rest"));
    assert!(!file("elf", b"\x7fELF\x02\x01\x01\x00\x00\x00\x00rest"));
    assert!(!file("short", b"\x7fELF"));
    assert!(!file("script", b"#!/bin/sh\necho hi\n"));
}

fn script(dir: &Path, body: &str) -> std::path::PathBuf {
    let path = dir.join("new.AppImage");
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[test]
fn the_self_check_wants_the_new_version_to_name_itself() {
    let dir = tempfile::tempdir().unwrap();
    let good = script(
        dir.path(),
        r#"[ "$1" = --self-check ] && [ -z "$APPIMAGE" ] && echo "Filepad 9.9.9""#,
    );
    assert!(self_check(&good, "9.9.9").is_ok());
    assert!(matches!(
        self_check(&good, "9.9.10"),
        Err(Error::SelfCheck(_))
    ));
    let broken = script(dir.path(), "exit 3");
    assert!(matches!(
        self_check(&broken, "9.9.9"),
        Err(Error::SelfCheck(_))
    ));
}

#[test]
fn the_update_jobs_progress_is_throttled_and_a_stop_is_the_stop_marker() {
    let (outbox, received) = Outbox::channel(Arc::new(|| {}));
    let stop = Stop::default();
    let mut report = reporter(&outbox, &stop);
    report(0, 10).unwrap();
    report(5, 10).unwrap();
    let sent: Vec<(u64, u64)> = received
        .try_iter()
        .map(|message| match message {
            Message::Progress(bytes) => bytes,
            Message::Finished(_) => panic!("progress finished the job"),
        })
        .collect();
    assert_eq!(sent, [(0, 10)]);
    stop.request();
    let err = report(6, 10).unwrap_err();
    assert!(Error::Io(err).is_cancelled());
}

#[test]
fn a_crashed_update_says_it_may_have_left_a_partial_download() {
    let Err(err @ Error::Crashed) = crashed() else {
        panic!("a crash didn't fail");
    };
    assert!(!err.is_cancelled());
    assert_eq!(
        err.to_string(),
        "something went wrong inside Filepad, so it stopped and may have left a partial download"
    );
}
