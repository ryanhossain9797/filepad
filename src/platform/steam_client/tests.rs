use std::ffi::OsString;
use std::fs;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use rstest::rstest;

use super::{AddError, Steam, can_add, detect, url};

fn executable(path: &Path, contents: &[u8]) {
    fs::write(path, contents).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn the_native_client_in_a_program_folder_wins_then_the_flatpak_then_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let (bin, apps) = (tmp.path().join("bin"), tmp.path().join("apps"));
    fs::create_dir_all(&bin).unwrap();
    fs::create_dir_all(&apps).unwrap();
    let path = std::slice::from_ref(&bin);
    assert_eq!(detect(path, std::slice::from_ref(&apps)), None);

    executable(&bin.join("flatpak"), b"#!/bin/sh\n");
    assert_eq!(detect(path, std::slice::from_ref(&apps)), None);
    fs::create_dir_all(apps.join("com.valvesoftware.Steam")).unwrap();
    assert_eq!(
        detect(path, std::slice::from_ref(&apps)),
        Some(Steam::Flatpak(bin.join("flatpak")))
    );

    fs::write(bin.join("steam"), "#!/bin/sh\n").unwrap();
    assert_eq!(
        detect(path, std::slice::from_ref(&apps)),
        Some(Steam::Flatpak(bin.join("flatpak")))
    );
    executable(&bin.join("steam"), b"#!/bin/sh\n");
    let empty = tmp.path().join("empty");
    fs::create_dir_all(&empty).unwrap();
    assert_eq!(
        detect(&[empty, bin.clone()], std::slice::from_ref(&apps)),
        Some(Steam::Native(bin.join("steam")))
    );
    assert_eq!(
        detect(path, &[apps]),
        Some(Steam::Native(bin.join("steam")))
    );
}

#[rstest]
#[case("game.desktop", true)]
#[case("Setup.EXE", true)]
#[case("Game.AppImage", true)]
#[case("run.sh", true)]
#[case("movie.mp4", false)]
#[case("plain.AppImage", false)]
#[case("folder.exe", false)]
#[case("missing", false)]
fn only_launchable_files_can_be_added_judged_by_their_contents(
    #[case] name: &str,
    #[case] addable: bool,
) {
    let tmp = tempfile::tempdir().unwrap();
    let file = |name: &str| tmp.path().join(name);
    fs::write(file("game.desktop"), "[Desktop Entry]\n").unwrap();
    fs::write(file("Setup.EXE"), "MZ").unwrap();
    executable(&file("Game.AppImage"), b"\x7fELF\x02\x01");
    executable(&file("run.sh"), b"#!/bin/sh\necho hi\n");
    executable(&file("movie.mp4"), b"\0\0\0\x18ftypmp42");
    fs::write(file("plain.AppImage"), b"\x7fELF\x02\x01").unwrap();
    fs::create_dir(file("folder.exe")).unwrap();
    assert_eq!(can_add(&file(name)), addable, "{name}");
}

#[test]
fn the_path_is_percent_encoded_byte_for_byte() {
    assert_eq!(
        url(Path::new("/home/deck/My Games/Ü.AppImage")),
        "steam://addnonsteamgame/%2Fhome%2Fdeck%2FMy%20Games%2F%C3%9C.AppImage"
    );
    let raw = PathBuf::from(OsString::from_vec(b"/a/\xff~b".to_vec()));
    assert_eq!(url(&raw), "steam://addnonsteamgame/%2Fa%2F%FF~b");
}

#[test]
fn adding_writes_the_sentinel_and_hands_steam_the_url() {
    let tmp = tempfile::tempdir().unwrap();
    let (fake, seen, sentinel) = (
        tmp.path().join("steam"),
        tmp.path().join("seen"),
        tmp.path().join("addnonsteamgamefile"),
    );
    executable(
        &fake,
        format!("#!/bin/sh\nprintf '%s' \"$*\" > '{}'\n", seen.display()).as_bytes(),
    );
    let game = tmp.path().join("Game.AppImage");
    let steam = Steam::Native(fake);
    let mut attempts = 0;
    while let Err(AddError::Launch { source }) = steam.add_with(&game, &sentinel) {
        attempts += 1;
        assert!(
            source.kind() == std::io::ErrorKind::ExecutableFileBusy && attempts < 50,
            "{source}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(sentinel.exists());
    let deadline = Instant::now() + Duration::from_secs(5);
    let ran = loop {
        match fs::read_to_string(&seen) {
            Ok(text) if !text.is_empty() => break text,
            _ => {
                assert!(Instant::now() < deadline, "the fake steam never ran");
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    };
    assert_eq!(ran, url(&game));
}

#[test]
fn the_flatpak_client_is_run_through_flatpak() {
    let command = Steam::Flatpak(PathBuf::from("/usr/bin/flatpak")).command("steam://x");
    let args: Vec<_> = command.get_args().collect();
    assert_eq!(command.get_program(), "/usr/bin/flatpak");
    assert_eq!(args, ["run", "com.valvesoftware.Steam", "steam://x"]);
}

#[test]
fn failures_say_which_step_went_wrong() {
    let tmp = tempfile::tempdir().unwrap();
    let missing = tmp.path().join("no-such-dir/addnonsteamgamefile");
    let err = Steam::Native(PathBuf::from("/bin/true"))
        .add_with(Path::new("/x"), &missing)
        .unwrap_err();
    assert!(
        err.to_string()
            .starts_with("couldn't write Steam's add-game file"),
        "{err}"
    );
    let err = Steam::Native(tmp.path().join("no-steam"))
        .add_with(Path::new("/x"), &tmp.path().join("sentinel"))
        .unwrap_err();
    assert!(err.to_string().starts_with("couldn't start Steam"), "{err}");
}
