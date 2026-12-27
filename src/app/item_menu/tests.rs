use super::*;

const PLAIN: Facts = Facts {
    regular: true,
    text: true,
    media: false,
    archive: false,
    viewable: false,
    program: false,
    executable: Some(false),
    launcher: false,
};
const STEAM: Context = Context { steam: true };
const NO_STEAM: Context = Context { steam: false };

fn file(facts: Facts) -> Subject {
    Subject::File(facts)
}

fn available(subjects: &[Subject], context: Context) -> Vec<&'static str> {
    let menu = ItemMenu::new(vec![PathBuf::new(); subjects.len()], subjects, context);
    let mut labels = menu.popup.enabled_labels();
    labels.retain(|&label| label != "Enable all");
    labels
}

const EVERY: [&str; 15] = [
    "Play",
    "View",
    "Run",
    "Add to Steam",
    "Add to sidebar",
    "Cut",
    "Copy",
    "Rename",
    "Edit",
    "Make executable",
    "Compress",
    "Extract",
    "Trash",
    "Delete",
    "Enable all",
];

#[test]
fn every_option_is_always_listed_in_the_same_place() {
    let folder = Subject::Folder { in_sidebar: true };
    for subjects in [&[file(PLAIN)][..], &[folder], &[file(PLAIN), folder]] {
        let menu = ItemMenu::new(vec![PathBuf::new(); subjects.len()], subjects, STEAM);
        assert_eq!(menu.popup.labels(), EVERY);
    }
}

#[test]
fn a_plain_file_offers_rename_and_edit() {
    assert_eq!(
        available(&[file(PLAIN)], STEAM),
        [
            "Cut", "Copy", "Rename", "Edit", "Compress", "Trash", "Delete"
        ]
    );
}

#[test]
fn media_and_images_offer_play_and_view() {
    let video = Facts {
        text: false,
        media: true,
        ..PLAIN
    };
    let image = Facts {
        text: false,
        viewable: true,
        ..PLAIN
    };
    let heic = Facts {
        text: false,
        ..PLAIN
    };
    assert_eq!(available(&[file(video)], STEAM)[0], "Play");
    assert_eq!(available(&[file(image)], STEAM)[0], "View");
    assert_eq!(available(&[file(heic)], STEAM)[0], "Cut");
}

#[test]
fn a_downloaded_program_offers_make_executable_then_add_to_steam() {
    let downloaded = Facts {
        program: true,
        ..PLAIN
    };
    let executable = Facts {
        executable: Some(true),
        ..downloaded
    };
    assert!(available(&[file(downloaded)], STEAM).contains(&"Make executable"));
    assert!(!available(&[file(downloaded)], STEAM).contains(&"Add to Steam"));
    assert!(!available(&[file(downloaded)], STEAM).contains(&"Run"));
    assert!(!available(&[file(executable)], STEAM).contains(&"Make executable"));
    assert_eq!(
        available(&[file(executable)], STEAM)[..2],
        ["Run", "Add to Steam"]
    );
    assert!(!available(&[file(executable), file(executable)], STEAM).contains(&"Run"));
}

#[test]
fn add_to_steam_needs_steam_and_a_launcher_or_program() {
    let launcher = Facts {
        launcher: true,
        ..PLAIN
    };
    assert!(available(&[file(launcher)], STEAM).contains(&"Add to Steam"));
    assert!(!available(&[file(launcher)], NO_STEAM).contains(&"Add to Steam"));
    assert!(!available(&[file(PLAIN)], STEAM).contains(&"Add to Steam"));
}

#[test]
fn files_without_modes_never_offer_make_executable() {
    let windows = Facts {
        program: true,
        executable: None,
        ..PLAIN
    };
    assert!(!available(&[file(windows)], STEAM).contains(&"Make executable"));
}

#[test]
fn a_folder_not_in_the_sidebar_offers_adding_it_first() {
    assert_eq!(
        available(&[Subject::Folder { in_sidebar: false }], STEAM),
        [
            "Add to sidebar",
            "Cut",
            "Copy",
            "Rename",
            "Compress",
            "Trash",
            "Delete"
        ]
    );
    assert_eq!(
        available(&[Subject::Folder { in_sidebar: true }], STEAM),
        ["Cut", "Copy", "Rename", "Compress", "Trash", "Delete"]
    );
}

#[test]
fn a_group_offers_extract_only_when_every_item_is_an_archive() {
    let archive = file(Facts {
        archive: true,
        ..PLAIN
    });
    let folder = Subject::Folder { in_sidebar: false };
    assert_eq!(
        available(&[archive, archive], STEAM),
        ["Cut", "Copy", "Compress", "Extract", "Trash", "Delete"]
    );
    assert_eq!(
        available(&[archive, file(PLAIN)], STEAM),
        ["Cut", "Copy", "Compress", "Trash", "Delete"]
    );
    assert!(!available(&[archive, folder], STEAM).contains(&"Extract"));
}

