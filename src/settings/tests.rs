use std::fs;

use rstest::rstest;

use std::path::PathBuf;

use super::{Error, Settings, SidebarFolder, Zoom};

#[test]
fn a_missing_file_gives_the_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let (settings, problem) = Settings::load_from(dir.path().join("settings.toml"));
    assert!(problem.is_none());
    assert!(settings.show_hidden());
    assert!(settings.keyboard_visible());
    assert_eq!(settings.player_volume(), 100.0);
    assert_eq!(settings.zoom("any display"), Zoom::DEFAULT);
}

#[test]
fn a_change_is_saved_and_loaded_back() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("filepad/settings.toml");
    let (mut settings, _) = Settings::load_from(path.clone());
    settings.set_show_hidden(false).unwrap();
    let (loaded, problem) = Settings::load_from(path.clone());
    assert!(!loaded.show_hidden());
    assert!(problem.is_none());
    assert!(
        !dir.path()
            .join("filepad/settings.toml.filepad-part")
            .exists()
    );
}

#[test]
fn an_invalid_file_gives_the_defaults_says_so_and_is_kept_aside_before_anything_is_saved() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    fs::write(&path, "show_hidden = = nope").unwrap();
    let (mut settings, problem) = Settings::load_from(path.clone());
    assert!(settings.show_hidden());
    let problem = problem.unwrap();
    assert!(matches!(problem, Error::Invalid { .. }), "{problem:?}");
    let message = problem.to_string();
    assert!(message.contains("is invalid, using defaults"), "{message}");
    assert!(message.contains("settings.toml.bad"), "{message}");
    settings.set_show_hidden(false).unwrap();
    assert_eq!(
        fs::read_to_string(dir.path().join("settings.toml.bad")).unwrap(),
        "show_hidden = = nope"
    );
    assert!(!Settings::load_from(path).0.show_hidden());
}

#[test]
fn an_unreadable_file_is_never_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    fs::create_dir(&path).unwrap();
    let (mut settings, problem) = Settings::load_from(path.clone());
    assert!(matches!(problem, Some(Error::Read { .. })));
    settings.set_show_hidden(false).unwrap();
    assert!(!settings.show_hidden());
    assert!(path.is_dir());
}

#[test]
fn a_wrong_type_is_ignored_and_reported() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    fs::write(&path, "show_hidden = \"no\"").unwrap();
    let (settings, problem) = Settings::load_from(path);
    assert!(settings.show_hidden());
    let problem = problem.unwrap();
    assert!(matches!(problem, Error::NotBool { key: "show_hidden" }));
    assert_eq!(
        problem.to_string(),
        "show_hidden in settings.toml must be true or false"
    );
}

#[test]
fn a_failed_save_leaves_the_old_file_and_reports_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    fs::write(&path, "show_hidden = true\n").unwrap();
    let (mut settings, _) = Settings::load_from(path.clone());
    fs::create_dir(dir.path().join("settings.toml.filepad-part")).unwrap();
    assert!(settings.set_show_hidden(false).is_err());
    assert!(!settings.show_hidden());
    assert!(
        settings
            .set_zoom("panel", Zoom::from_percent(130).unwrap())
            .is_err()
    );
    assert_eq!(settings.zoom("panel").percent(), 130);
    assert_eq!(fs::read_to_string(&path).unwrap(), "show_hidden = true\n");
}

#[test]
fn zoom_is_saved_per_display_without_losing_other_or_unknown_settings() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    fs::write(&path, "future = 'kept'\nshow_hidden = false\n").unwrap();
    let (mut settings, _) = Settings::load_from(path.clone());
    settings
        .set_zoom("DEL-TV", Zoom::from_percent(140).unwrap())
        .unwrap();
    settings
        .set_zoom("panel", Zoom::from_percent(90).unwrap())
        .unwrap();
    let (loaded, problem) = Settings::load_from(path.clone());
    assert!(problem.is_none());
    assert_eq!(loaded.zoom("DEL-TV").percent(), 140);
    assert_eq!(loaded.zoom("panel").percent(), 90);
    assert_eq!(loaded.zoom("new display").percent(), 100);
    assert!(!loaded.show_hidden());
    let text = fs::read_to_string(path).unwrap();
    assert!(text.contains("future = \"kept\""), "{text}");
    assert!(text.contains("show_hidden = false"), "{text}");
}

#[rstest]
#[case("'large'")]
#[case("nan")]
#[case("100.0")]
#[case("40")]
#[case("210")]
#[case("105")]
fn invalid_zoom_values_use_defaults_without_discarding_good_displays(#[case] value: &str) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    fs::write(&path, format!("[displays]\nbad = {value}\ngood = 120\n")).unwrap();
    let (settings, problem) = Settings::load_from(path);
    assert!(
        matches!(problem, Some(Error::InvalidZoom { .. })),
        "{value}"
    );
    assert_eq!(settings.zoom("bad").percent(), 100);
    assert_eq!(settings.zoom("good").percent(), 120);
}

