use std::path::PathBuf;

use rstest::rstest;
use toml::Table;

use super::Preferences;
use crate::settings::{Error, SidebarFolder, Zoom};

fn read(text: &str) -> (Preferences, Table, Option<Error>) {
    Preferences::read(text.parse().unwrap())
}

fn again(preferences: &Preferences, rest: &Table) -> Preferences {
    let text = toml::to_string(&preferences.write(rest)).unwrap();
    let (back, _, problem) = read(&text);
    assert!(problem.is_none(), "{text}");
    back
}

#[test]
fn nothing_set_gives_the_defaults_and_writes_nothing() {
    let (preferences, rest, problem) = read("");
    assert!(problem.is_none());
    assert!(preferences.show_hidden());
    assert!(preferences.keyboard_visible());
    assert!(preferences.run_warning());
    assert_eq!(preferences.player_volume(), 100.0);
    assert_eq!(preferences.ignore_until(), None);
    assert_eq!(preferences.sidebar_folders(), None);
    assert_eq!(preferences.zoom("panel"), Zoom::DEFAULT);
    assert!(preferences.write(&rest).is_empty());
}

#[test]
fn every_preference_comes_back_as_it_was_set() {
    let mut preferences = Preferences::default();
    preferences.set_show_hidden(false);
    preferences.set_keyboard_visible(false);
    preferences.set_run_warning(false);
    preferences.set_player_volume(37.5).unwrap();
    preferences.set_ignore_until(Some("0.1.57".into()));
    preferences.set_sidebar_folders(vec![
        SidebarFolder::new(PathBuf::from("/home/deck/My Music"), Some("Music")),
        SidebarFolder::new(PathBuf::from("/srv"), None),
    ]);
    preferences.set_zoom("TV", Zoom::from_percent(140).unwrap());
    assert_eq!(again(&preferences, &Table::new()), preferences);
}

#[test]
fn unknown_settings_survive_every_change() {
    let (mut preferences, rest, problem) =
        read("future = 'kept'\n[newer]\nnested = 1\n[displays]\nTV = 120\n");
    assert!(problem.is_none());
    preferences.set_show_hidden(false);
    preferences.set_zoom("panel", Zoom::from_percent(90).unwrap());
    let written = preferences.write(&rest);
    assert_eq!(written["future"].as_str(), Some("kept"));
    assert_eq!(written["newer"]["nested"].as_integer(), Some(1));
    let (back, rest, _) = Preferences::read(written);
    assert_eq!(back.zoom("TV").percent(), 120);
    assert_eq!(back.zoom("panel").percent(), 90);
    assert_eq!(rest.len(), 2);
}

#[test]
fn an_empty_sidebar_stays_empty_and_isnt_absent() {
    let mut preferences = Preferences::default();
    preferences.set_sidebar_folders(Vec::new());
    let back = again(&preferences, &Table::new());
    assert_eq!(back.sidebar_folders(), Some(&[][..]));
}

#[rstest]
#[case::not_bool("show_hidden = 'no'", "show_hidden")]
#[case::keyboard("keyboard_visible = 1", "keyboard_visible")]
#[case::run_warning("run_warning = 'off'", "run_warning")]
#[case::volume("player_volume = 101", "player_volume")]
#[case::volume_nan("player_volume = nan", "player_volume")]
#[case::ignore_until("ignore_until = 57", "ignore_until")]
#[case::sidebar("sidebar_folders = 'file:///home'", "sidebar_folders")]
#[case::displays("displays = 3", "displays")]
#[case::zoom("displays = { TV = 105 }", "zoom")]
fn a_bad_value_is_reported_falls_back_and_keeps_everything_else(
    #[case] line: &str,
    #[case] what: &str,
) {
    let good = [
        "future = 'kept'",
        "run_warning = false",
        "player_volume = 40",
        "sidebar_folders = [{ path = 'file:///srv' }]",
    ];
    let key = line.split(' ').next().unwrap();
    let text: String = good
        .into_iter()
        .filter(|l| !l.starts_with(key))
        .chain([line])
        .flat_map(|l| [l, "\n"])
        .collect();
    let (preferences, rest, problem) = read(&text);
    let problem = problem.unwrap_or_else(|| panic!("{what} wasn't reported"));
    let reported = match &problem {
        Error::NotBool { key } => *key,
        Error::InvalidPlayerVolume => "player_volume",
        Error::InvalidIgnoreUntil => "ignore_until",
        Error::InvalidSidebarFolders => "sidebar_folders",
        Error::NotDisplays => "displays",
        Error::InvalidZoom { .. } => "zoom",
        other => panic!("{other:?}"),
    };
    assert_eq!(reported, what);
    assert_eq!(rest["future"].as_str(), Some("kept"));
    assert_eq!(preferences.run_warning(), what == "run_warning");
    let volume = if what == "player_volume" { 100.0 } else { 40.0 };
    assert_eq!(preferences.player_volume(), volume);
    let folders = (what != "sidebar_folders").then_some(1);
    assert_eq!(preferences.sidebar_folders().map(<[_]>::len), folders);
    assert_eq!(preferences.zoom("TV"), Zoom::DEFAULT);
    let back = again(&preferences, &rest);
    assert_eq!(back, preferences, "the bad value is dropped when saved");
}

#[test]
fn one_bad_zoom_keeps_the_other_displays() {
    let (preferences, _, problem) = read("[displays]\nbad = 'large'\nTV = 140\n");
    assert!(matches!(problem, Some(Error::InvalidZoom { display }) if display == "bad"));
    assert_eq!(preferences.zoom("TV").percent(), 140);
}

#[test]
fn resetting_a_zoom_removes_its_entry_and_a_volume_out_of_range_is_refused() {
    let mut preferences = Preferences::default();
    preferences.set_zoom("TV", Zoom::from_percent(140).unwrap());
    preferences.set_zoom("TV", Zoom::DEFAULT);
    let written = preferences.write(&Table::new());
    assert!(written["displays"].as_table().unwrap().is_empty());
    for volume in [-1.0, 100.5, f64::NAN, f64::INFINITY] {
        assert!(matches!(
            preferences.set_player_volume(volume),
            Err(Error::InvalidPlayerVolume)
        ));
    }
    assert_eq!(preferences.player_volume(), 100.0);
}

#[test]
fn a_sidebar_list_with_some_bad_entries_keeps_the_good_ones() {
    let (preferences, _, problem) =
        read("sidebar_folders = [{ path = 'file:///srv' }, { path = 3 }, 'x']\n");
    assert!(matches!(problem, Some(Error::InvalidSidebarFolders)));
    let folders = preferences.sidebar_folders().unwrap();
    assert_eq!(folders, [SidebarFolder::new(PathBuf::from("/srv"), None)]);
}
