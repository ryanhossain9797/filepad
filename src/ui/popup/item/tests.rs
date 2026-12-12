use super::*;

fn labels(subjects: &[Subject]) -> Vec<&'static str> {
    ItemPopup::new(Vec::new(), subjects).labels()
}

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
fn trashed_items_offer_restore_and_delete() {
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
    popup.handle(Input::Down);
    assert_eq!(popup.selected_label(), "Edit");
    popup.handle(Input::Down);
    assert_eq!(popup.selected_label(), "Delete");
    popup.handle(Input::Right);
    assert_eq!(popup.selected_label(), "Delete");
    popup.handle(Input::Up);
    assert_eq!(popup.selected_label(), "Edit");
}

#[test]
fn cancelling_a_confirmation_returns_to_the_actions() {
    let mut popup = ItemPopup::new(Vec::new(), &[PLAIN]);
    for _ in 0..6 {
        popup.handle(Input::Right);
    }
    assert_eq!(popup.selected_label(), "Delete");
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