#[test]
fn an_invalid_displays_table_can_be_repaired_by_a_zoom_change() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    fs::write(&path, "displays = 'bad'\n").unwrap();
    let (mut settings, problem) = Settings::load_from(path.clone());
    assert!(matches!(problem, Some(Error::NotDisplays)));
    settings
        .set_zoom("panel", Zoom::from_percent(110).unwrap())
        .unwrap();
    let (loaded, problem) = Settings::load_from(path);
    assert!(problem.is_none());
    assert_eq!(loaded.zoom("panel").percent(), 110);
}

#[test]
fn zoom_is_whole_steps_of_ten_from_50_to_200_percent() {
    for (percent, want) in [
        (50, Some(50)),
        (200, Some(200)),
        (130, Some(130)),
        (40, None),
        (210, None),
        (105, None),
        (-100, None),
    ] {
        assert_eq!(
            Zoom::from_percent(percent).map(Zoom::percent),
            want,
            "{percent}"
        );
    }
    for (steps, want) in [(-100, 50), (-3, 70), (0, 100), (2, 120), (100, 200)] {
        assert_eq!(Zoom::DEFAULT.stepped(steps).percent(), want, "{steps}");
    }
}

#[test]
fn player_volume_survives_restart_and_other_settings_changes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    let (mut settings, _) = Settings::load_from(path.clone());
    assert_eq!(settings.player_volume(), 100.0);
    for volume in [0.0, 37.5, 100.0] {
        settings.set_player_volume(volume).unwrap();
        settings.set_show_hidden(false).unwrap();
        let (loaded, problem) = Settings::load_from(path.clone());
        assert!(problem.is_none());
        assert_eq!(loaded.player_volume(), volume);
        assert!(!loaded.show_hidden());
    }
}

#[rstest]
#[case("'loud'")]
#[case("nan")]
#[case("inf")]
#[case("-1")]
#[case("101")]
#[case("true")]
fn invalid_player_volume_uses_default_without_discarding_other_settings(#[case] value: &str) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    fs::write(
        &path,
        format!("show_hidden = false\nplayer_volume = {value}\n"),
    )
    .unwrap();
    let (settings, problem) = Settings::load_from(path);
    assert!(
        matches!(problem, Some(Error::InvalidPlayerVolume)),
        "{value}"
    );
    assert_eq!(settings.player_volume(), 100.0);
    assert!(!settings.show_hidden());
}

#[test]
fn a_bad_zoom_entry_is_dropped_at_the_next_save_and_reset_removes_the_entry() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    fs::write(&path, "[displays]\nbad = 'large'\nTV = 140\n").unwrap();
    let (mut settings, problem) = Settings::load_from(path.clone());
    assert!(matches!(problem, Some(Error::InvalidZoom { .. })));
    settings
        .set_zoom("panel", Zoom::from_percent(120).unwrap())
        .unwrap();
    let (mut loaded, problem) = Settings::load_from(path.clone());
    assert!(problem.is_none());
    assert_eq!(loaded.zoom("TV").percent(), 140);
    loaded.set_zoom("TV", Zoom::DEFAULT).unwrap();
    let text = fs::read_to_string(path).unwrap();
    assert!(!text.contains("bad"), "{text}");
    assert!(!text.contains("TV"), "{text}");
    assert!(text.contains("panel = 120"), "{text}");
}

#[test]
fn sidebar_folders_keep_their_order_and_labels_and_survive_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    let (mut settings, _) = Settings::load_from(path.clone());
    settings
        .set_sidebar_folders(vec![
            SidebarFolder::new(PathBuf::from("/home/deck"), Some("Home")),
            SidebarFolder::new(PathBuf::from("/home/deck/My Music"), None),
        ])
        .unwrap();
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("file:///home/deck/My%20Music"), "{text}");
    let (loaded, problem) = Settings::load_from(path);
    assert!(problem.is_none());
    assert_eq!(loaded.sidebar_folders(), settings.sidebar_folders());
}

#[test]
fn defaults_apply_only_until_the_list_is_saved() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    let home = || {
        vec![SidebarFolder::new(
            PathBuf::from("/home/deck"),
            Some("Home"),
        )]
    };
    let (mut settings, _) = Settings::load_from(path.clone());
    settings.sidebar_defaults(home);
    assert_eq!(settings.sidebar_folders(), home());
    settings.set_sidebar_folders(Vec::new()).unwrap();
    let (mut loaded, problem) = Settings::load_from(path);
    assert!(problem.is_none());
    loaded.sidebar_defaults(home);
    assert!(
        loaded.sidebar_folders().is_empty(),
        "an emptied list stays empty"
    );
}

