use super::*;

fn labels(subjects: &[Subject]) -> Vec<&'static str> {
    let mut labels = ItemPopup::new(Vec::new(), subjects).enabled_labels();
    labels.retain(|&label| label != "Enable all");
    labels
}

const EVERY: [&str; 14] = [
    "Play",
    "View",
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

const PLAIN: Subject = Subject::File(FileFacts {
    archive: false,
    playable: false,
    viewable: false,
    add_to_steam: false,
    make_executable: false,
});

const ARCHIVE: Subject = Subject::File(FileFacts {
    archive: true,
    playable: false,
    viewable: false,
    add_to_steam: false,
    make_executable: false,
});

#[test]
fn a_plain_file_offers_rename_and_edit() {
    assert_eq!(
        labels(&[PLAIN]),
        [
            "Cut", "Copy", "Rename", "Edit", "Compress", "Trash", "Delete"
        ]
    );
}

#[test]
fn a_file_offers_what_its_contents_allow_in_order() {
    let file = FileFacts {
        archive: true,
        playable: true,
        viewable: true,
        add_to_steam: true,
        make_executable: true,
    };
    assert_eq!(
        labels(&[Subject::File(file)]),
        [
            "Play",
            "View",
            "Add to Steam",
            "Cut",
            "Copy",
            "Rename",
            "Edit",
            "Make executable",
            "Compress",
            "Extract",
            "Trash",
            "Delete"
        ]
    );
}

#[test]
fn every_option_is_always_listed_in_the_same_place() {
    let folder = Subject::Folder { in_sidebar: true };
    for subjects in [
        &[PLAIN][..],
        &[folder],
        &[PLAIN, folder],
        &[ARCHIVE, ARCHIVE],
    ] {
        assert_eq!(ItemPopup::new(Vec::new(), subjects).labels(), EVERY);
    }
}

#[test]
fn enable_all_enables_every_option_then_greys_itself() {
    let mut popup = ItemPopup::new(Vec::new(), &[PLAIN, PLAIN]);
    assert!(popup.enabled_labels().contains(&"Enable all"));
    while popup.selected_label() != "Enable all" {
        popup.handle(Input::Right);
    }
    assert!(matches!(popup.handle(Input::Confirm), Outcome::Stay));
    assert_eq!(popup.enabled_labels(), &EVERY[..13]);
    assert!(matches!(popup.handle(Input::Confirm), Outcome::Stay));
    while popup.selected_label() != "Rename" {
        popup.handle(Input::Left);
    }
    assert!(matches!(
        popup.handle(Input::Confirm),
        Outcome::Run(ItemAction::Rename)
    ));
}

#[test]
fn a_greyed_option_does_nothing_until_enabled() {
    let mut popup = ItemPopup::new(Vec::new(), &[PLAIN]);
    while popup.selected_label() != "Play" {
        popup.handle(Input::Left);
    }
    assert!(matches!(popup.handle(Input::Confirm), Outcome::Stay));
    assert!(popup.confirming.is_none());
}

#[test]
fn the_popup_opens_on_the_first_option_that_applies() {
    assert_eq!(ItemPopup::new(Vec::new(), &[PLAIN]).selected_label(), "Cut");
    let video = Subject::File(FileFacts {
        playable: true,
        ..FileFacts::default()
    });
    assert_eq!(
        ItemPopup::new(Vec::new(), &[video]).selected_label(),
        "Play"
    );
}

#[test]
fn a_folder_offers_rename_but_no_file_actions() {
    assert_eq!(
        labels(&[Subject::Folder { in_sidebar: true }]),
        ["Cut", "Copy", "Rename", "Compress", "Trash", "Delete"]
    );
}

#[test]
fn a_folder_not_in_the_sidebar_offers_adding_it_first() {
    assert_eq!(
        labels(&[Subject::Folder { in_sidebar: false }]),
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
}

#[test]
fn a_group_never_offers_single_item_actions() {
    let folder = Subject::Folder { in_sidebar: false };
    assert_eq!(
        labels(&[PLAIN, folder]),
        ["Cut", "Copy", "Compress", "Trash", "Delete"]
    );
    assert_eq!(
        labels(&[ARCHIVE, ARCHIVE]),
        ["Cut", "Copy", "Compress", "Extract", "Trash", "Delete"]
    );
}

#[test]
fn a_group_offers_extract_only_when_every_item_is_an_archive() {
    assert!(!labels(&[ARCHIVE, PLAIN]).contains(&"Extract"));
    assert!(!labels(&[ARCHIVE, Subject::Folder { in_sidebar: true }]).contains(&"Extract"));
}

#[test]
fn trashed_items_offer_only_restore_and_delete() {
    assert_eq!(
        ItemPopup::new(Vec::new(), &[Subject::Trashed]).labels(),
        ["Restore", "Delete"]
    );
    assert_eq!(labels(&[Subject::Trashed]), ["Restore", "Delete"]);
    assert_eq!(
        labels(&[Subject::Trashed, Subject::Trashed]),
        ["Restore", "Delete"]
    );
}

#[test]
fn every_action_moves_through_the_grid() {
    let mut popup = ItemPopup::new(Vec::new(), &[PLAIN]);
    assert_eq!(popup.selected_label(), "Cut");
    for (input, label) in [
        (Input::Down, "Edit"),
        (Input::Down, "Extract"),
        (Input::Down, "Enable all"),
        (Input::Right, "Enable all"),
        (Input::Up, "Extract"),
        (Input::Left, "Compress"),
    ] {
        popup.handle(input);
        assert_eq!(popup.selected_label(), label);
    }
}

#[test]
fn cancelling_a_confirmation_returns_to_the_actions() {
    let mut popup = ItemPopup::new(Vec::new(), &[PLAIN]);
    while popup.selected_label() != "Delete" {
        popup.handle(Input::Right);
    }
    assert!(matches!(popup.handle(Input::Confirm), Outcome::Stay));
    assert!(matches!(popup.handle(Input::Back), Outcome::Stay));
    assert_eq!(popup.selected_label(), "Delete");
    assert!(matches!(popup.handle(Input::Back), Outcome::Close));
}

#[test]
fn a_confirmation_on_its_own_closes_when_cancelled() {
    let mut popup = ItemPopup::confirm(Vec::new(), ItemAction::Delete);
    assert!(matches!(popup.handle(Input::Back), Outcome::Close));
    let mut popup = ItemPopup::confirm(Vec::new(), ItemAction::Delete);
    assert!(matches!(popup.handle(Input::Confirm), Outcome::Close));
    let mut popup = ItemPopup::confirm(Vec::new(), ItemAction::Delete);
    popup.handle(Input::Right);
    assert!(matches!(
        popup.handle(Input::Confirm),
        Outcome::Run(ItemAction::Delete)
    ));
}