#[test]
fn trashed_items_offer_only_restore_and_delete() {
    let menu = ItemMenu::trashed(vec![PathBuf::new(); 2]);
    assert_eq!(menu.popup.labels(), ["Restore", "Delete"]);
    assert_eq!(menu.popup.enabled_labels(), ["Restore", "Delete"]);
}

#[test]
fn trash_and_delete_ask_first_with_the_item_count() {
    let one = ItemAction::Delete.choice(1);
    assert_eq!(
        one.confirm.unwrap().prompt,
        "Delete forever? This can't be undone."
    );
    let many = ItemAction::Trash.choice(3);
    assert_eq!(many.confirm.unwrap().prompt, "Move 3 items to Trash?");
    assert!(ItemAction::Copy.choice(1).confirm.is_none());
    assert!(ItemAction::Delete.choice(1).danger);
}

#[test]
fn edit_needs_text() {
    let binary = Facts {
        text: false,
        ..PLAIN
    };
    assert!(available(&[file(PLAIN)], STEAM).contains(&"Edit"));
    assert!(!available(&[file(binary)], STEAM).contains(&"Edit"));
}

fn fifo(path: &std::path::Path, mode: &str) {
    let made = std::process::Command::new("mkfifo")
        .args(["-m", mode])
        .arg(path)
        .status()
        .unwrap();
    assert!(made.success());
}

fn listed() -> (tempfile::TempDir, Vec<Entry>) {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let write = |name: &str, contents: &[u8], mode: u32| {
        std::fs::write(dir.join(name), contents).unwrap();
        std::fs::set_permissions(dir.join(name), std::fs::Permissions::from_mode(mode)).unwrap();
    };
    write("game.x86_64", b"\x7fELF\x02\x01\x01\0", 0o755);
    write("tool", b"\x7fELF\x02\x01\x01\0", 0o755);
    write("run.sh", b"#!/bin/sh\n", 0o755);
    write("setup.sh", b"#!/bin/sh\n", 0o644);
    symlink(dir.join("game.x86_64"), dir.join("link.x86_64")).unwrap();
    symlink(dir.join("gone.x86_64"), dir.join("broken.x86_64")).unwrap();
    symlink(dir.join("loop"), dir.join("loop")).unwrap();
    fifo(&dir.join("pipe.run"), "755");
    fifo(&dir.join("pipe.sh"), "644");
    fifo(&dir.join("stream"), "644");
    let entries = crate::files::entries::load_dir(dir).unwrap();
    (tmp, entries)
}

#[rstest::rstest]
#[case::regular_program("game.x86_64", Object::Regular, [true, false, false])]
#[case::program_by_contents("tool", Object::Regular, [true, false, false])]
#[case::script("run.sh", Object::Regular, [true, false, true])]
#[case::script_without_the_bit("setup.sh", Object::Regular, [false, true, true])]
#[case::link_to_a_program("link.x86_64", Object::Regular, [true, false, false])]
#[case::broken_link("broken.x86_64", Object::Unknown, [false, false, false])]
#[case::link_loop("loop", Object::Unknown, [false, false, false])]
#[case::pipe_with_the_bit("pipe.run", Object::Special, [false, false, false])]
#[case::pipe_named_as_a_script("pipe.sh", Object::Special, [false, false, false])]
#[case::pipe_named_nothing("stream", Object::Special, [false, false, false])]
fn what_an_entry_is_decides_run_make_executable_and_edit(
    #[case] name: &str,
    #[case] object: Object,
    #[case] offered: [bool; 3],
) {
    let (_tmp, entries) = listed();
    let entry = entries.iter().find(|e| e.name == name).unwrap();
    assert_eq!(entry.object, object, "{name}");
    let labels = available(&[file(Facts::of(entry, true))], STEAM);
    let got = ["Run", "Make executable", "Edit"].map(|label| labels.contains(&label));
    assert_eq!(got, offered, "{name} offers {labels:?}");
    assert!(
        labels.contains(&"Cut") && labels.contains(&"Delete"),
        "{name}"
    );
    for action in [
        ItemAction::Run,
        ItemAction::Edit,
        ItemAction::MakeExecutable,
    ] {
        assert_eq!(
            action.refusal(std::slice::from_ref(entry)).is_some(),
            object != Object::Regular,
            "{name} {action:?}"
        );
    }
}
