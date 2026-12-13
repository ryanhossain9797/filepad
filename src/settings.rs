use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use toml::{Table, Value};

use crate::files::{ops, uri};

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
    table: Table,
    pub show_hidden: bool,
    pub keyboard_visible: bool,
    pub warn_on_first_executable: bool,
    pub player_volume: f64,
    pub ignore_until: Option<String>,
    sidebar_folders: Vec<SidebarFolder>,
}

impl Settings {
    pub fn load() -> (Self, Option<Error>) {
        match default_path() {
            Some(path) => Self::load_from(path),
            None => (Self::defaults(None, Table::new()), None),
        }
    }

    pub fn load_from(path: PathBuf) -> (Self, Option<Error>) {
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                return (Self::defaults(Some(path), Table::new()), None);
            }
            Err(source) => {
                let why = Error::Read {
                    path: path.clone(),
                    source,
                };
                return (Self::defaults(None, Table::new()), Some(why));
            }
        };
        match text.parse::<Table>() {
            Ok(table) => Self::from_table(path, table),
            Err(source) => {
                let bad = bad_path(&path);
                let kept = fs::rename(&path, bad).is_ok();
                let why = Error::Invalid {
                    path: path.clone(),
                    kept,
                    source,
                };
                (
                    Self::defaults(kept.then_some(path), Table::new()),
                    Some(why),
                )
            }
        }
    }

    fn defaults(path: Option<PathBuf>, table: Table) -> Self {
        Self {
            path,
            table,
            show_hidden: true,
            keyboard_visible: true,
            warn_on_first_executable: true,
            player_volume: 100.0,
            ignore_until: None,
            sidebar_folders: Vec::new(),
        }
    }

    fn from_table(path: PathBuf, table: Table) -> (Self, Option<Error>) {
        let mut settings = Self::defaults(Some(path), table);
        let mut problem = None;
        match settings.table.get("show_hidden") {
            None => {}
            Some(Value::Boolean(show)) => settings.show_hidden = *show,
            Some(_) => {
                problem = Some(Error::NotBool { key: "show_hidden" });
            }
        }
        match settings.table.get("keyboard_visible") {
            None => {}
            Some(Value::Boolean(visible)) => settings.keyboard_visible = *visible,
            Some(_) => {
                problem = problem.or(Some(Error::NotBool {
                    key: "keyboard_visible",
                }));
            }
        }
        match settings.table.get("warn_on_first_executable") {
            None => {}
            Some(Value::Boolean(warn)) => settings.warn_on_first_executable = *warn,
            Some(_) => {
                problem = problem.or(Some(Error::NotBool {
                    key: "warn_on_first_executable",
                }));
            }
        }
        if let Some(value) = settings.table.get("player_volume") {
            match volume_value(value) {
                Some(volume) => settings.player_volume = volume,
                None => problem = problem.or(Some(Error::InvalidPlayerVolume)),
            }
        }
        match settings.table.get("ignore_until") {
            None => {}
            Some(Value::String(version)) => {
                settings.ignore_until = Some(version.clone());
            }
            Some(_) => problem = problem.or(Some(Error::InvalidIgnoreUntil)),
        }
        if let Some(value) = settings.table.get("sidebar_folders") {
            let (folders, bad) = folders_value(value);
            settings.sidebar_folders = folders;
            if bad {
                problem = problem.or(Some(Error::InvalidSidebarFolders));
            }
        }
        let zoom_problem = match settings.table.get_mut("displays") {
            None => None,
            Some(Value::Table(displays)) => {
                let bad = displays
                    .iter()
                    .find(|(_, value)| zoom_value(value).is_none())
                    .map(|(display, _)| Error::InvalidZoom {
                        display: display.clone(),
                    });
                displays.retain(|_, value| zoom_value(value).is_some());
                bad
            }
            Some(_) => Some(Error::NotDisplays),
        };
        problem = problem.or(zoom_problem);
        (settings, problem)
    }

    pub fn zoom(&self, display: &str) -> Zoom {
        self.table
            .get("displays")
            .and_then(Value::as_table)
            .and_then(|displays| displays.get(display))
            .and_then(zoom_value)
            .unwrap_or(Zoom::DEFAULT)
    }

    pub fn set_zoom(&mut self, display: &str, zoom: Zoom) -> Result<(), Error> {
        let displays = self
            .table
            .entry("displays")
            .or_insert_with(|| Value::Table(Table::new()));
        if !displays.is_table() {
            *displays = Value::Table(Table::new());
        }
        if let Some(displays) = displays.as_table_mut() {
            if zoom == Zoom::DEFAULT {
                displays.remove(display);
            } else {
                displays.insert(
                    display.to_owned(),
                    Value::Integer(i64::from(zoom.percent())),
                );
            }
        }
        self.save()
    }

    pub fn set_show_hidden(&mut self, show: bool) -> Result<(), Error> {
        self.show_hidden = show;
        self.table
            .insert("show_hidden".to_owned(), Value::Boolean(show));
        self.save()
    }

    pub fn set_keyboard_visible(&mut self, visible: bool) -> Result<(), Error> {
        self.keyboard_visible = visible;
        self.table
            .insert("keyboard_visible".to_owned(), Value::Boolean(visible));
        self.save()
    }

    pub fn set_warn_on_first_executable(&mut self, warn: bool) -> Result<(), Error> {
        self.warn_on_first_executable = warn;
        self.table
            .insert("warn_on_first_executable".to_owned(), Value::Boolean(warn));
        self.save()
    }

    pub fn set_player_volume(&mut self, volume: f64) -> Result<(), Error> {
        if !volume.is_finite() || !(0.0..=100.0).contains(&volume) {
            return Err(Error::InvalidPlayerVolume);
        }
        self.player_volume = volume;
        self.table
            .insert("player_volume".to_owned(), Value::Float(volume));
        self.save()
    }

    pub fn set_ignore_until(&mut self, version: Option<String>) -> Result<(), Error> {
        match &version {
            Some(version) => {
                self.table
                    .insert("ignore_until".to_owned(), Value::String(version.clone()));
            }
            None => {
                self.table.remove("ignore_until");
            }
        }
        self.ignore_until = version;
        self.save()
    }

    pub fn sidebar_defaults(&mut self, folders: impl FnOnce() -> Vec<SidebarFolder>) {
        if !self.table.contains_key("sidebar_folders") {
            self.sidebar_folders = folders();
        }
    }

    pub fn sidebar_folders(&self) -> &[SidebarFolder] {
        &self.sidebar_folders
    }

    pub fn set_sidebar_folders(&mut self, folders: Vec<SidebarFolder>) -> Result<(), Error> {
        let entries = folders
            .iter()
            .map(|folder| {
                let mut entry = Table::new();
                entry.insert("path".to_owned(), Value::String(uri::encode(&folder.path)));
                if let Some(label) = &folder.label {
                    entry.insert("label".to_owned(), Value::String(label.clone()));
                }
                Value::Table(entry)
            })
            .collect();
        self.sidebar_folders = folders;
        self.table
            .insert("sidebar_folders".to_owned(), Value::Array(entries));
        self.save()
    }

    fn save(&self) -> Result<(), Error> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        let text = toml::to_string(&self.table)?;
        write_atomically(path, &text).map_err(|source| Error::Save {
            path: path.clone(),
            source,
        })
    }
}

