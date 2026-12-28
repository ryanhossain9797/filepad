use std::cmp::Reverse;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

use trash::TrashItem;
use trash::os_limited;
use trash::{Error, TrashItemSize};

use crate::files::entries::{Entry, Kind, Object};
use crate::files::file_type::FileType;
use crate::platform::fs as native;

pub fn home() -> PathBuf {
    dirs::data_dir().unwrap_or_default().join("Trash")
}

pub fn list() -> Result<(Vec<Entry>, Vec<TrashItem>), String> {
    let mut items = os_limited::list().map_err(|error| describe(&error))?;
    items.sort_by_key(|item| Reverse(item.time_deleted));
    let entries = items.iter().map(entry).collect();
    Ok((entries, items))
}

pub fn key(item: &TrashItem) -> PathBuf {
    PathBuf::from(&item.id)
}

/// Items from `trashed` whose key is in `targets`, kept in `trashed` order.
/// Builds the lookup set once, so matching is linear in the number of items.
pub fn matching(trashed: &[TrashItem], targets: &[PathBuf]) -> Vec<TrashItem> {
    let wanted: HashSet<&Path> = targets.iter().map(PathBuf::as_path).collect();
    trashed
        .iter()
        .filter(|item| wanted.contains(key(item).as_path()))
        .cloned()
        .collect()
}

fn entry(item: &TrashItem) -> Entry {
    let name = item.name.to_string_lossy().into_owned();
    let size = os_limited::metadata(item).map(|meta| meta.size);
    let (kind, size) = match size {
        Ok(TrashItemSize::Entries(_)) => (Kind::Folder, 0),
        Ok(TrashItemSize::Bytes(bytes)) => (Kind::File, bytes),
        Err(_) => (Kind::File, 0),
    };
    Entry {
        path: key(item),
        file_type: FileType::of(&item.original_path(), false),
        hidden: native::is_hidden(&name, None),
        name,
        kind,
        object: Object::Unknown,
        size,
        runnable: false,
        executable: None,
        sniff: false,
        modified: None,
    }
}

pub fn restore(mut items: Vec<TrashItem>) -> Result<(), String> {
    items.retain(still_trashed);
    os_limited::restore_all(items).map_err(|error| describe(&error))
}

pub fn purge(items: &[TrashItem]) -> Result<(), String> {
    let left = items.iter().filter(|item| still_trashed(item));
    os_limited::purge_all(left).map_err(|error| describe(&error))
}

fn still_trashed(item: &TrashItem) -> bool {
    Path::new(&item.id).exists()
}

fn describe(error: &Error) -> String {
    match error {
        Error::RestoreCollision { path, .. } => format!(
            "something called {} is already in {}",
            name(path),
            path.parent().unwrap_or(path).display()
        ),
        Error::RestoreTwins { path, .. } => {
            format!("more than one of them came from {}", path.display())
        }
        #[cfg(target_os = "linux")]
        Error::FileSystem { path, source } => format!("{}: {source}", path.display()),
        Error::CouldNotAccess { target } => format!("can't reach {target}"),
        Error::Unknown { description } | Error::Os { description, .. } => description.clone(),
        other => format!("{other:?}"),
    }
}

fn name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

#[cfg(test)]
pub mod tests;
