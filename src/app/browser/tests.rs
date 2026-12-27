use std::path::{Path, PathBuf};
use std::time::Instant;

use super::{Arrival, Browser, Cursor, Failed, GridAction, Keep, Page, Refresh, Restore, Up, View};
use crate::app::Focus;
use crate::files::entries::{Entry, Kind, Object};
use crate::files::listing::Folder;
use crate::platform::storage::MountRequest;

fn file(dir: &str, name: &str) -> Entry {
    Entry {
        path: Path::new(dir).join(name),
        name: name.to_owned(),
        hidden: name.starts_with('.'),
        kind: Kind::File,
        object: Object::Regular,
        ..Entry::parent(PathBuf::new())
    }
}

fn folder(dir: &str, names: &[&str]) -> Folder {
    Folder {
        entries: names.iter().map(|name| file(dir, name)).collect(),
        resolved: PathBuf::from(dir),
        trashed: Vec::new(),
    }
}

fn cursor(sel: usize, focus: Focus, highlighted: Option<&str>) -> Cursor {
    Cursor {
        keep: Keep {
            sel,
            focus,
            scroll: false,
        },
        highlighted: highlighted.map(PathBuf::from),
    }
}

fn grid() -> Cursor {
    cursor(0, Focus::Grid, None)
}

fn names(browser: &Browser) -> Vec<&str> {
    browser.entries().iter().map(|e| e.name.as_str()).collect()
}

fn shown_at(dir: &str, names: &[&str]) -> Browser {
    let mut browser = Browser::new(PathBuf::from("/home"));
    let now = Instant::now();
    browser.open(PathBuf::from(dir), false, None, Focus::Grid, now);
    let request = browser.accept(1).unwrap();
    browser.arrive(request, folder(dir, names), None, true, grid());
    browser
}

#[test]
fn a_result_for_a_request_that_was_replaced_is_refused() {
    let mut browser = Browser::new(PathBuf::from("/home"));
    let now = Instant::now();
    browser.open(PathBuf::from("/a"), false, None, Focus::Grid, now);
    browser.open(PathBuf::from("/b"), false, None, Focus::Grid, now);
    assert!(browser.accept(1).is_none());
    assert_eq!(browser.opening().unwrap().dir, Path::new("/b"));
    let request = browser.accept(2).unwrap();
    browser.arrive(request, folder("/b", &["x"]), None, true, grid());
    assert_eq!(browser.cwd(), Path::new("/b"));
    assert!(browser.pending().is_none());
    assert!(browser.accept(1).is_none());
}

#[test]
fn opening_lands_on_the_folder_asked_for_with_the_named_entry() {
    let mut browser = shown_at("/a", &["one"]);
    browser.open(
        PathBuf::from("/b"),
        false,
        Some(PathBuf::from("/b/two")),
        Focus::Grid,
        Instant::now(),
    );
    let request = browser.accept(2).unwrap();
    let arrival = browser.arrive(request, folder("/b", &["one", "two"]), None, true, grid());
    assert_eq!(
        arrival,
        Arrival {
            fresh: true,
            entry: Some(1),
            restore: Restore::Nothing,
            focus: Some(Focus::Grid),
        }
    );
    assert!(matches!(browser.view(), View::Folder));
}

#[test]
fn opening_leaves_the_focus_alone_if_it_moved_meanwhile() {
    let mut browser = shown_at("/a", &["one"]);
    browser.open(
        PathBuf::from("/b"),
        false,
        None,
        Focus::Grid,
        Instant::now(),
    );
    let request = browser.accept(2).unwrap();
    let moved = cursor(0, Focus::Sidebar, None);
    let arrival = browser.arrive(request, folder("/b", &["one"]), None, true, moved);
    assert_eq!(arrival.focus, None);
}

#[test]
fn back_while_a_folder_opens_goes_up_from_that_folder() {
    let mut browser = shown_at("/a", &["one"]);
    browser.open(
        PathBuf::from("/b/c"),
        false,
        None,
        Focus::Grid,
        Instant::now(),
    );
    assert_eq!(
        browser.up(),
        Up::Folder {
            parent: PathBuf::from("/b"),
            came_from: PathBuf::from("/b/c"),
        }
    );
}