fn volume_value(value: &Value) -> Option<f64> {
    let volume = value
        .as_float()
        .or_else(|| value.as_integer().map(|v| v as f64))?;
    (volume.is_finite() && (0.0..=100.0).contains(&volume)).then_some(volume)
}

fn folders_value(value: &Value) -> (Vec<SidebarFolder>, bool) {
    let Some(items) = value.as_array() else {
        return (Vec::new(), true);
    };
    let mut folders: Vec<SidebarFolder> = Vec::with_capacity(items.len());
    let mut bad = false;
    for item in items {
        match folder_value(item) {
            Some(folder) if !folders.iter().any(|f| f.path == folder.path) => folders.push(folder),
            Some(_) => {}
            None => bad = true,
        }
    }
    (folders, bad)
}

fn folder_value(item: &Value) -> Option<SidebarFolder> {
    let entry = item.as_table()?;
    let path = uri::decode(entry.get("path")?.as_str()?)?;
    let label = match entry.get("label") {
        None => None,
        Some(label) => Some(label.as_str()?).filter(|l| !l.trim().is_empty()),
    };
    Some(SidebarFolder::new(path, label))
}

fn zoom_value(value: &Value) -> Option<Zoom> {
    value.as_integer().and_then(Zoom::from_percent)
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

#[cfg(test)]
mod tests;
