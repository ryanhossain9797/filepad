use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use toml::Table;

use self::preferences::Preferences;

use crate::files::ops;

const FILE: &str = "settings.toml";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Zoom(u16);

impl Zoom {
    pub const DEFAULT: Self = Self(100);

    pub fn from_percent(percent: i64) -> Option<Self> {
        (50..=200).contains(&percent).then_some(())?;
        (percent % 10 == 0).then_some(Self(percent as u16))
    }

    pub fn percent(self) -> u16 {
        self.0
    }

    pub fn stepped(self, steps: i16) -> Self {
        Self((i32::from(self.0) + i32::from(steps) * 10).clamp(50, 200) as u16)
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Couldn't read {}, so changes won't be saved: {source}", .path.display())]
    Read { path: PathBuf, source: io::Error },
    #[error("{} is invalid, using defaults{}: {}", .path.display(), kept_note(.path, *.kept), .source.message())]
    Invalid {
        path: PathBuf,
        kept: bool,
        source: toml::de::Error,
    },
    #[error("{key} in settings.toml must be true or false")]
    NotBool { key: &'static str },
    #[error("player_volume in settings.toml must be a number from 0 to 100")]
    InvalidPlayerVolume,
    #[error("ignore_until in settings.toml must be a version in quotes, such as \"0.1.57\"")]
    InvalidIgnoreUntil,
    #[error("sidebar_folders in settings.toml must be a list of folders, each with a file:// path")]
    InvalidSidebarFolders,
    #[error("displays in settings.toml must be a table of display zoom percentages")]
    NotDisplays,
    #[error("Zoom for {display} in settings.toml must be 50 to 200 in steps of 10")]
    InvalidZoom { display: String },
    #[error("Couldn't save {}: {source}", .path.display())]
    Save { path: PathBuf, source: io::Error },
    #[error(transparent)]
    Serialize(#[from] toml::ser::Error),
}

fn bad_path(path: &Path) -> PathBuf {
    let mut bad = path.as_os_str().to_owned();
    bad.push(".bad");
    PathBuf::from(bad)
}

fn kept_note(path: &Path, kept: bool) -> String {
    if kept {
        format!(" (kept it as {})", bad_path(path).display())
    } else {
        " and won't save changes".to_owned()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SidebarFolder {
    pub path: PathBuf,
    pub label: Option<String>,
}

impl SidebarFolder {
    pub fn new(path: PathBuf, label: Option<&str>) -> Self {
        Self {
            path,
            label: label.map(str::to_owned),
        }
    }
}

pub struct Settings {
    path: Option<PathBuf>,
    rest: Table,
    preferences: Preferences,
    sidebar_fallback: Vec<SidebarFolder>,
}

impl Settings {
    pub fn load() -> (Self, Option<Error>) {
        match default_path() {
            Some(path) => Self::load_from(path),
            None => (Self::defaults(None), None),
        }
    }

    pub fn load_from(path: PathBuf) -> (Self, Option<Error>) {
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                return (Self::defaults(Some(path)), None);
            }
            Err(source) => {
                let why = Error::Read {
                    path: path.clone(),
                    source,
                };
                return (Self::defaults(None), Some(why));
            }
        };
        match text.parse::<Table>() {
            Ok(table) => {
                let (preferences, rest, problem) = Preferences::read(table);
                let settings = Self {
                    rest,
                    preferences,
                    ..Self::defaults(Some(path))
                };
                (settings, problem)
            }
            Err(source) => {
                let bad = bad_path(&path);
                let kept = fs::rename(&path, bad).is_ok();
                let why = Error::Invalid {
                    path: path.clone(),
                    kept,
                    source,
                };
                (Self::defaults(kept.then_some(path)), Some(why))
            }
        }
    }

    fn defaults(path: Option<PathBuf>) -> Self {
        Self {
            path,
            rest: Table::new(),
            preferences: Preferences::default(),
            sidebar_fallback: Vec::new(),
        }
    }

    pub fn show_hidden(&self) -> bool {
        self.preferences.show_hidden()
    }

    pub fn keyboard_visible(&self) -> bool {
        self.preferences.keyboard_visible()
    }

    pub fn run_warning(&self) -> bool {
        self.preferences.run_warning()
    }

    pub fn player_volume(&self) -> f64 {
        self.preferences.player_volume()
    }

    pub fn ignore_until(&self) -> Option<&str> {
        self.preferences.ignore_until()
    }

    pub fn zoom(&self, display: &str) -> Zoom {
        self.preferences.zoom(display)
    }

    pub fn sidebar_folders(&self) -> &[SidebarFolder] {
        self.preferences
            .sidebar_folders()
            .unwrap_or(&self.sidebar_fallback)
    }

    pub fn sidebar_defaults(&mut self, folders: impl FnOnce() -> Vec<SidebarFolder>) {
        if self.preferences.sidebar_folders().is_none() {
            self.sidebar_fallback = folders();
        }
    }

    pub fn set_zoom(&mut self, display: &str, zoom: Zoom) -> Result<(), Error> {
        self.preferences.set_zoom(display, zoom);
        self.save()
    }

    pub fn set_show_hidden(&mut self, show: bool) -> Result<(), Error> {
        self.preferences.set_show_hidden(show);
        self.save()
    }

    pub fn set_keyboard_visible(&mut self, visible: bool) -> Result<(), Error> {
        self.preferences.set_keyboard_visible(visible);
        self.save()
    }

    pub fn set_run_warning(&mut self, warn: bool) -> Result<(), Error> {
        self.preferences.set_run_warning(warn);
        self.save()
    }

    pub fn set_player_volume(&mut self, volume: f64) -> Result<(), Error> {
        self.preferences.set_player_volume(volume)?;
        self.save()
    }

    pub fn set_ignore_until(&mut self, version: Option<String>) -> Result<(), Error> {
        self.preferences.set_ignore_until(version);
        self.save()
    }

    pub fn set_sidebar_folders(&mut self, folders: Vec<SidebarFolder>) -> Result<(), Error> {
        self.preferences.set_sidebar_folders(folders);
        self.save()
    }

    fn save(&self) -> Result<(), Error> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        let text = toml::to_string(&self.preferences.write(&self.rest))?;
        write_atomically(path, &text).map_err(|source| Error::Save {
            path: path.clone(),
            source,
        })
    }
}

fn default_path() -> Option<PathBuf> {
    ProjectDirs::from("io.github", "ryanhossain9797", "Filepad")
        .map(|dirs| dirs.config_dir().join(FILE))
}

fn write_atomically(path: &Path, text: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    ops::replace_via_part(path, |part| {
        let mut file = OpenOptions::new().write(true).create_new(true).open(part)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()
    })?;
    ops::sync_folder_of(path);
    Ok(())
}

mod preferences;

#[cfg(test)]
mod tests;
