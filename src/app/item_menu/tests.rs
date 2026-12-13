use super::*;

const PLAIN: Facts = Facts {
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
