use super::*;

#[test]
fn hiding_the_terminal_keeps_its_shell_and_exit_ends_it() {
    let mut pad = Pad::new(folders);
    pad.go_to_action(Action::Terminal);
    pad.press(A);
    assert!(matches!(pad.app().app(), Some(EmbeddedApp::Terminal)));
    pad.presses(&[B, A]);
    assert!(pad.app().app().is_none());
    assert!(pad.app().terminal.cwd().is_some());
    pad.press(A);
    assert!(matches!(pad.app().app(), Some(EmbeddedApp::Terminal)));
    assert!(!pad.app().keyboard_shown());
    pad.press(B);
    assert!(pad.app().app().is_none());
    assert!(pad.app().terminal.cwd().is_some());
    pad.press(A);
    assert!(matches!(pad.app().app(), Some(EmbeddedApp::Terminal)));
    pad.presses(&[Right, A]);
    assert!(pad.app().app().is_none());
    assert!(pad.app().terminal.cwd().is_none());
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
    let enabled = pad.item_popup().unwrap().enabled_labels();
    assert!(enabled.contains(&"Make executable"));
    assert!(!enabled.contains(&"Add to Steam"));
    pad.pick("Make executable");
    pad.press(A);
    assert_eq!(
        pad.notice().as_deref(),
        Some("Made Game.AppImage executable")
    );
    assert!(crate::files::ops::is_executable(&pad.path("Game.AppImage")));

    pad.press(Start);
    pad.harness.run_steps(3);
    assert!(
        !pad.item_popup()
            .unwrap()
            .enabled_labels()
            .contains(&"Make executable")
    );
    assert_eq!(pad.item_popup().unwrap().selected_label(), "Run");
    pad.pick("Add to Steam");
    pad.press(A);
    assert_eq!(
        pad.notice().as_deref(),
        Some("Asked Steam to add Game.AppImage")
    );
    let url = pad.path(".steam-url");
    pad.until("the fake steam to run", |_| {
        fs::read_to_string(&url).is_ok_and(|text| !text.is_empty())
    });
    assert!(
        fs::read_to_string(&url)
            .unwrap()
            .starts_with("steam://addnonsteamgame/%2F")
    );

    pad.press(Right);
    pad.press(Start);
    pad.harness.run_steps(3);
    assert_eq!(pad.selected_name(), "notes.txt");
    let enabled = pad.item_popup().unwrap().enabled_labels();
    assert!(!enabled.contains(&"Make executable"));
    assert!(!enabled.contains(&"Add to Steam"));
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
    let enabled = pad.item_popup().unwrap().enabled_labels();
    assert!(!enabled.contains(&"Add to Steam"));
    assert!(!enabled.contains(&"Make executable"));
}

#[test]
fn the_top_bar_says_when_a_runnable_file_is_already_executable() {
    use std::os::unix::fs::PermissionsExt;
    let mut pad = Pad::new(|home| {
        for (name, contents, mode) in [
            ("ready.sh", &b"#!/bin/sh\n"[..], 0o755),
            ("fresh.sh", &b"#!/bin/sh\n"[..], 0o644),
            ("photo.png", &b"\x89PNG\r\n"[..], 0o755),
            ("oddly.png", &b"#!/bin/sh\n"[..], 0o755),
            ("others.sh", &b"#!/bin/sh\n"[..], 0o645),
        ] {
            fs::write(home.join(name), contents).unwrap();
            fs::set_permissions(home.join(name), fs::Permissions::from_mode(mode)).unwrap();
        }
    });
    let detail = |pad: &Pad, name: &str| {
        let app = pad.app();
        let entry = app
            .browser
            .entries()
            .iter()
            .find(|e| e.name == name)
            .unwrap();
        app.detail(entry)
    };
    assert_eq!(detail(&pad, "ready.sh"), "10 B · executable");
    assert_eq!(detail(&pad, "fresh.sh"), "10 B");
    assert_eq!(detail(&pad, "photo.png"), "6 B");
    assert_eq!(detail(&pad, "oddly.png"), "10 B");
    assert_eq!(detail(&pad, "others.sh"), "10 B");

    fs::set_permissions(pad.path("fresh.sh"), fs::Permissions::from_mode(0o755)).unwrap();
    pad.harness.state_mut().reload();
    pad.settle();
    assert_eq!(detail(&pad, "fresh.sh"), "10 B · executable");
}

