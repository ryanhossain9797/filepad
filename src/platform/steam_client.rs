use std::fmt::Write;
use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use crate::files::ops;

const FLATPAK_ID: &str = "com.valvesoftware.Steam";
const SENTINEL: &str = "/tmp/addnonsteamgamefile";
const PROGRAMS: [&str; 6] = [
    "/usr/bin",
    "/usr/games",
    "/usr/local/bin",
    "/bin",
    "/snap/bin",
    "/var/lib/snapd/snap/bin",
];

#[derive(Debug, thiserror::Error)]
pub enum AddError {
    #[error("couldn't write Steam's add-game file {}: {source}", SENTINEL)]
    Sentinel { source: io::Error },
    #[error("couldn't start Steam: {source}")]
    Launch { source: io::Error },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Steam {
    Native(PathBuf),
    Flatpak(PathBuf),
}

pub fn steam() -> Option<&'static Steam> {
    static STEAM: OnceLock<Option<Steam>> = OnceLock::new();
    STEAM
        .get_or_init(|| {
            if !cfg!(target_os = "linux") {
                return None;
            }
            let home = dirs::home_dir().unwrap_or_default();
            let programs: Vec<PathBuf> = PROGRAMS.iter().map(PathBuf::from).collect();
            detect(
                &programs,
                &[
                    PathBuf::from("/var/lib/flatpak/app"),
                    home.join(".local/share/flatpak/app"),
                ],
            )
        })
        .as_ref()
}

fn detect(programs: &[PathBuf], flatpak_apps: &[PathBuf]) -> Option<Steam> {
    let find = |name: &str| {
        programs
            .iter()
            .map(|dir| dir.join(name))
            .find(|file| executable(file))
    };
    if let Some(steam) = find("steam") {
        return Some(Steam::Native(steam));
    }
    let installed = flatpak_apps
        .iter()
        .any(|apps| apps.join(FLATPAK_ID).is_dir());
    installed
        .then(|| find("flatpak"))
        .flatten()
        .map(Steam::Flatpak)
}

fn executable(file: &Path) -> bool {
    fs::metadata(file).is_ok_and(|m| super::fs::is_executable(file, &m))
}

pub fn can_add(file: &Path) -> bool {
    let extension = file
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    if matches!(extension.as_deref(), Some("desktop" | "exe" | "msi")) {
        return file.is_file();
    }
    executable(file) && ops::runnable_contents(file)
}

impl Steam {
    pub fn add(&self, file: &Path) -> Result<(), AddError> {
        self.add_with(file, Path::new(SENTINEL))
    }

    fn add_with(&self, file: &Path, sentinel: &Path) -> Result<(), AddError> {
        OpenOptions::new()
            .append(true)
            .create(true)
            .open(sentinel)
            .map_err(|source| AddError::Sentinel { source })?;
        let mut command = self.command(&url(file));
        for (name, value) in super::child_env() {
            if value.is_empty() {
                command.env_remove(name);
            } else {
                command.env(name, value);
            }
        }
        let mut child = command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|source| AddError::Launch { source })?;
        std::thread::spawn(move || child.wait());
        Ok(())
    }

    fn command(&self, url: &str) -> Command {
        match self {
            Steam::Native(steam) => {
                let mut command = Command::new(steam);
                command.arg(url);
                command
            }
            Steam::Flatpak(flatpak) => {
                let mut command = Command::new(flatpak);
                command.args(["run", FLATPAK_ID, url]);
                command
            }
        }
    }
}

fn url(file: &Path) -> String {
    let mut url = "steam://addnonsteamgame/".to_owned();
    for &byte in file.as_os_str().as_encoded_bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            url.push(char::from(byte));
        } else {
            let _ = write!(url, "%{byte:02X}");
        }
    }
    url
}

#[cfg(test)]
mod tests;
