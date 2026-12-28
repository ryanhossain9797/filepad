use std::fs;
use std::path::Path;

use super::*;

const CHILD: &str = "FILEPAD_TEST_TRASH_CHILD";

pub fn in_own_trash(test: &str, run: impl FnOnce(&Path)) {
    if let Some(home) = std::env::var_os(CHILD) {
        run(Path::new(&home));
        return;
    }
    let home = tempfile::tempdir().unwrap();
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test, "--nocapture", "--test-threads=1"])
        .env(CHILD, home.path())
        .env("HOME", home.path())
        .env("XDG_DATA_HOME", home.path().join(".local/share"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}

fn listed_from(home: &Path) -> (Vec<Entry>, Vec<TrashItem>) {
    let (entries, items) = list().unwrap();
    entries
        .into_iter()
        .zip(items)
        .filter(|(_, item)| item.original_parent.starts_with(home))
        .unzip()
}

#[test]
fn trashed_items_are_listed_restored_and_deleted_forever() {
    in_own_trash(
        "files::trash::tests::trashed_items_are_listed_restored_and_deleted_forever",
        |home| {
            fs::write(home.join("note.txt"), "hello").unwrap();
            fs::create_dir(home.join("photos")).unwrap();
            fs::write(home.join("photos/a.jpg"), "a").unwrap();
            ::trash::delete_all([home.join("note.txt"), home.join("photos")]).unwrap();

            let (mut entries, items) = listed_from(home);
            assert_eq!(entries.len(), 2);
            let keys: Vec<PathBuf> = items.iter().map(key).collect();
            assert!(entries.iter().all(|e| keys.contains(&e.path)));
            entries.sort_by(|a, b| a.name.cmp(&b.name));
            let [note, photos] = entries.as_slice() else {
                unreachable!()
            };
            assert_eq!((note.name.as_str(), note.size), ("note.txt", 5));
            assert!(note.kind == Kind::File && note.file_type == FileType::Text);
            assert!(photos.name == "photos" && photos.kind == Kind::Folder);

            let (restored, purged): (Vec<_>, Vec<_>) =
                items.into_iter().partition(|item| item.name == "note.txt");
            restore(restored).unwrap();
            assert_eq!(fs::read_to_string(home.join("note.txt")).unwrap(), "hello");
            purge(&purged).unwrap();
            assert!(!home.join("photos").exists());
            assert!(listed_from(home).0.is_empty());
            assert!(
                fs::read_dir(home.join(".local/share/Trash/files"))
                    .unwrap()
                    .next()
                    .is_none()
            );
        },
    );
}

#[test]
fn restoring_over_something_new_says_what_is_in_the_way() {
    in_own_trash(
        "files::trash::tests::restoring_over_something_new_says_what_is_in_the_way",
        |home| {
            fs::write(home.join("note.txt"), "old").unwrap();
            ::trash::delete(home.join("note.txt")).unwrap();
            fs::write(home.join("note.txt"), "new").unwrap();
            let (_, items) = listed_from(home);
            let why = restore(items).unwrap_err();
            assert_eq!(
                why,
                format!("something called note.txt is already in {}", home.display())
            );
            assert_eq!(fs::read_to_string(home.join("note.txt")).unwrap(), "new");
            assert_eq!(listed_from(home).0.len(), 1);
        },
    );
}

#[test]
fn what_already_left_the_trash_is_skipped() {
    in_own_trash(
        "files::trash::tests::what_already_left_the_trash_is_skipped",
        |home| {
            fs::write(home.join("a.txt"), "a").unwrap();
            fs::write(home.join("b.txt"), "b").unwrap();
            ::trash::delete_all([home.join("a.txt"), home.join("b.txt")]).unwrap();
            let (_, items) = listed_from(home);
            let gone: Vec<_> = items
                .iter()
                .filter(|i| i.name == "a.txt")
                .cloned()
                .collect();
            restore(gone).unwrap();

            purge(&items).unwrap();
            assert!(listed_from(home).0.is_empty());
            restore(items).unwrap();
            assert_eq!(fs::read_to_string(home.join("a.txt")).unwrap(), "a");
            assert!(!home.join("b.txt").exists());
        },
    );
}

#[test]
fn selection_matches_confirmed_keys_in_trash_order() {
    in_own_trash(
        "files::trash::tests::selection_matches_confirmed_keys_in_trash_order",
        |home| {
            let names = ["a.txt", "b.txt", "c.txt", "d.txt"];
            for name in names {
                fs::write(home.join(name), name).unwrap();
            }
            ::trash::delete_all(names.map(|name| home.join(name))).unwrap();

            let named = |items: &[TrashItem], name: &str| -> Vec<PathBuf> {
                items
                    .iter()
                    .filter(|i| i.name.to_string_lossy() == name)
                    .map(key)
                    .collect()
            };

            // Snapshot taken when Empty Trash asks for confirmation.
            let (_, before) = listed_from(home);
            let mut confirmed = named(&before, "a.txt");
            confirmed.extend(named(&before, "c.txt"));
            assert_eq!(confirmed.len(), 2);

            // Trashed after confirmation: must not be selected.
            fs::write(home.join("e.txt"), "e").unwrap();
            ::trash::delete(home.join("e.txt")).unwrap();
            let (_, now) = listed_from(home);
            assert_eq!(now.len(), 5);

            let chosen = matching(&now, &confirmed);
            let expected: Vec<PathBuf> = now
                .iter()
                .map(key)
                .filter(|k| confirmed.contains(k))
                .collect();
            let actual: Vec<PathBuf> = chosen.iter().map(key).collect();
            assert_eq!(actual, expected);
            assert_eq!(actual.len(), 2);

            restore(matching(&now, &named(&now, "a.txt"))).unwrap();
            assert_eq!(fs::read_to_string(home.join("a.txt")).unwrap(), "a.txt");

            let (_, after_restore) = listed_from(home);
            purge(&matching(&after_restore, &named(&after_restore, "c.txt"))).unwrap();

            let (_, left) = listed_from(home);
            let mut left_names: Vec<String> = left
                .iter()
                .map(|i| i.name.to_string_lossy().into_owned())
                .collect();
            left_names.sort();
            assert_eq!(left_names, ["b.txt", "d.txt", "e.txt"]);
        },
    );
}

#[test]
fn the_most_recently_trashed_comes_first() {
    in_own_trash(
        "files::trash::tests::the_most_recently_trashed_comes_first",
        |home| {
            for name in ["apple.txt", "zebra.txt"] {
                fs::write(home.join(name), name).unwrap();
            }
            ::trash::delete_all([home.join("apple.txt"), home.join("zebra.txt")]).unwrap();
            let info = home.join(".local/share/Trash/info");
            for (name, date) in [
                ("zebra.txt", "2026-11-25T09:30:00"),
                ("apple.txt", "2020-01-01T10:00:00"),
            ] {
                let path = info.join(format!("{name}.trashinfo"));
                let text = fs::read_to_string(&path).unwrap();
                let dated: Vec<String> = text
                    .lines()
                    .map(|line| {
                        if line.starts_with("DeletionDate=") {
                            format!("DeletionDate={date}")
                        } else {
                            line.to_owned()
                        }
                    })
                    .collect();
                fs::write(&path, dated.join("\n") + "\n").unwrap();
            }
            let (entries, _) = listed_from(home);
            let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
            assert_eq!(names, ["zebra.txt", "apple.txt"]);
        },
    );
}