fn executable(home: &Path, name: &str, contents: &[u8]) {
    use std::os::unix::fs::PermissionsExt;
    let path = home.join(name);
    fs::write(&path, contents).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn run_folder(home: &Path) {
    executable(home, "game.x86_64", &fs::read("/bin/true").unwrap());
    executable(home, "broken.AppImage", b"not a program\n");
    executable(home, "install.sh", b"#!/bin/sh\necho \"$PWD\" >ran\n");
}

fn message_open(pad: &Pad) -> bool {
    matches!(pad.app().screen, Screen::Browser(Overlay::Message(_)))
}

fn run(pad: &mut Pad, name: &str) {
    pad.go_to_first_entry();
    while pad.selected_name() != name {
        pad.press(Right);
    }
    pad.press(Start);
    assert_eq!(pad.item_popup().unwrap().selected_label(), "Run");
    pad.press(A);
}

#[test]
fn run_asks_once_must_be_answered_and_then_starts_the_program() {
    let mut pad = Pad::new(run_folder);
    run(&mut pad, "game.x86_64");
    assert!(message_open(&pad));
    pad.harness.get_by_label("Run game.x86_64?");
    assert!(!pad.app().settings.run_warning());
    pad.presses(&[B, Start]);
    assert!(message_open(&pad));
    pad.presses(&[Right, A]);
    assert!(!message_open(&pad));
    assert!(pad.app().app().is_none());
    assert_eq!(pad.notice(), None);
    run(&mut pad, "game.x86_64");
    assert!(!message_open(&pad));
    assert_eq!(pad.notice(), None);
    run(&mut pad, "broken.AppImage");
    let notice = pad.notice().unwrap();
    assert!(
        notice.starts_with("Couldn't run broken.AppImage:"),
        "{notice}"
    );
}

#[test]
fn cancelling_the_run_warning_starts_nothing_and_settings_can_bring_it_back() {
    let mut pad = Pad::new(run_folder);
    run(&mut pad, "broken.AppImage");
    pad.press(A);
    assert!(!message_open(&pad));
    assert_eq!(pad.notice(), None);
    pad.go_to_sidebar_row(0);
    pad.press(A);
    assert_eq!(pad.app().tile_count(), 7);
    pad.go_to_action(Action::RunWarning);
    pad.press(A);
    assert!(pad.app().settings.run_warning());
    assert_eq!(pad.app().tile_count(), 6);
    let (reloaded, _) = Settings::load_from(pad.path(".config/filepad/settings.toml"));
    assert!(reloaded.run_warning());
}

#[rstest]
fn a_script_runs_in_the_terminal_without_asking(#[values(false, true)] shell_running: bool) {
    let mut pad = Pad::new(run_folder);
    if shell_running {
        pad.go_to_action(Action::Terminal);
        pad.press(A);
        pad.presses(&[B, A]);
        assert!(pad.app().app().is_none());
        assert!(pad.app().terminal.running());
    }
    run(&mut pad, "install.sh");
    assert!(!message_open(&pad));
    assert!(matches!(pad.app().app(), Some(EmbeddedApp::Terminal)));
    assert!(pad.app().settings.run_warning());
    let ran = pad.path("ran");
    pad.until("the script to run in the terminal", |_| ran.exists());
    pad.until("the script to finish", |_| {
        fs::read_to_string(&ran).is_ok_and(|text| text.ends_with('\n'))
    });
    assert_eq!(
        fs::read_to_string(&ran).unwrap().trim(),
        pad.path("").canonicalize().unwrap().to_str().unwrap()
    );
}

#[test]
fn a_named_pipe_named_like_a_program_is_never_run() {
    let mut pad = Pad::new(|home| {
        let made = std::process::Command::new("mkfifo")
            .args(["-m", "700"])
            .arg(home.join("pipe.run"))
            .status()
            .unwrap();
        assert!(made.success());
    });
    assert_eq!(pad.selected_name(), "pipe.run");
    pad.press(Start);
    assert!(!pad.item_popup().unwrap().enabled_labels().contains(&"Run"));
    pad.press(B);
    let pipe = pad.path("pipe.run");
    let unblock = pipe.clone();
    let (done, finished) = mpsc::channel::<()>();
    let watchdog = std::thread::spawn(move || {
        let stuck = finished.recv_timeout(Duration::from_secs(5)).is_err();
        if stuck {
            let _ = fs::OpenOptions::new().read(true).write(true).open(unblock);
        }
        stuck
    });
    pad.harness.state_mut().run_program(pipe, "pipe.run");
    pad.settle();
    let _ = done.send(());
    assert!(!watchdog.join().unwrap(), "Run opened the pipe and hung");
    assert_eq!(
        pad.notice().as_deref(),
        Some("Couldn't run pipe.run: it isn't a regular file")
    );
}

#[rstest]
#[case::run("Run")]
#[case::make_executable("Make executable")]
#[case::edit("Edit")]
fn enable_all_on_a_named_pipe_refuses_before_opening_or_changing_it(#[case] action: &str) {
    let mut pad = Pad::new(|home| {
        let made = std::process::Command::new("mkfifo")
            .args(["-m", "644"])
            .arg(home.join("pipe.run"))
            .status()
            .unwrap();
        assert!(made.success());
    });
    assert_eq!(pad.selected_name(), "pipe.run");
    pad.press(Start);
    assert!(!pad.item_popup().unwrap().enabled_labels().contains(&action));
    pad.pick("Enable all");
    pad.press(A);
    pad.pick(action);
    pad.press(A);
    assert!(matches!(pad.app().screen, Screen::Browser(Overlay::None)));
    assert_eq!(
        pad.notice(),
        Some(format!(
            "{action} works on regular files, and pipe.run isn't one"
        ))
    );
    let meta = fs::symlink_metadata(pad.path("pipe.run")).unwrap();
    assert_eq!(
        std::os::unix::fs::PermissionsExt::mode(&meta.permissions()) & 0o777,
        0o644
    );
}

struct HeldKind {
    gate: std::sync::Mutex<mpsc::Receiver<()>>,
    started: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl crate::app::run::Programs for HeldKind {
    fn kind(&self, _: &Path) -> crate::app::run::Kind {
        let _ = self.gate.lock().unwrap().recv();
        crate::app::run::Kind::Program
    }

    fn start(&self, _: &Path) -> std::io::Result<()> {
        self.started
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(())
    }
}

#[rstest]
#[case::closed(true, 0)]
#[case::waited(false, 1)]
fn closing_runs_card_before_the_check_finishes_never_starts_the_program(
    #[case] close: bool,
    #[case] starts: usize,
) {
    let mut pad = Pad::new(|home| fs::write(home.join("game.x86_64"), "x").unwrap());
    let (release, gate) = mpsc::channel();
    let started = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let wakes = pad.count_wakes();
    let state = pad.harness.state_mut();
    state.settings.set_run_warning(false).unwrap();
    state.programs = std::sync::Arc::new(HeldKind {
        gate: std::sync::Mutex::new(gate),
        started: std::sync::Arc::clone(&started),
    });
    let program = pad.path("game.x86_64");
    pad.harness.state_mut().run_program(program, "game.x86_64");
    pad.harness.run_steps(2);
    assert!(matches!(
        pad.app().screen,
        Screen::Browser(Overlay::Working(_))
    ));
    if close {
        send(&mut pad, B, true);
        send(&mut pad, B, false);
        assert!(matches!(pad.app().screen, Screen::Browser(Overlay::None)));
    }
    release.send(()).unwrap();
    pad.until("the check to deliver", |_| {
        wakes.load(std::sync::atomic::Ordering::SeqCst) >= 1
    });
    pad.harness.run_steps(2);
    assert_eq!(started.load(std::sync::atomic::Ordering::SeqCst), starts);
    assert!(matches!(pad.app().screen, Screen::Browser(Overlay::None)));
}

#[test]
fn a_shell_that_fails_to_start_says_why_and_stays_in_the_browser() {
    let mut pad = Pad::new(folders);
    let dir = pad.home.path().to_path_buf();
    pad.harness.state_mut().work(
        dir,
        "Terminal",
        "Starting the terminal",
        || crate::app::working::Done::Nothing,
        |_| crate::app::working::Done::Shell {
            started: Box::new(Err(std::io::Error::other("no pty").into())),
            then: crate::app::working::AfterShell::Show,
        },
    );
    pad.settle();
    assert!(matches!(pad.app().screen, Screen::Browser(Overlay::None)));
    assert!(pad.app().app().is_none());
    assert!(!pad.app().terminal.running());
    assert!(pad.notice().unwrap().contains("no pty"));
}

#[test]
fn make_executable_that_fails_says_why() {
    let mut pad = Pad::new(folders);
    pad.harness
        .state_mut()
        .apply_done(crate::app::working::Done::MadeExecutable {
            name: "tool.sh".to_owned(),
            made: Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied)),
        });
    assert!(
        pad.app().browser.pending().is_some(),
        "a failure still refreshes the folder"
    );
    assert_eq!(
        pad.notice().as_deref(),
        Some("Couldn't make tool.sh executable: permission denied")
    );
}