#[test]
fn back_stays_in_trash_settings_and_at_the_root() {
    let mut browser = shown_at("/", &[]);
    assert_eq!(browser.up(), Up::Stay);
    browser.open(PathBuf::from("/t"), true, None, Focus::Grid, Instant::now());
    assert_eq!(browser.up(), Up::Stay, "while Trash opens");
    browser.show_settings(Page::Main, PathBuf::from("/home"));
    assert_eq!(browser.up(), Up::Stay);
    browser.show_settings(Page::Diagnostics, PathBuf::from("/home"));
    assert_eq!(browser.up(), Up::Settings);
}

#[test]
fn a_refresh_keeps_the_highlighted_entry_as_it_is_when_the_listing_arrives() {
    let mut browser = shown_at("/a", &["one", "two", "three"]);
    assert_eq!(browser.refresh(Instant::now()), Refresh::List);
    let request = browser.accept(2).unwrap();
    let now = Cursor {
        keep: Keep {
            sel: 7,
            focus: Focus::Sidebar,
            scroll: true,
        },
        highlighted: Some(PathBuf::from("/a/three")),
    };
    let arrival = browser.arrive(request, folder("/a", &["one", "three"]), None, true, now);
    assert_eq!(
        arrival,
        Arrival {
            fresh: false,
            entry: Some(1),
            restore: Restore::Scroll(true),
            focus: Some(Focus::Sidebar),
        }
    );
}

#[test]
fn a_refresh_that_loses_the_highlighted_entry_restores_its_tile() {
    let mut browser = shown_at("/a", &["one", "two"]);
    browser.refresh(Instant::now());
    let request = browser.accept(2).unwrap();
    let at_two = cursor(7, Focus::Grid, Some("/a/two"));
    let arrival = browser.arrive(request, folder("/a", &["one"]), None, true, at_two);
    assert_eq!(arrival.restore, Restore::Tile(7));
    assert_eq!(arrival.entry, Some(0));
}

#[test]
fn a_refresh_while_a_folder_opens_is_dropped() {
    let mut browser = shown_at("/a", &["one"]);
    browser.open(
        PathBuf::from("/b"),
        false,
        None,
        Focus::Grid,
        Instant::now(),
    );
    assert_eq!(browser.refresh(Instant::now()), Refresh::Skip);
    assert_eq!(browser.issued(), 2);
    assert!(!browser.take_again());
}

#[test]
fn a_refresh_during_a_refresh_runs_once_more_afterwards() {
    let mut browser = shown_at("/a", &["one"]);
    assert_eq!(browser.refresh(Instant::now()), Refresh::List);
    assert_eq!(browser.refresh(Instant::now()), Refresh::Skip);
    assert_eq!(browser.issued(), 2);
    let request = browser.accept(2).unwrap();
    browser.arrive(request, folder("/a", &["one"]), None, true, grid());
    assert!(browser.take_again());
    assert!(!browser.take_again());
}

#[test]
fn opening_cancels_a_queued_refresh() {
    let mut browser = shown_at("/a", &["one"]);
    browser.refresh(Instant::now());
    browser.refresh(Instant::now());
    browser.open(
        PathBuf::from("/b"),
        false,
        None,
        Focus::Grid,
        Instant::now(),
    );
    assert!(!browser.take_again());
}

#[test]
fn a_refresh_of_a_gone_folder_climbs_to_the_nearest_one_left_and_a_failed_climb_stops() {
    let mut browser = shown_at("/a/b/c", &["one"]);
    assert_eq!(browser.refresh(Instant::now()), Refresh::List);
    let refresh = browser.accept(2).unwrap();
    assert_eq!(
        browser.failed(&refresh, Some(PathBuf::from("/a"))),
        Failed::Climb(PathBuf::from("/a"))
    );
    assert_eq!(browser.failed(&refresh, None), Failed::Report);
    browser.climb(PathBuf::from("/a"), Focus::Sidebar, Instant::now());
    let climb = browser.accept(3).unwrap();
    assert!(climb.opens());
    assert_eq!(
        browser.failed(&climb, Some(PathBuf::from("/"))),
        Failed::Report
    );
    browser.climb(PathBuf::from("/a"), Focus::Grid, Instant::now());
    let climb = browser.accept(4).unwrap();
    let arrival = browser.arrive(climb, folder("/a", &["b2"]), None, true, grid());
    assert_eq!(browser.cwd(), Path::new("/a"));
    assert_eq!(arrival.focus, Some(Focus::Grid));
    assert!(arrival.fresh);
}

