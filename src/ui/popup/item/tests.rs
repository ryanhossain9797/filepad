use super::*;

fn labels(applies: Applies) -> Vec<&'static str> {
    ItemPopup::new(Vec::new(), applies).labels()
}

#[test]
fn a_plain_file_offers_rename_and_edit() {
    assert_eq!(
        labels(Applies::File(FileActions::default())),
        [
            "Cut", "Copy", "Rename", "Edit", "Compress", "Trash", "Delete"
        ]
    );
}

#[test]
fn a_file_offers_what_its_contents_allow_in_order() {
    let file = FileActions {
        archive: true,
        playable: true,
        viewable: true,
        add_to_steam: true,
        make_executable: true,
    };
    assert_eq!(
        labels(Applies::File(file)),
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
        labels(Applies::Folder {
            add_to_sidebar: false
        }),
        ["Cut", "Copy", "Rename", "Compress", "Trash", "Delete"]
    );
}

#[test]
fn a_folder_not_in_the_sidebar_offers_adding_it_first() {
    assert_eq!(
        labels(Applies::Folder {
            add_to_sidebar: true
        }),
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
    assert_eq!(
        labels(Applies::Many { archives: false }),
        ["Cut", "Copy", "Compress", "Trash", "Delete"]
    );
    assert_eq!(
        labels(Applies::Many { archives: true }),
        ["Cut", "Copy", "Compress", "Extract", "Trash", "Delete"]
    );
}

#[test]
fn trashed_items_offer_restore_and_delete() {
    assert_eq!(labels(Applies::Trashed), ["Restore", "Delete"]);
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
