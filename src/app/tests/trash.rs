use super::*;
use crate::app::actions::{Action, Tile};
use crate::files::trash::tests::in_own_trash;
use crate::platform::storage::{Event, Volume};

fn open_trash(pad: &mut Pad) {
    let trash = pad
        .app()
        .places
        .iter()
        .position(|p| matches!(p.kind, crate::app::PlaceKind::Trash))
        .unwrap();
    pad.go_to_sidebar_row(0);
    for _ in 0..trash {
        pad.press(Down);
    }
    pad.press(A);
}

fn names(pad: &Pad) -> Vec<String> {
    pad.app()
        .browser
        .entries()
        .iter()
        .map(|e| e.name.clone())
        .collect()
}

#[test]
fn trash_lists_restores_and_empties() {
    in_own_trash(
        "app::tests::trash::trash_lists_restores_and_empties",
        |_| {
            let mut pad = Pad::new(|home| {
                fs::write(home.join("note.txt"), "hello").unwrap();
                fs::write(home.join("keep.txt"), "keep").unwrap();
                ::trash::delete(home.join("note.txt")).unwrap();
            });
            open_trash(&mut pad);
            assert!(pad.app().shows_trash());
            assert_eq!(names(&pad), ["note.txt"]);
            assert!(matches!(
                pad.app().tile(0),
                Some(Tile::Action(Action::EmptyTrash))
            ));
            assert!(matches!(
                pad.app().tile(1),
                Some(Tile::Action(Action::Select))
            ));
            assert_eq!(pad.app().focus, Focus::Grid);
            assert_eq!(pad.selected_name(), "note.txt");
            assert!(
                pad.app()
                    .highlighted()
                    .1
                    .ends_with(&format!("from {}", pad.home.path().display()))
            );

            pad.press(B);
            assert!(pad.app().shows_trash());

            pad.press(A);
            assert_eq!(pad.item_popup().unwrap().labels(), ["Restore", "Delete"]);
            pad.press(A);
            pad.until("the restore", |app| app.browser.entries().is_empty());
            assert_eq!(fs::read_to_string(pad.path("note.txt")).unwrap(), "hello");

            ::trash::delete(pad.path("keep.txt")).unwrap();
            pad.until("the trash to refresh itself", |app| {
                app.browser.entries().iter().any(|e| e.name == "keep.txt")
            });

            pad.go_to_action(Action::EmptyTrash);
            pad.press(A);
            assert!(pad.item_popup().is_some());
            pad.press(B);
            assert!(pad.item_popup().is_none());
            assert_eq!(names(&pad), ["keep.txt"]);

            pad.presses(&[A, Right, A]);
            pad.until("the trash to empty", |app| app.browser.entries().is_empty());
            assert!(!pad.path("keep.txt").exists());
            assert_eq!(pad.notice().as_deref(), Some("Deleted keep.txt"));
        },
    );
}

#[test]
fn trash_refreshes_when_drives_change() {
    in_own_trash(
        "app::tests::trash::trash_refreshes_when_drives_change",
        |_| {
            let mut pad = Pad::new(|home| fs::write(home.join("late.txt"), "late").unwrap());
            open_trash(&mut pad);
            assert!(pad.app().shows_trash() && pad.app().browser.entries().is_empty());

            ::trash::delete(pad.path("late.txt")).unwrap();
            pad.harness
                .state_mut()
                .storage
                .inject(Event::Changed(vec![Volume {
                    id: "sd".into(),
                    label: "SD Card".into(),
                    mount: None,
                    drive: "sd".into(),
                }]));
            pad.until("the trash to list it", |app| {
                app.browser.entries().iter().any(|e| e.name == "late.txt")
            });
        },
    );
}

#[test]
fn trash_actions_touch_only_the_items_they_asked_about() {
    in_own_trash(
        "app::tests::trash::trash_actions_touch_only_the_items_they_asked_about",
        |_| {
            let mut pad = Pad::new(|home| {
                for name in ["a.txt", "b.txt", "late.txt"] {
                    fs::write(home.join(name), name).unwrap();
                }
                ::trash::delete(home.join("a.txt")).unwrap();
                ::trash::delete(home.join("b.txt")).unwrap();
            });
            open_trash(&mut pad);
            pad.until("both trashed items", |app| app.browser.entries().len() == 2);
            let first = pad.selected_name();
            pad.press(A);
            assert_eq!(pad.item_popup().unwrap().labels(), ["Restore", "Delete"]);
            pad.presses(&[Right, A, Right, A]);
            pad.until("the delete", |app| app.browser.entries().len() == 1);
            let second = names(&pad).remove(0);
            assert_ne!(second, first);

            pad.go_to_action(Action::EmptyTrash);
            pad.press(A);
            assert!(pad.item_popup().is_some());
            ::trash::delete(pad.path("late.txt")).unwrap();
            pad.until("the trash to list the late item", |app| {
                app.browser.entries().iter().any(|e| e.name == "late.txt")
            });
            assert!(pad.item_popup().is_some());
            pad.presses(&[Right, A]);
            pad.until("the trash to hold only the late item", |app| {
                app.browser
                    .entries()
                    .iter()
                    .map(|e| e.name.as_str())
                    .eq(["late.txt"])
            });
        },
    );
}