#[test]
fn settings_never_refresh_and_a_failed_trash_refresh_never_climbs() {
    let mut browser = shown_at("/a", &[]);
    browser.show_settings(Page::Main, PathBuf::from("/home"));
    assert_eq!(browser.refresh(Instant::now()), Refresh::Skip);
    browser.open(PathBuf::from("/t"), true, None, Focus::Grid, Instant::now());
    let request = browser.accept(2).unwrap();
    browser.arrive(request, folder("/t", &["x"]), None, true, grid());
    assert!(browser.in_trash());
    assert_eq!(browser.refresh(Instant::now()), Refresh::List);
    let refresh = browser.accept(3).unwrap();
    assert!(refresh.trash);
    assert_eq!(
        browser.failed(&refresh, Some(PathBuf::from("/"))),
        Failed::Report
    );
}

#[test]
fn showing_settings_drops_whatever_was_pending() {
    let mut browser = shown_at("/a", &["one"]);
    browser.open(
        PathBuf::from("/b"),
        false,
        None,
        Focus::Grid,
        Instant::now(),
    );
    browser.set_mount(Some(MountRequest::fake("sd", 1)));
    browser.show_settings(Page::Diagnostics, PathBuf::from("/home"));
    assert!(browser.pending().is_none());
    assert!(browser.accept(2).is_none());
    assert!(browser.mount().is_none());
    assert!(matches!(browser.view(), View::Settings(Page::Diagnostics)));
    assert_eq!(names(&browser), ["back ../"]);
    assert_eq!(browser.drive(), None);
}

#[test]
fn only_a_failed_open_is_recovered_outside_settings() {
    let mut browser = shown_at("/a", &["one"]);
    browser.refresh(Instant::now());
    let refresh = browser.accept(2).unwrap();
    assert_eq!(browser.failed(&refresh, None), Failed::Report);
    browser.open(
        PathBuf::from("/b"),
        false,
        None,
        Focus::Grid,
        Instant::now(),
    );
    let open = browser.accept(3).unwrap();
    assert_eq!(browser.failed(&open, None), Failed::Recover);
    assert_eq!(
        browser.failed(&open, Some(PathBuf::from("/"))),
        Failed::Recover
    );
    browser.show_settings(Page::Main, PathBuf::from("/home"));
    assert_eq!(browser.failed(&open, None), Failed::Report);
}

#[test]
fn the_same_folder_listed_again_is_not_fresh_but_the_trash_at_its_path_is() {
    let mut browser = shown_at("/t", &["one"]);
    browser.open(
        PathBuf::from("/t"),
        false,
        None,
        Focus::Grid,
        Instant::now(),
    );
    let request = browser.accept(2).unwrap();
    let again = browser.arrive(request, folder("/t", &["one"]), None, true, grid());
    assert!(!again.fresh);
    browser.open(PathBuf::from("/t"), true, None, Focus::Grid, Instant::now());
    let request = browser.accept(3).unwrap();
    let trash = browser.arrive(request, folder("/t", &["one"]), None, true, grid());
    assert!(trash.fresh);
}

#[test]
fn hidden_entries_are_left_out_of_folders_but_never_out_of_trash() {
    let mut browser = Browser::new(PathBuf::from("/home"));
    browser.open(
        PathBuf::from("/a"),
        false,
        None,
        Focus::Grid,
        Instant::now(),
    );
    let request = browser.accept(1).unwrap();
    browser.arrive(
        request,
        folder("/a", &[".dot", "seen"]),
        None,
        false,
        grid(),
    );
    assert_eq!(names(&browser), ["seen"]);
    browser.open(PathBuf::from("/t"), true, None, Focus::Grid, Instant::now());
    let request = browser.accept(2).unwrap();
    browser.arrive(
        request,
        folder("/t", &[".dot", "seen"]),
        None,
        false,
        grid(),
    );
    assert_eq!(names(&browser), [".dot", "seen"]);
}

#[test]
fn the_drive_is_kept_for_folders_only() {
    let mut browser = Browser::new(PathBuf::from("/home"));
    browser.open(
        PathBuf::from("/sd"),
        false,
        None,
        Focus::Grid,
        Instant::now(),
    );
    let request = browser.accept(1).unwrap();
    browser.arrive(
        request,
        folder("/sd", &[]),
        Some("sd".to_owned()),
        true,
        grid(),
    );
    assert_eq!(browser.drive(), Some("sd"));
    browser.open(
        PathBuf::from("/sd/.Trash"),
        true,
        None,
        Focus::Grid,
        Instant::now(),
    );
    let request = browser.accept(2).unwrap();
    browser.arrive(
        request,
        folder("/sd/.Trash", &[]),
        Some("sd".to_owned()),
        true,
        grid(),
    );
    assert_eq!(browser.drive(), None);
}

