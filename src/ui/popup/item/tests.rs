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
        add_to_steam: true,
        make_executable: true,
    };
    assert_eq!(
        labels(Applies::File(file)),
        [
            "Play",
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
        labels(Applies::Folder),
        ["Cut", "Copy", "Rename", "Compress", "Trash", "Delete"]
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
