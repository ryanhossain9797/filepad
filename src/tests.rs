use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

const TOUCHED: &[&str] = &[
    "/bin",
    "/bin/bash",
    "/bin/sh",
    "/dev/input",
    "/etc/passwd",
    "/gameoverlayrenderer.so",
    "/org/freedesktop/ScreenSaver",
    "/org/freedesktop/UDisks2",
    "/org/freedesktop/portal/desktop",
    "/proc/self",
    "/proc/{pid}/cwd",
    "/proc/{pid}/stat",
    "/ScreenSaver",
    "/snap/bin",
    "/sys/class/drm",
    "/tmp/addnonsteamgamefile",
    "/usr/bin",
    "/usr/games",
    "/usr/local/bin",
    "/var/lib/flatpak/app",
    "/var/lib/snapd/snap/bin",
    "https://api.github.com/repos/ryanhossain9797/filepad/releases/latest",
    "Command::new in src/platform.rs",
    "Command::new in src/platform/steam_client.rs",
    "Command::new in src/update/install.rs",
    "env APPIMAGE",
    "env COMSPEC",
    "env DISPLAY",
    "env GAMESCOPE_WAYLAND_DISPLAY",
    "env LD_PRELOAD",
    "env SDL_GAMECONTROLLER_ALLOW_STEAM_VIRTUAL_GAMEPAD",
    "env SDL_GAMECONTROLLER_IGNORE_DEVICES",
    "env SDL_GAMECONTROLLER_IGNORE_DEVICES_EXCEPT",
    "env WAYLAND_DISPLAY",
    "org.freedesktop.DBus",
    "org.freedesktop.DBus.ObjectManager",
    "org.freedesktop.DBus.Properties",
    "org.freedesktop.ScreenSaver",
    "org.freedesktop.UDisks2",
    "org.freedesktop.UDisks2.Block",
    "org.freedesktop.UDisks2.Drive",
    "org.freedesktop.UDisks2.Encrypted",
    "org.freedesktop.UDisks2.Filesystem",
    "org.freedesktop.UDisks2.Loop",
    "org.freedesktop.portal.Desktop",
    "org.freedesktop.portal.Inhibit",
    "org.freedesktop.portal.Request",
];

fn literals_after<'a>(line: &'a str, start: &str) -> impl Iterator<Item = &'a str> {
    line.match_indices(start)
        .filter_map(|(at, _)| {
            let rest = &line[at + 1..];
            rest.find('"').map(|end| &rest[..end])
        })
        .filter(|literal| literal[1..].starts_with(|c: char| c.is_ascii_alphabetic()))
}

fn scan(dir: &Path, root: &Path, found: &mut BTreeSet<String>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy();
        if path.is_dir() {
            if name != "tests" {
                scan(&path, root, found);
            }
            continue;
        }
        if name == "tests.rs" || path.extension().is_none_or(|ext| ext != "rs") {
            continue;
        }
        let relative = path.strip_prefix(root).unwrap().display().to_string();
        for line in fs::read_to_string(&path).unwrap().lines() {
            for literal in literals_after(line, "\"/")
                .chain(literals_after(line, "\"org.freedesktop."))
                .chain(literals_after(line, "\"https:"))
                .chain(literals_after(line, "\"http:"))
            {
                found.insert(literal.to_owned());
            }
            for call in ["var(\"", "var_os(\""] {
                for (at, _) in line.match_indices(call) {
                    let rest = &line[at + call.len()..];
                    if let Some(end) = rest.find('"') {
                        found.insert(format!("env {}", &rest[..end]));
                    }
                }
            }
            if line.contains("Command::new") {
                found.insert(format!("Command::new in {relative}"));
            }
            if line.contains("env::var") && relative != "src/platform.rs" {
                found.insert(format!("env::var outside platform::var in {relative}"));
            }
        }
    }
}

#[test]
fn security_md_lists_everything_filepad_touches() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut found = BTreeSet::new();
    scan(&root.join("src"), root, &mut found);
    let listed: BTreeSet<String> = TOUCHED.iter().map(|item| (*item).to_owned()).collect();
    assert_eq!(
        found, listed,
        "Filepad's code touches something new or stopped touching something: update \"What Filepad touches\" in SECURITY.md, then this list"
    );
}