#[test]
fn a_removed_drive_is_checked_against_the_folder_being_opened() {
    let mut browser = shown_at("/sd/photos", &["one"]);
    assert!(browser.affected_by_removal(Path::new("/sd")));
    browser.open(
        PathBuf::from("/home"),
        false,
        None,
        Focus::Grid,
        Instant::now(),
    );
    assert!(!browser.affected_by_removal(Path::new("/sd")));
    browser.open(
        PathBuf::from("/usb/x"),
        false,
        None,
        Focus::Grid,
        Instant::now(),
    );
    assert!(browser.affected_by_removal(Path::new("/usb")));
}

#[test]
fn a_removed_drive_counts_through_the_resolved_folder() {
    let mut browser = Browser::new(PathBuf::from("/home"));
    browser.open(
        PathBuf::from("/home/link"),
        false,
        None,
        Focus::Grid,
        Instant::now(),
    );
    let request = browser.accept(1).unwrap();
    let mut listed = folder("/home/link", &[]);
    listed.resolved = PathBuf::from("/sd/games");
    browser.arrive(request, listed, None, true, grid());
    assert!(browser.affected_by_removal(Path::new("/sd")));
    assert_eq!(browser.resolved(), Path::new("/sd/games"));
}

#[test]
fn opening_forgets_a_mount_but_refreshing_keeps_it() {
    let mut browser = shown_at("/a", &["one"]);
    let request = MountRequest::fake("sd", 1);
    browser.set_mount(Some(request.clone()));
    browser.refresh(Instant::now());
    assert_eq!(browser.mount(), Some(&request));
    browser.open(
        PathBuf::from("/b"),
        false,
        None,
        Focus::Grid,
        Instant::now(),
    );
    assert!(browser.mount().is_none());
}

#[test]
fn only_the_mount_asked_for_finishes() {
    let mut browser = shown_at("/a", &[]);
    let asked = MountRequest::fake("sd", 2);
    browser.set_mount(Some(asked.clone()));
    assert!(!browser.mount_finished(&MountRequest::fake("sd", 1)));
    assert!(!browser.mount_finished(&MountRequest::fake("usb", 2)));
    assert_eq!(browser.mount(), Some(&asked));
    assert!(browser.mount_finished(&asked));
    assert!(browser.mount().is_none());
}

#[test]
fn nothing_is_shown_until_a_first_listing_arrives_or_settings_open() {
    let mut browser = Browser::new(PathBuf::from("/home"));
    assert!(!browser.shown());
    browser.open(
        PathBuf::from("/home"),
        false,
        None,
        Focus::Grid,
        Instant::now(),
    );
    assert!(!browser.shown());
    let request = browser.accept(1).unwrap();
    browser.arrive(request, folder("/home", &[]), None, true, grid());
    assert!(browser.shown());
    let mut settings = Browser::new(PathBuf::from("/home"));
    settings.show_settings(Page::Main, PathBuf::from("/home"));
    assert!(settings.shown());
}

#[test]
fn a_refresh_is_never_taken_for_an_open() {
    let mut browser = shown_at("/a", &["one"]);
    browser.refresh(Instant::now());
    assert!(browser.pending().is_some());
    assert!(browser.opening().is_none());
    assert_eq!(
        browser.up(),
        Up::Folder {
            parent: PathBuf::from("/"),
            came_from: PathBuf::from("/a"),
        }
    );
}

#[test]
fn only_moving_to_the_sidebar_is_allowed_on_the_grid_while_a_folder_opens() {
    let every = [
        GridAction::Select(1),
        GridAction::Activate(1),
        GridAction::Menu,
        GridAction::ToSidebar,
    ];
    let mut browser = shown_at("/a", &["one", "two"]);
    assert!(every.iter().all(|&action| browser.allows(action)));
    assert_eq!(browser.refresh(Instant::now()), Refresh::List);
    assert!(every.iter().all(|&action| browser.allows(action)));
    browser.open(
        PathBuf::from("/b"),
        false,
        None,
        Focus::Grid,
        Instant::now(),
    );
    let allowed: Vec<_> = every
        .into_iter()
        .filter(|&action| browser.allows(action))
        .collect();
    assert_eq!(allowed, [GridAction::ToSidebar]);
}
