use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use egui_term::BackendCommand;

use super::{Stayed, Terminal, paste_bytes};
use crate::platform::shell::at_prompt;

fn eventually(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while !done() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn same_dir(a: &Path, b: &Path) -> bool {
    fs::canonicalize(a).ok() == fs::canonicalize(b).ok()
}

fn pid(terminal: &Terminal) -> u32 {
    terminal.session.as_ref().unwrap().pty_id()
}

fn ended(pid: u32) -> bool {
    fs::read_to_string(format!("/proc/{pid}/stat")).map_or(true, |stat| {
        stat.rsplit_once(") ")
            .is_some_and(|(_, rest)| rest.starts_with('Z'))
    })
}

fn type_keys(terminal: &mut Terminal, keys: &str) {
    let session = terminal.session.as_mut().unwrap();
    session.process_command(BackendCommand::Write(keys.as_bytes().to_vec()));
}

fn started_in(dir: &Path) -> Terminal {
    let mut terminal = Terminal::new();
    let started = terminal
        .launch(&egui::Context::default(), dir)
        .start()
        .unwrap();
    terminal.install(started);
    let pid = pid(&terminal);
    eventually("the shell to start", || {
        at_prompt(pid) && terminal.cwd().is_some_and(|cwd| same_dir(&cwd, dir))
    });
    terminal
}

#[test]
fn a_folder_reached_through_a_link_is_the_same_and_a_deleted_one_never_moves_the_files() {
    let tmp = tempfile::tempdir().unwrap();
    let real = fs::canonicalize(tmp.path()).unwrap().join("real");
    fs::create_dir(&real).unwrap();
    let link = tmp.path().join("link");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let mut terminal = started_in(&link);
    assert_eq!(terminal.cwd(), Some(real.clone()));
    assert!(terminal.moved_from(&real).is_none());
    assert_eq!(terminal.cd(&link, &real), Ok(()));
    let gone = real.join("gone");
    fs::create_dir(&gone).unwrap();
    type_keys(&mut terminal, "cd gone && rmdir ../gone\r");
    eventually("the shell's folder to be deleted", || {
        terminal
            .cwd()
            .is_some_and(|cwd| crate::platform::shell::deleted(&cwd))
            && !gone.exists()
    });
    assert!(terminal.moved_from(&real).is_none());
    terminal.exit();
}

#[test]
fn the_shell_follows_cd_and_exit_ends_it() {
    let tmp = tempfile::tempdir().unwrap();
    let here = fs::canonicalize(tmp.path()).unwrap();
    let other = here.join("it's here");
    fs::create_dir(&other).unwrap();
    let mut terminal = started_in(&here);
    assert!(terminal.moved_from(&here).is_none());

    assert_eq!(terminal.cd(&other, &other), Ok(()));
    eventually("the cd", || {
        terminal.cwd().is_some_and(|cwd| same_dir(&cwd, &other))
    });
    assert_eq!(terminal.moved_from(&here), Some(other.clone()));

    let pid = pid(&terminal);
    terminal.exit();
    assert!(terminal.cwd().is_none());
    eventually("the shell to end", || ended(pid));
}

#[test]
fn typing_exit_reports_how_the_shell_ended() {
    let tmp = tempfile::tempdir().unwrap();
    let mut terminal = started_in(tmp.path());
    type_keys(&mut terminal, "exit 3\r");
    let mut ended = None;
    eventually("the shell to report its exit", || {
        ended = ended.take().or_else(|| terminal.poll());
        ended.is_some()
    });
    assert_eq!(ended.as_deref(), Some("The shell exited with code 3"));
    assert!(terminal.cwd().is_none());
}

#[test]
fn cd_waits_while_a_program_is_running() {
    let tmp = tempfile::tempdir().unwrap();
    let mut terminal = started_in(tmp.path());
    let pid = pid(&terminal);
    type_keys(&mut terminal, "sleep 3\r");
    eventually("sleep to start", || !at_prompt(pid));
    let other = tempfile::tempdir().unwrap();
    assert_eq!(terminal.cd(other.path(), other.path()), Err(Stayed::Busy));
    eventually("sleep to end", || at_prompt(pid));
    type_keys(&mut terminal, "pwd > seen\r");
    let seen = tmp.path().join("seen");
    eventually("the shell to write its folder", || {
        fs::read_to_string(&seen).is_ok_and(|text| text.ends_with('\n'))
    });
    assert!(terminal.cwd().is_some_and(|cwd| same_dir(&cwd, tmp.path())));
    assert!(!other.path().join("seen").exists());
    terminal.exit();
}

#[test]
fn the_shell_gets_the_terminal_settings() {
    let tmp = tempfile::tempdir().unwrap();
    let mut terminal = started_in(tmp.path());
    type_keys(&mut terminal, "echo \"$TERM $COLORTERM\" > seen\r");
    let seen = tmp.path().join("seen");
    eventually("the shell to write its settings", || {
        fs::read_to_string(&seen).is_ok_and(|text| text.ends_with('\n'))
    });
    assert_eq!(
        fs::read_to_string(&seen).unwrap(),
        "xterm-256color truecolor\n"
    );
}

#[test]
fn overlay_is_removed_before_the_first_terminal_executable_starts() {
    const CHILD: &str = "FILEPAD_TEST_OVERLAY_CHILD";
    if let Ok(kept) = std::env::var(CHILD) {
        let inherited = std::env::var("LD_PRELOAD").unwrap();
        crate::platform::prepare();
        let tmp = tempfile::tempdir().unwrap();
        let mut terminal = started_in(tmp.path());
        type_keys(
            &mut terminal,
            "/bin/true; env > child-env; printf 'terminal-ready\\n'\r",
        );
        eventually("the terminal's startup and command output", || {
            let content = terminal.session.as_mut().unwrap().sync();
            content
                .grid
                .display_iter()
                .map(|cell| cell.c)
                .collect::<String>()
                .contains("terminal-ready")
                && fs::read_to_string(tmp.path().join("child-env"))
                    .is_ok_and(|text| text.contains("LD_PRELOAD="))
        });
        let text: String = terminal
            .session
            .as_mut()
            .unwrap()
            .sync()
            .grid
            .display_iter()
            .map(|cell| cell.c)
            .collect();
        assert!(!text.contains("gameoverlayrenderer.so"), "{text}");
        assert!(!text.contains("ERROR: ld.so"), "{text}");
        let environment = fs::read_to_string(tmp.path().join("child-env")).unwrap();
        assert!(
            environment
                .lines()
                .any(|line| line == format!("LD_PRELOAD={kept}")),
            "{environment}"
        );
        assert_eq!(std::env::var("LD_PRELOAD").unwrap(), inherited);
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let overlay = tmp.path().join("gameoverlayrenderer.so");
    let mut header = [0; 64];
    header[..7].copy_from_slice(b"\x7fELF\x01\x01\x01");
    fs::write(&overlay, header).unwrap();
    for (preload, kept) in [
        (format!("{}:libm.so.6", overlay.display()), "libm.so.6"),
        (overlay.display().to_string(), ""),
    ] {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "embedded::terminal::tests::overlay_is_removed_before_the_first_terminal_executable_starts",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(CHILD, kept)
            .env("LD_PRELOAD", preload)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "kept {kept:?}\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
        );
    }
}

#[test]
fn paste_is_bracketed_when_the_program_asks_for_it() {
    assert_eq!(
        paste_bytes("echo hi\nrm -rf /\x1b[201~", true),
        b"\x1b[200~echo hi\nrm -rf /[201~\x1b[201~".to_vec()
    );
    assert_eq!(paste_bytes("one\r\ntwo\n", false), b"one\rtwo\r".to_vec());
}

#[test]
fn a_folder_name_never_types_commands_into_the_shell() {
    use std::os::unix::ffi::OsStrExt;
    let tmp = tempfile::tempdir().unwrap();
    let name = std::ffi::OsStr::from_bytes(b"x\x03\rtouch pwned\r");
    let odd = tmp.path().join(name);
    fs::create_dir(&odd).unwrap();
    let mut terminal = started_in(tmp.path());
    assert_eq!(terminal.cd(&odd, &odd), Err(Stayed::OddName));
    type_keys(&mut terminal, "touch done\r");
    eventually("the shell to run the next command", || {
        tmp.path().join("done").exists()
    });
    assert!(!tmp.path().join("pwned").exists());
    terminal.exit();
}

#[test]
fn running_a_script_without_a_shell_is_refused() {
    let mut terminal = Terminal::new();
    assert_eq!(
        terminal.run(Path::new("/tmp/install.sh")),
        Err(Stayed::NoShell)
    );
}

#[test]
fn moving_a_terminal_without_a_shell_is_refused() {
    let mut terminal = Terminal::new();
    assert_eq!(
        terminal.cd(Path::new("/tmp"), Path::new("/tmp")),
        Err(Stayed::NoShell)
    );
}

#[test]
fn a_shell_that_exits_before_it_is_installed_still_reports_it() {
    let tmp = tempfile::tempdir().unwrap();
    let mut terminal = Terminal::new();
    let started = terminal
        .launch(&egui::Context::default(), tmp.path())
        .start()
        .unwrap();
    let pid = started.0.pty_id();
    let killed = std::process::Command::new("kill")
        .args(["-9", &pid.to_string()])
        .status()
        .unwrap();
    assert!(killed.success());
    eventually("the shell to be reaped", || {
        !Path::new(&format!("/proc/{pid}")).exists()
    });
    for _ in 0..20 {
        assert_eq!(terminal.poll(), None);
        std::thread::sleep(Duration::from_millis(10));
    }
    terminal.install(started);
    let mut ended = None;
    eventually("the exit to be reported", || {
        ended = ended.take().or_else(|| terminal.poll());
        ended.is_some()
    });
    assert_eq!(ended.as_deref(), Some("The shell was stopped"));
    assert!(terminal.cwd().is_none());
}