#[rstest]
#[case::not_a_list("'file:///home'")]
#[case::bare_strings("['file:///home/deck', { path = 'file:///home/deck/Games' }]")]
#[case::not_uris("[{ path = '/home/deck' }, { path = 'file:///home/deck/Games' }]")]
#[case::label_not_text(
    "[{ path = 'file:///srv', label = 3 }, { path = 'file:///home/deck/Games' }]"
)]
fn invalid_sidebar_folders_keep_the_good_ones_and_say_so(#[case] value: &str) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    fs::write(
        &path,
        format!("show_hidden = false\nsidebar_folders = {value}\n"),
    )
    .unwrap();
    let (settings, problem) = Settings::load_from(path);
    assert!(matches!(problem, Some(Error::InvalidSidebarFolders)));
    let good: Vec<PathBuf> = if value.contains("Games") {
        vec![PathBuf::from("/home/deck/Games")]
    } else {
        Vec::new()
    };
    let paths: Vec<PathBuf> = settings
        .sidebar_folders()
        .iter()
        .map(|f| f.path.clone())
        .collect();
    assert_eq!(paths, good);
    assert!(!settings.show_hidden());
}

#[test]
fn a_folder_listed_twice_is_kept_once_and_a_blank_label_is_none() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    fs::write(
        &path,
        "sidebar_folders = [{ path = 'file:///srv', label = ' ' }, { path = 'file:///srv' }, { path = 'file:///opt', label = 'Apps' }]\n",
    )
    .unwrap();
    let (settings, problem) = Settings::load_from(path);
    assert!(problem.is_none());
    assert_eq!(
        settings.sidebar_folders(),
        [
            SidebarFolder::new(PathBuf::from("/srv"), None),
            SidebarFolder::new(PathBuf::from("/opt"), Some("Apps")),
        ]
    );
}

#[test]
fn sidebar_folders_save_alongside_every_other_setting() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    let (mut settings, _) = Settings::load_from(path.clone());
    settings
        .set_sidebar_folders(vec![SidebarFolder::new(
            PathBuf::from("/srv"),
            Some("Server"),
        )])
        .unwrap();
    settings
        .set_zoom("Deck", Zoom::from_percent(150).unwrap())
        .unwrap();
    settings.set_show_hidden(false).unwrap();
    settings.set_player_volume(40.0).unwrap();
    let (loaded, problem) = Settings::load_from(path);
    assert!(problem.is_none());
    assert_eq!(loaded.sidebar_folders(), settings.sidebar_folders());
    assert_eq!(loaded.zoom("Deck").percent(), 150);
    assert!(!loaded.show_hidden());
    assert_eq!(loaded.player_volume(), 40.0);
}

#[test]
fn a_value_whose_save_failed_is_kept_by_the_next_save_that_works() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    fs::write(&path, "show_hidden = true\n").unwrap();
    let (mut settings, _) = Settings::load_from(path.clone());
    let blocker = dir.path().join("settings.toml.filepad-part");
    fs::create_dir(&blocker).unwrap();
    assert!(settings.set_show_hidden(false).is_err());
    fs::remove_dir(&blocker).unwrap();
    settings.set_player_volume(30.0).unwrap();
    let (loaded, problem) = Settings::load_from(path);
    assert!(problem.is_none());
    assert!(!loaded.show_hidden());
    assert_eq!(loaded.player_volume(), 30.0);
}

#[rstest]
#[case::not_a_list("sidebar_folders = 'file:///srv'\n")]
#[case::nothing_usable("sidebar_folders = ['file:///srv', { path = 3 }]\n")]
fn a_sidebar_setting_with_nothing_usable_shows_the_defaults_and_is_never_saved_empty(
    #[case] text: &str,
) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    fs::write(&path, text).unwrap();
    let (mut settings, problem) = Settings::load_from(path.clone());
    assert!(matches!(problem, Some(Error::InvalidSidebarFolders)));
    let home = SidebarFolder::new(PathBuf::from("/home/deck"), Some("Home"));
    settings.sidebar_defaults(|| vec![home.clone()]);
    assert_eq!(settings.sidebar_folders(), std::slice::from_ref(&home));
    settings.set_show_hidden(false).unwrap();
    let (mut loaded, problem) = Settings::load_from(path);
    assert!(problem.is_none());
    loaded.sidebar_defaults(|| vec![home.clone()]);
    assert_eq!(loaded.sidebar_folders(), [home]);
}
