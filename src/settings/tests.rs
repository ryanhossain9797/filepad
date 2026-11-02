use std::fs;

use super::{Error, Settings, default_path};

#[test]
fn a_missing_file_gives_the_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let (settings, problem) = Settings::load_from(dir.path().join("settings.toml"));
    assert!(settings.show_hidden);
    assert!(problem.is_none());
}

#[test]
fn a_change_is_saved_and_loaded_back() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("filepad/settings.toml");
    let (mut settings, _) = Settings::load_from(path.clone());
    settings.set_show_hidden(false).unwrap();
    let (loaded, problem) = Settings::load_from(path.clone());
    assert!(!loaded.show_hidden);
    assert!(problem.is_none());
    assert!(
        !dir.path()
            .join("filepad/settings.toml.filepad-part")
            .exists()
    );
}

#[test]
fn unknown_keys_survive_a_save() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    fs::write(&path, "future = \"kept\"\n").unwrap();
    let (mut settings, _) = Settings::load_from(path.clone());
    settings.set_show_hidden(false).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("future = \"kept\""));
    assert!(text.contains("show_hidden = false"));
}

#[test]
fn an_invalid_file_gives_the_defaults_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    fs::write(&path, "show_hidden = = nope").unwrap();
    let (settings, problem) = Settings::load_from(path);
    assert!(settings.show_hidden);
    let problem = problem.unwrap();
    assert!(matches!(problem, Error::Invalid { .. }), "{problem:?}");
    assert!(problem.to_string().contains("is invalid, using defaults"));
}

#[test]
fn an_invalid_file_is_kept_aside_before_anything_is_saved() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    fs::write(&path, "show_hidden = = nope").unwrap();
    let (mut settings, problem) = Settings::load_from(path.clone());
    assert!(problem.unwrap().to_string().contains("settings.toml.bad"));
    settings.set_show_hidden(false).unwrap();
    assert_eq!(
        fs::read_to_string(dir.path().join("settings.toml.bad")).unwrap(),
        "show_hidden = = nope"
    );
    assert!(!Settings::load_from(path).0.show_hidden);
}

#[test]
fn an_unreadable_file_is_never_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    fs::create_dir(&path).unwrap();
    let (mut settings, problem) = Settings::load_from(path.clone());
    assert!(matches!(problem, Some(Error::Read { .. })));
    settings.set_show_hidden(false).unwrap();
    assert!(!settings.show_hidden);
    assert!(path.is_dir());
}

#[test]
fn a_wrong_type_is_ignored_and_reported() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    fs::write(&path, "show_hidden = \"no\"").unwrap();
    let (settings, problem) = Settings::load_from(path);
    assert!(settings.show_hidden);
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
    assert_eq!(fs::read_to_string(&path).unwrap(), "show_hidden = true\n");
}

#[test]
fn on_linux_the_file_is_in_the_xdg_config_folder() {
    let path = default_path().unwrap();
    let config = dirs::config_dir().unwrap();
    assert_eq!(path, config.join("filepad/settings.toml"));
}

#[test]
fn zoom_is_saved_per_display_without_losing_other_settings() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    fs::write(&path, "future = 'kept'\nshow_hidden = false\n").unwrap();
    let (mut settings, _) = Settings::load_from(path.clone());
    settings
        .set_zoom("DEL-TV", super::Zoom::from_percent(140).unwrap())
        .unwrap();
    settings
        .set_zoom("panel", super::Zoom::from_percent(90).unwrap())
        .unwrap();
    let (loaded, problem) = Settings::load_from(path.clone());
    assert!(problem.is_none());
    assert_eq!(loaded.zoom("DEL-TV").percent(), 140);
    assert_eq!(loaded.zoom("panel").percent(), 90);
    assert_eq!(loaded.zoom("new display").percent(), 100);
    assert!(!loaded.show_hidden);
    assert!(
        fs::read_to_string(path)
            .unwrap()
            .contains("future = \"kept\"")
    );
}

#[test]
fn invalid_zoom_values_use_defaults_without_discarding_good_displays() {
    for value in ["'large'", "nan", "100.0", "40", "210", "105"] {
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
}

#[test]
fn an_invalid_displays_table_can_be_repaired_by_a_zoom_change() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    fs::write(&path, "displays = 'bad'\n").unwrap();
    let (mut settings, problem) = Settings::load_from(path.clone());
    assert!(matches!(problem, Some(Error::NotDisplays)));
    settings
        .set_zoom("panel", super::Zoom::from_percent(110).unwrap())
        .unwrap();
    let (loaded, problem) = Settings::load_from(path);
    assert!(problem.is_none());
    assert_eq!(loaded.zoom("panel").percent(), 110);
}

#[test]
fn zoom_steps_stop_at_the_limits_and_a_failed_save_keeps_the_live_value() {
    assert_eq!(super::Zoom::DEFAULT.stepped(-100).percent(), 50);
    assert_eq!(super::Zoom::DEFAULT.stepped(100).percent(), 200);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    let (mut settings, _) = Settings::load_from(path);
    fs::create_dir(dir.path().join("settings.toml.filepad-part")).unwrap();
    assert!(
        settings
            .set_zoom("panel", super::Zoom::from_percent(130).unwrap())
            .is_err()
    );
    assert_eq!(settings.zoom("panel").percent(), 130);
}

#[test]
fn player_volume_survives_restart_and_other_settings_changes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    let (mut settings, _) = Settings::load_from(path.clone());
    assert_eq!(settings.player_volume, 100.0);
    for volume in [0.0, 37.5, 100.0] {
        settings.set_player_volume(volume).unwrap();
        settings.set_show_hidden(false).unwrap();
        let (loaded, problem) = Settings::load_from(path.clone());
        assert!(problem.is_none());
        assert_eq!(loaded.player_volume, volume);
        assert!(!loaded.show_hidden);
    }
}

#[test]
fn invalid_player_volume_uses_default_without_discarding_other_settings() {
    for value in ["'loud'", "nan", "inf", "-1", "101", "true"] {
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
        assert_eq!(settings.player_volume, 100.0);
        assert!(!settings.show_hidden);
    }
}

#[test]
fn a_bad_zoom_entry_is_dropped_at_the_next_save_and_reset_removes_the_entry() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    fs::write(&path, "[displays]\nbad = 'large'\nTV = 140\n").unwrap();
    let (mut settings, problem) = Settings::load_from(path.clone());
    assert!(matches!(problem, Some(Error::InvalidZoom { .. })));
    settings
        .set_zoom("panel", super::Zoom::from_percent(120).unwrap())
        .unwrap();
    let (mut loaded, problem) = Settings::load_from(path.clone());
    assert!(problem.is_none());
    assert_eq!(loaded.zoom("TV").percent(), 140);
    loaded.set_zoom("TV", super::Zoom::DEFAULT).unwrap();
    let text = fs::read_to_string(path).unwrap();
    assert!(!text.contains("bad"), "{text}");
    assert!(!text.contains("TV"), "{text}");
    assert!(text.contains("panel = 120"), "{text}");
}
