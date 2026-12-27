use std::collections::BTreeMap;

use toml::{Table, Value};

use super::{Error, SidebarFolder, Zoom};
use crate::files::uri;

const SHOW_HIDDEN: bool = true;
const KEYBOARD_VISIBLE: bool = true;
const RUN_WARNING: bool = true;
const PLAYER_VOLUME: f64 = 100.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Preferences {
    show_hidden: Option<bool>,
    keyboard_visible: Option<bool>,
    run_warning: Option<bool>,
    player_volume: Option<f64>,
    ignore_until: Option<String>,
    sidebar_folders: Option<Vec<SidebarFolder>>,
    displays: Option<BTreeMap<String, Zoom>>,
}

impl Preferences {
    pub fn show_hidden(&self) -> bool {
        self.show_hidden.unwrap_or(SHOW_HIDDEN)
    }

    pub fn keyboard_visible(&self) -> bool {
        self.keyboard_visible.unwrap_or(KEYBOARD_VISIBLE)
    }

    pub fn run_warning(&self) -> bool {
        self.run_warning.unwrap_or(RUN_WARNING)
    }

    pub fn player_volume(&self) -> f64 {
        self.player_volume.unwrap_or(PLAYER_VOLUME)
    }

    pub fn ignore_until(&self) -> Option<&str> {
        self.ignore_until.as_deref()
    }

    pub fn sidebar_folders(&self) -> Option<&[SidebarFolder]> {
        self.sidebar_folders.as_deref()
    }

    pub fn zoom(&self, display: &str) -> Zoom {
        self.displays
            .as_ref()
            .and_then(|displays| displays.get(display))
            .copied()
            .unwrap_or(Zoom::DEFAULT)
    }

    pub fn set_show_hidden(&mut self, show: bool) {
        self.show_hidden = Some(show);
    }

    pub fn set_keyboard_visible(&mut self, visible: bool) {
        self.keyboard_visible = Some(visible);
    }

    pub fn set_run_warning(&mut self, warn: bool) {
        self.run_warning = Some(warn);
    }

    pub fn set_player_volume(&mut self, volume: f64) -> Result<(), Error> {
        self.player_volume = Some(volume_from(volume).ok_or(Error::InvalidPlayerVolume)?);
        Ok(())
    }

    pub fn set_ignore_until(&mut self, version: Option<String>) {
        self.ignore_until = version;
    }

    pub fn set_sidebar_folders(&mut self, folders: Vec<SidebarFolder>) {
        self.sidebar_folders = Some(folders);
    }

    pub fn set_zoom(&mut self, display: &str, zoom: Zoom) {
        let displays = self.displays.get_or_insert_default();
        if zoom == Zoom::DEFAULT {
            displays.remove(display);
        } else {
            displays.insert(display.to_owned(), zoom);
        }
    }

    pub fn read(mut table: Table) -> (Self, Table, Option<Error>) {
        let mut preferences = Self::default();
        let mut problems = Vec::new();
        preferences.show_hidden = boolean(&mut table, "show_hidden", &mut problems);
        preferences.keyboard_visible = boolean(&mut table, "keyboard_visible", &mut problems);
        preferences.run_warning = boolean(&mut table, "run_warning", &mut problems);
        if let Some(value) = table.remove("player_volume") {
            preferences.player_volume = volume_value(&value);
            if preferences.player_volume.is_none() {
                problems.push(Error::InvalidPlayerVolume);
            }
        }
        match table.remove("ignore_until") {
            None => {}
            Some(Value::String(version)) => preferences.ignore_until = Some(version),
            Some(_) => problems.push(Error::InvalidIgnoreUntil),
        }
        if let Some(value) = table.remove("sidebar_folders") {
            let (folders, bad) = folders_value(&value);
            preferences.sidebar_folders = folders;
            if bad {
                problems.push(Error::InvalidSidebarFolders);
            }
        }
        match table.remove("displays") {
            None => {}
            Some(Value::Table(displays)) => {
                let mut zooms = BTreeMap::new();
                for (display, value) in displays {
                    match zoom_value(&value) {
                        Some(zoom) => {
                            zooms.insert(display, zoom);
                        }
                        None => problems.push(Error::InvalidZoom { display }),
                    }
                }
                preferences.displays = Some(zooms);
            }
            Some(_) => problems.push(Error::NotDisplays),
        }
        (preferences, table, problems.into_iter().next())
    }

    pub fn write(&self, rest: &Table) -> Table {
        let mut table = rest.clone();
        let mut put = |key: &str, value: Option<Value>| {
            if let Some(value) = value {
                table.insert(key.to_owned(), value);
            }
        };
        put("show_hidden", self.show_hidden.map(Value::Boolean));
        put(
            "keyboard_visible",
            self.keyboard_visible.map(Value::Boolean),
        );
        put("run_warning", self.run_warning.map(Value::Boolean));
        put("player_volume", self.player_volume.map(Value::Float));
        put("ignore_until", self.ignore_until.clone().map(Value::String));
        put(
            "sidebar_folders",
            self.sidebar_folders
                .as_ref()
                .map(|folders| Value::Array(folders.iter().map(folder_entry).collect())),
        );
        put(
            "displays",
            self.displays.as_ref().map(|displays| {
                Value::Table(
                    displays
                        .iter()
                        .map(|(display, zoom)| {
                            (display.clone(), Value::Integer(i64::from(zoom.percent())))
                        })
                        .collect(),
                )
            }),
        );
        table
    }
}

fn boolean(table: &mut Table, key: &'static str, problems: &mut Vec<Error>) -> Option<bool> {
    if let Value::Boolean(value) = table.remove(key)? {
        Some(value)
    } else {
        problems.push(Error::NotBool { key });
        None
    }
}

fn volume_from(volume: f64) -> Option<f64> {
    (volume.is_finite() && (0.0..=100.0).contains(&volume)).then_some(volume)
}

fn volume_value(value: &Value) -> Option<f64> {
    volume_from(
        value
            .as_float()
            .or_else(|| value.as_integer().map(|v| v as f64))?,
    )
}

fn folders_value(value: &Value) -> (Option<Vec<SidebarFolder>>, bool) {
    let Some(items) = value.as_array() else {
        return (None, true);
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
    let kept = !bad || !folders.is_empty();
    (kept.then_some(folders), bad)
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

fn folder_entry(folder: &SidebarFolder) -> Value {
    let mut entry = Table::new();
    entry.insert("path".to_owned(), Value::String(uri::encode(&folder.path)));
    if let Some(label) = &folder.label {
        entry.insert("label".to_owned(), Value::String(label.clone()));
    }
    Value::Table(entry)
}

fn zoom_value(value: &Value) -> Option<Zoom> {
    value.as_integer().and_then(Zoom::from_percent)
}

#[cfg(test)]
mod tests;
