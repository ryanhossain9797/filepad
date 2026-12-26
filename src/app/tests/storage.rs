use rstest::rstest;

use super::*;
use crate::app::sidebar::SidebarRow;
use crate::platform::storage::{Event, Storage, Volume};

fn volume(id: &str, label: &str, mount: Option<PathBuf>) -> Volume {
    Volume {
        id: id.into(),
        label: label.into(),
        mount,
        drive: id.into(),
    }
}

fn update(pad: &mut Pad, volumes: Vec<Volume>) {
    pad.harness
        .state_mut()
        .storage
        .inject(Event::Changed(volumes));
    pad.harness.run_steps(3);
    pad.settle();
}

#[test]
fn sidebar_lists_and_opens_mounted_usb_and_sd_volumes() {
    let mut pad = Pad::new(folders);
    let usb = volume("usb", "USB Games", Some(pad.path("alpha")));
    let sd = volume("sd", "SD Card", Some(pad.path("beta")));
    update(&mut pad, vec![usb.clone(), sd]);
    assert!(pad.harness.query_by_label("USB Games").is_some());
    assert!(pad.harness.query_by_label("SD Card").is_some());
    pad.press(Left);
    for _ in 0..pad.app().places.len() {
        pad.press(Down);
    }
    assert_eq!(
        pad.app().sidebar_row(pad.app().sidebar_sel),
        SidebarRow::Volume(0)
    );
    pad.press(A);
    assert_eq!(pad.app().browser.cwd(), pad.path("alpha"));
    pad.press(Left);
    pad.press(Down);
    pad.press(A);
    assert_eq!(pad.app().browser.cwd(), pad.path("beta"));
    update(&mut pad, vec![usb]);
    assert_eq!(pad.app().browser.cwd(), pad.home.path());
    assert!(pad.notice().unwrap().contains("removed or unmounted"));
    assert!(pad.harness.query_by_label("SD Card").is_none());
    assert!(pad.harness.query_by_label("USB Games").is_some());
}

#[test]
fn hotplug_preserves_selected_settings_and_volume_identity() {
    let mut pad = Pad::new(folders);
    pad.go_to_sidebar_row(1);
    let usb = volume("usb", "USB Games", Some(pad.path("alpha")));
    update(&mut pad, vec![usb.clone()]);
    assert_eq!(
        pad.app().sidebar_row(pad.app().sidebar_sel),
        SidebarRow::Exit
    );
    pad.presses(&[Up, Up]);
    assert_eq!(
        pad.app().sidebar_row(pad.app().sidebar_sel),
        SidebarRow::Volume(0)
    );
    let sd = volume("sd", "A Card", Some(pad.path("beta")));
    update(&mut pad, vec![sd.clone(), usb]);
    assert_eq!(
        pad.app().sidebar_row(pad.app().sidebar_sel),
        SidebarRow::Volume(1)
    );
    update(&mut pad, vec![sd]);
    assert_eq!(
        pad.app().sidebar_row(pad.app().sidebar_sel),
        SidebarRow::Folder(0),
        "the row below the removed drive takes its place"
    );
}

#[test]
fn selecting_an_unmounted_volume_mounts_once_then_opens_it() {
    let mut pad = Pad::new(folders);
    let (storage, requests, events) = Storage::recording();
    pad.harness.state_mut().storage = storage;
    update(&mut pad, vec![volume("usb", "USB Games", None)]);
    pad.press(Left);
    for _ in 0..pad.app().places.len() {
        pad.press(Down);
    }
    pad.presses(&[A, A]);
    let request = requests.try_recv().unwrap();
    assert_eq!(request.id, "usb");
    assert!(requests.try_recv().is_err());
    assert_eq!(pad.app().browser.cwd(), pad.home.path());
    let path = pad.path("alpha");
    events
        .send(Event::Mounted(request, Ok(path.clone())))
        .unwrap();
    pad.harness.run_steps(3);
    pad.settle();
    assert_eq!(pad.app().browser.cwd(), path);
    assert!(pad.app().browser.mount().is_none());
}

#[test]
fn mount_failure_is_visible_and_late_mount_doesnt_override_navigation() {
    let mut pad = Pad::new(folders);
    let (storage, requests, events) = Storage::recording();
    pad.harness.state_mut().storage = storage;
    update(&mut pad, vec![volume("usb", "USB Games", None)]);
    pad.harness.state_mut().open_volume(0);
    let request = requests.try_recv().unwrap();
    events
        .send(Event::Mounted(request, Err("Access denied".into())))
        .unwrap();
    pad.harness.run_steps(3);
    pad.settle();
    assert!(pad.notice().unwrap().contains("Access denied"));
    assert!(pad.app().browser.mount().is_none());
    pad.harness.state_mut().open_volume(0);
    let request = requests.try_recv().unwrap();
    let target = pad.path("beta");
    pad.harness.state_mut().open(target.clone(), None);
    events
        .send(Event::Mounted(request, Ok(pad.path("alpha"))))
        .unwrap();
    pad.harness.run_steps(3);
    pad.settle();
    assert_eq!(pad.app().browser.cwd(), target);
}

#[test]
fn unplugging_a_volume_cancels_pending_open_and_doesnt_close_the_editor() {
    let mut pad = Pad::new(folders);
    let (storage, requests, events) = Storage::recording();
    pad.harness.state_mut().storage = storage;
    update(&mut pad, vec![volume("usb", "USB Games", None)]);
    pad.harness.state_mut().open_volume(0);
    let request = requests.try_recv().unwrap();
    update(&mut pad, vec![]);
    events
        .send(Event::Mounted(request, Ok(pad.path("beta"))))
        .unwrap();
    pad.harness.run_steps(3);
    pad.settle();
    assert_eq!(pad.app().browser.cwd(), pad.home.path());
    let mount = pad.path("alpha");
    update(&mut pad, vec![volume("usb", "USB Games", Some(mount))]);
    pad.presses(&[A, Start]);
    pad.pick("Edit");
    pad.press(A);
    assert!(matches!(pad.app().app(), Some(EmbeddedApp::Editor(_))));
    pad.harness.event(egui::Event::Text("unsaved".into()));
    pad.harness.run_steps(3);
    pad.settle();
    update(&mut pad, vec![]);
    assert_eq!(pad.app().browser.cwd(), pad.home.path());
    let Some(EmbeddedApp::Editor(editor)) = pad.app().app() else {
        panic!("removing the drive closed the editor");
    };
    assert!(editor.is_dirty());
    assert_eq!(editor.path, pad.path("alpha/note.txt"));
}

#[test]
fn removal_closes_paste_before_a_queued_confirm_can_overwrite_home() {
    let mut pad = Pad::new(|home| {
        folders(home);
        fs::write(home.join("note.txt"), "valuable home file").unwrap();
    });
    let (storage, _, events) = Storage::recording();
    pad.harness.state_mut().storage = storage;
    pad.presses(&[A, Start, Right, A]);
    let usb = volume("usb", "USB", Some(pad.path("beta")));
    update(&mut pad, vec![usb]);
    pad.harness.state_mut().open_volume(0);
    pad.harness.state_mut().open_stage_popup();
    pad.harness.run_steps(3);
    pad.settle();
    assert!(pad.stage_popup_open());
    events.send(Event::Changed(vec![])).unwrap();
    pad.press(A);
    assert!(!pad.stage_popup_open());
    assert!(pad.app().staged.is_some());
    assert!(!matches!(pad.app().app(), Some(EmbeddedApp::Mover(_))));
    assert_eq!(
        fs::read_to_string(pad.path("note.txt")).unwrap(),
        "valuable home file"
    );
    assert!(!pad.path("beta/note.txt").exists());
}

#[rstest]
#[case::item_popup(false)]
#[case::paste_popup(true)]
fn a_mount_reply_closes_the_old_folders_item_and_paste_popups(#[case] paste: bool) {
    let mut pad = Pad::new(folders);
    let (storage, requests, events) = Storage::recording();
    pad.harness.state_mut().storage = storage;
    pad.presses(&[A, Start, Right, A]);
    update(&mut pad, vec![volume("usb", "USB", None)]);
    pad.harness.state_mut().open_volume(0);
    let request = requests.try_recv().unwrap();
    if paste {
        pad.harness.state_mut().open_stage_popup();
    } else {
        pad.press(Start);
    }
    assert!(pad.stage_popup_open() || pad.item_popup().is_some());
    events
        .send(Event::Mounted(request, Ok(pad.path("beta"))))
        .unwrap();
    pad.harness.run_steps(3);
    pad.settle();
    assert_eq!(pad.app().browser.cwd(), pad.path("beta"));
    assert!(!pad.stage_popup_open());
    assert!(pad.item_popup().is_none());
    assert!(pad.app().staged.is_some());
}

#[test]
fn refresh_preserves_pending_mount_navigation() {
    let mut pad = Pad::new(folders);
    let (storage, requests, events) = Storage::recording();
    pad.harness.state_mut().storage = storage;
    update(&mut pad, vec![volume("usb", "USB", None)]);
    pad.harness.state_mut().open_volume(0);
    let request = requests.try_recv().unwrap();
    assert_eq!(request.id, "usb");
    pad.harness.state_mut().reload();
    pad.harness.state_mut().toggle_hidden();
    assert_eq!(pad.app().browser.mount(), Some(&request));
    pad.settle();
    assert_eq!(pad.app().browser.mount(), Some(&request));
    events
        .send(Event::Mounted(request, Ok(pad.path("beta"))))
        .unwrap();
    pad.harness.run_steps(3);
    pad.settle();
    assert_eq!(pad.app().browser.cwd(), pad.path("beta"));
    assert!(pad.app().browser.mount().is_none());
}

#[test]
fn explicit_navigation_to_the_same_folder_cancels_pending_mount_navigation() {
    let mut pad = Pad::new(folders);
    let (storage, requests, events) = Storage::recording();
    pad.harness.state_mut().storage = storage;
    update(&mut pad, vec![volume("usb", "USB", None)]);
    pad.harness.state_mut().open_volume(0);
    let request = requests.try_recv().unwrap();
    let home = pad.home.path().to_owned();
    pad.harness.state_mut().open(home, None);
    events
        .send(Event::Mounted(request, Ok(pad.path("beta"))))
        .unwrap();
    pad.harness.run_steps(3);
    pad.settle();
    assert_eq!(pad.app().browser.cwd(), pad.home.path());
    assert!(pad.app().browser.mount().is_none());
}

#[test]
fn opening_and_canceling_an_embedded_app_cancels_pending_mount_navigation() {
    let mut pad = Pad::new(folders);
    let (storage, requests, events) = Storage::recording();
    pad.harness.state_mut().storage = storage;
    update(&mut pad, vec![volume("usb", "USB", None)]);
    pad.harness.state_mut().open_volume(0);
    let request = requests.try_recv().unwrap();
    let name = crate::embedded::NameApp::create(
        pad.home.path().to_owned(),
        false,
        crate::embedded::wake(&pad.harness.ctx),
    );
    pad.harness.state_mut().open_app(EmbeddedApp::Name(name));
    pad.presses(&[B, B]);
    assert!(pad.app().app().is_none());
    events
        .send(Event::Mounted(request, Ok(pad.path("beta"))))
        .unwrap();
    pad.harness.run_steps(3);
    pad.settle();
    assert_eq!(pad.app().browser.cwd(), pad.home.path());
}

#[rstest]
#[case::target_kept(false)]
#[case::target_removed(true)]
fn removal_returns_home_through_symlinks_even_after_the_target_disappears(
    #[case] remove_target: bool,
) {
    let mut pad = Pad::new(|home| {
        folders(home);
        fs::create_dir(home.join("alpha/nested")).unwrap();
        std::os::unix::fs::symlink(home.join("alpha/nested"), home.join("sd-link")).unwrap();
    });
    let mount = pad.path("alpha");
    update(&mut pad, vec![volume("usb", "USB", Some(mount.clone()))]);
    pad.presses(&[Right, Right, A]);
    assert_eq!(pad.app().browser.cwd(), pad.path("sd-link"));
    if remove_target {
        fs::remove_dir_all(mount).unwrap();
    }
    update(&mut pad, vec![]);
    assert_eq!(pad.app().browser.cwd(), pad.home.path());
    assert!(pad.notice().unwrap().contains("removed or unmounted"));
}

#[test]
fn revisiting_a_mounting_drive_reuses_the_operation_and_current_open_intent() {
    let mut pad = Pad::new(folders);
    let (storage, requests, events) = Storage::recording();
    pad.harness.state_mut().storage = storage;
    update(&mut pad, vec![volume("usb", "USB", None)]);
    pad.harness.state_mut().open_volume(0);
    let first = requests.try_recv().unwrap();
    let home = pad.home.path().to_owned();
    pad.harness.state_mut().open(home, None);
    assert!(pad.app().browser.mount().is_none());
    assert!(pad.app().storage.is_mounting("usb"));
    pad.harness.run_steps(3);
    pad.settle();
    assert!(pad.harness.query_by_label("USB · Mounting…").is_some());
    pad.harness.state_mut().open_volume(0);
    assert_eq!(pad.app().browser.mount(), Some(&first));
    assert!(requests.try_recv().is_err());
    let target = pad.path("beta");
    events
        .send(Event::Mounted(first, Ok(target.clone())))
        .unwrap();
    pad.harness.run_steps(3);
    pad.settle();
    assert_eq!(pad.app().browser.cwd(), target);
    assert_eq!(pad.app().storage.volumes()[0].mount, Some(target));
    assert!(!pad.app().storage.is_mounting("usb"));
    assert!(pad.app().browser.mount().is_none());
}

#[rstest]
#[case::accessible_folder(true)]
#[case::missing_folder(false)]
fn mount_completion_clears_status_and_preserves_directory_errors(#[case] accessible: bool) {
    let mut pad = Pad::new(folders);
    let (storage, requests, events) = Storage::recording();
    pad.harness.state_mut().storage = storage;
    update(&mut pad, vec![volume("usb", "USB", None)]);
    pad.harness.state_mut().open_volume(0);
    pad.harness.run_steps(3);
    pad.settle();
    assert!(pad.harness.query_by_label("USB · Mounting…").is_some());
    assert!(pad.notice().is_none());
    let request = requests.try_recv().unwrap();
    let path = pad.path(if accessible { "beta" } else { "missing" });
    events
        .send(Event::Mounted(request, Ok(path.clone())))
        .unwrap();
    events
        .send(Event::Changed(vec![volume(
            "usb",
            "USB",
            Some(path.clone()),
        )]))
        .unwrap();
    pad.harness.run_steps(30);
    pad.settle();
    assert!(pad.app().browser.mount().is_none());
    if accessible {
        assert_eq!(pad.app().browser.cwd(), path);
        assert!(pad.app().notice.is_none());
    } else {
        assert_eq!(pad.app().browser.cwd(), pad.home.path());
        let notice = pad.app().notice.as_ref().unwrap();
        assert!(notice.is_error);
        assert!(notice.text.starts_with("Can't open "));
        assert!(notice.text.contains("missing"));
    }
}

#[test]
fn removal_after_mount_before_discovery_returns_home() {
    let mut pad = Pad::new(folders);
    let (storage, requests, events) = Storage::recording();
    pad.harness.state_mut().storage = storage;
    update(&mut pad, vec![volume("usb", "USB", None)]);
    pad.harness.state_mut().open_volume(0);
    let request = requests.try_recv().unwrap();
    let mount = pad.path("beta");
    events
        .send(Event::Mounted(request, Ok(mount.clone())))
        .unwrap();
    pad.harness.run_steps(3);
    pad.settle();
    assert_eq!(pad.app().browser.cwd(), mount);
    fs::remove_dir(&mount).unwrap();
    events.send(Event::Changed(vec![])).unwrap();
    pad.harness.run_steps(3);
    pad.settle();
    assert_eq!(pad.app().browser.cwd(), pad.home.path());
}

#[test]
fn selecting_another_unmounted_drive_replaces_open_intent() {
    let mut pad = Pad::new(folders);
    let (storage, requests, events) = Storage::recording();
    pad.harness.state_mut().storage = storage;
    update(
        &mut pad,
        vec![volume("usb", "USB", None), volume("sd", "SD", None)],
    );
    pad.harness.state_mut().open_volume(0);
    let first = requests.try_recv().unwrap();
    pad.harness.state_mut().open_volume(1);
    events
        .send(Event::Mounted(first, Ok(pad.path("alpha"))))
        .unwrap();
    pad.harness.run_steps(3);
    pad.settle();
    assert_eq!(
        pad.app().browser.cwd(),
        pad.home.path(),
        "the superseded USB open stole navigation from SD"
    );
    let second = requests.try_recv().unwrap();
    assert_eq!(second.id, "sd");
    assert_eq!(
        pad.app().storage.volumes()[0].mount,
        Some(pad.path("alpha"))
    );
    assert!(pad.app().storage.is_mounting("sd"));
    events
        .send(Event::Mounted(second, Ok(pad.path("beta"))))
        .unwrap();
    pad.harness.run_steps(3);
    pad.settle();
    assert_eq!(pad.app().browser.cwd(), pad.path("beta"));
    assert!(pad.app().browser.mount().is_none());
}

#[test]
fn discovering_an_already_mounted_drive_finishes_the_latest_open() {
    let mut pad = Pad::new(folders);
    let (storage, _requests, _events) = Storage::recording();
    pad.harness.state_mut().storage = storage;
    update(
        &mut pad,
        vec![volume("usb", "USB", None), volume("sd", "SD", None)],
    );
    pad.harness.state_mut().open_volume(0);
    pad.harness.state_mut().open_volume(1);
    let target = pad.path("beta");
    update(
        &mut pad,
        vec![
            volume("usb", "USB", None),
            volume("sd", "SD", Some(target.clone())),
        ],
    );
    assert_eq!(pad.app().browser.cwd(), target);
    assert!(pad.app().browser.mount().is_none());
    assert!(pad.app().storage.is_mounting("usb"));
}

#[rstest]
#[case(false, false)]
#[case(false, true)]
#[case(true, false)]
#[case(true, true)]
fn recovering_from_one_drive_preserves_another_drives_pending_open(
    #[case] removed: bool,
    #[case] simultaneous: bool,
) {
    let mut pad = Pad::new(folders);
    let (storage, requests, events) = Storage::recording();
    pad.harness.state_mut().storage = storage;
    let usb = volume("usb", "USB", Some(pad.path("alpha")));
    update(&mut pad, vec![usb, volume("sd", "SD", None)]);
    pad.harness.state_mut().open_volume(0);
    pad.harness.state_mut().open_volume(1);
    let request = requests.try_recv().unwrap();
    let target = pad.path("beta");
    let mut volumes = vec![volume("sd", "SD", simultaneous.then(|| target.clone()))];
    if !removed {
        volumes.push(volume("usb", "USB", None));
    }
    update(&mut pad, volumes);
    if !simultaneous {
        assert_eq!(pad.app().browser.cwd(), pad.home.path());
        assert_eq!(pad.app().browser.mount(), Some(&request));
        events
            .send(Event::Mounted(request, Ok(target.clone())))
            .unwrap();
        pad.harness.run_steps(3);
        pad.settle();
    }
    assert_eq!(pad.app().browser.cwd(), target);
    assert!(pad.app().browser.mount().is_none());
}

#[test]
fn storage_runtime_failures_are_visible_without_interrupting_the_editor() {
    let mut pad = Pad::new(folders);
    let (storage, _, events) = Storage::recording();
    pad.harness.state_mut().storage = storage;
    pad.presses(&[A, Start]);
    pad.pick("Edit");
    pad.press(A);
    assert!(matches!(pad.app().app(), Some(EmbeddedApp::Editor(_))));
    pad.harness.event(egui::Event::Text("unsaved".into()));
    pad.harness.run_steps(3);
    pad.settle();
    events
        .send(Event::Unavailable("Drive service stopped; retrying".into()))
        .unwrap();
    pad.harness.run_steps(3);
    pad.settle();
    assert!(pad.notice().unwrap().contains("Drive service stopped"));
    let Some(EmbeddedApp::Editor(editor)) = pad.app().app() else {
        panic!("a storage failure closed the editor");
    };
    assert!(editor.is_dirty());
}

#[test]
fn a_drive_pulled_while_opening_it_returns_home_instead_of_landing_inside() {
    let mut pad = Pad::new(folders);
    let (storage, _requests, _events) = Storage::recording();
    pad.harness.state_mut().storage = storage;
    let ctx = pad.harness.ctx.clone();
    let usb = volume("usb", "USB", Some(pad.path("alpha")));
    update(&mut pad, vec![usb]);
    pad.harness.state_mut().lister =
        crate::files::listing::Lister::spawn_with(ctx, super::slow_listing);
    pad.harness.state_mut().open_volume(0);
    pad.harness
        .state_mut()
        .storage
        .inject(Event::Changed(Vec::new()));
    pad.harness.run_steps(3);
    pad.settle();
    assert_eq!(pad.app().browser.cwd(), pad.home.path());
}

fn has_remove_tile(pad: &Pad) -> bool {
    let app = pad.app();
    (0..app.tile_count()).any(|i| {
        matches!(
            app.tile(i),
            Some(crate::app::actions::Tile::Action(
                crate::app::actions::Action::RemoveDrive
            ))
        )
    })
}

#[test]
fn start_on_a_drive_removes_it_safely_after_leaving_it() {
    let mut pad = Pad::new(folders);
    let (storage, _, releases, events) = Storage::recording_releases();
    pad.harness.state_mut().storage = storage;
    let mount = pad.path("alpha");
    update(&mut pad, vec![volume("usb", "USB Games", Some(mount))]);
    assert!(!has_remove_tile(&pad));
    pad.press(Left);
    for _ in 0..pad.app().places.len() {
        pad.press(Down);
    }
    pad.press(A);
    assert_eq!(pad.app().browser.cwd(), pad.path("alpha"));
    assert_eq!(pad.selected_name(), "note.txt");
    assert!(has_remove_tile(&pad));

    pad.presses(&[Left, Start]);
    assert!(matches!(
        pad.app().screen,
        Screen::Browser(Overlay::Drive { .. })
    ));
    pad.press(A);
    assert_eq!(releases.try_recv().unwrap(), "usb");
    assert_eq!(pad.app().browser.cwd(), pad.home.path());
    assert!(pad.app().storage.is_releasing("usb"));
    assert!(
        pad.harness
            .query_by_label("USB Games · Removing…")
            .is_some()
    );

    update(&mut pad, vec![volume("usb", "USB Games", None)]);
    assert_eq!(pad.app().browser.cwd(), pad.home.path());
    assert!(
        pad.notice()
            .is_none_or(|notice| !notice.contains("removed or unmounted"))
    );
    events.send(Event::Released("usb".into(), Ok(()))).unwrap();
    pad.harness.run_steps(3);
    assert_eq!(
        pad.notice().as_deref(),
        Some("USB Games can be removed now")
    );
    assert!(!pad.app().storage.is_releasing("usb"));
}

#[test]
fn the_grid_tile_removes_the_drive_being_browsed_and_failures_are_shown() {
    let mut pad = Pad::new(folders);
    let (storage, _, releases, events) = Storage::recording_releases();
    pad.harness.state_mut().storage = storage;
    let mount = pad.path("alpha");
    update(&mut pad, vec![volume("usb", "USB Games", Some(mount))]);
    pad.harness.state_mut().open_volume(0);
    pad.settle();
    let tile = (0..pad.app().tile_count())
        .find(|&i| {
            matches!(
                pad.app().tile(i),
                Some(crate::app::actions::Tile::Action(
                    crate::app::actions::Action::RemoveDrive
                ))
            )
        })
        .unwrap();
    pad.harness.state_mut().select(tile);
    pad.press(A);
    assert_eq!(releases.try_recv().unwrap(), "usb");
    events
        .send(Event::Released("usb".into(), Err("target is busy".into())))
        .unwrap();
    pad.harness.run_steps(3);
    assert_eq!(
        pad.notice().as_deref(),
        Some("Couldn't remove USB Games safely: target is busy")
    );
}

#[test]
fn a_drive_listed_while_inside_it_doesnt_shift_the_selection() {
    let mut pad = Pad::new(folders);
    let (storage, _, _, _events) = Storage::recording_releases();
    pad.harness.state_mut().storage = storage;
    let alpha = pad.path("alpha");
    pad.harness.state_mut().open(alpha.clone(), None);
    pad.settle();
    assert_eq!(pad.selected_name(), "note.txt");
    update(&mut pad, vec![volume("usb", "USB Games", Some(alpha))]);
    assert_eq!(pad.selected_name(), "note.txt");
    assert!(!has_remove_tile(&pad));
    pad.harness.state_mut().reload();
    pad.settle();
    assert_eq!(pad.selected_name(), "note.txt");
    assert!(has_remove_tile(&pad));
}

#[test]
fn removing_a_drive_leaves_any_of_its_partitions_and_waits_to_reopen() {
    let mut pad = Pad::new(folders);
    let (storage, requests, releases, _events) = Storage::recording_releases();
    pad.harness.state_mut().storage = storage;
    let mut first = volume("p1", "GAMES", Some(pad.path("alpha")));
    let mut second = volume("p2", "SAVES", Some(pad.path("beta")));
    first.drive = "stick".into();
    second.drive = "stick".into();
    update(&mut pad, vec![first, second]);
    let beta = pad.path("beta");
    pad.harness.state_mut().open(beta, None);
    pad.settle();
    pad.harness.state_mut().remove_safely("p1");
    assert_eq!(releases.try_recv().unwrap(), "p1");
    pad.settle();
    assert_eq!(pad.app().browser.cwd(), pad.home.path());
    pad.harness.state_mut().open_volume(0);
    assert!(requests.try_recv().is_err());
    assert_eq!(pad.notice().as_deref(), Some("Removing GAMES…"));
}

#[test]
fn leaving_a_drive_to_remove_it_isnt_reported_as_it_vanishing() {
    let mut pad = Pad::new(folders);
    let (storage, _, releases, _events) = Storage::recording_releases();
    pad.harness.state_mut().storage = storage;
    let mount = pad.path("alpha");
    update(&mut pad, vec![volume("usb", "USB Games", Some(mount))]);
    pad.harness.state_mut().open_volume(0);
    pad.settle();
    let app = pad.harness.state_mut();
    app.remove_safely("usb");
    assert!(app.browser.pending().is_some());
    app.storage
        .inject(Event::Changed(vec![volume("usb", "USB Games", None)]));
    app.poll_storage();
    assert_eq!(releases.try_recv().unwrap(), "usb");
    assert_eq!(pad.notice().as_deref(), Some("Removing USB Games safely…"));
    pad.settle();
    assert_eq!(pad.app().browser.cwd(), pad.home.path());
}

#[test]
fn a_drive_still_mounting_isnt_removed_and_still_opens() {
    let mut pad = Pad::new(folders);
    let (storage, requests, releases, events) = Storage::recording_releases();
    pad.harness.state_mut().storage = storage;
    update(&mut pad, vec![volume("sd", "SD Card", None)]);
    pad.harness.state_mut().open_volume(0);
    let request = requests.try_recv().unwrap();
    pad.harness.state_mut().remove_safely("sd");
    assert!(releases.try_recv().is_err());
    assert_eq!(
        pad.notice().as_deref(),
        Some("Wait for SD Card to finish mounting before removing it")
    );
    let alpha = pad.path("alpha");
    events
        .send(Event::Mounted(request, Ok(alpha.clone())))
        .unwrap();
    pad.until("the drive to open", |app| app.browser.cwd() == alpha);
}

#[test]
fn a_partition_still_mounting_is_named_with_the_drive_being_removed() {
    let mut pad = Pad::new(folders);
    let (storage, requests, releases, _events) = Storage::recording_releases();
    pad.harness.state_mut().storage = storage;
    let mut first = volume("p1", "GAMES", Some(pad.path("alpha")));
    let mut second = volume("p2", "SAVES", None);
    first.drive = "stick".into();
    second.drive = "stick".into();
    update(&mut pad, vec![first, second]);
    pad.harness.state_mut().open_volume(1);
    requests.try_recv().unwrap();
    pad.harness.state_mut().remove_safely("p1");
    assert!(releases.try_recv().is_err());
    assert_eq!(
        pad.notice().as_deref(),
        Some("Wait for SAVES to finish mounting before removing GAMES")
    );
}

fn stage_copy_of_first_entry(pad: &mut Pad, folder: &str) {
    let folder = pad.path(folder);
    pad.harness.state_mut().open(folder, None);
    pad.settle();
    pad.go_to_first_entry();
    pad.press(Start);
    pad.pick("Copy");
    pad.press(A);
    assert!(pad.app().staged.is_some());
}

#[test]
fn removing_a_drive_drops_a_clipboard_staged_through_a_link_even_after_the_link_is_gone() {
    let mut pad = Pad::new(|home| {
        folders(home);
        std::os::unix::fs::symlink(home.join("alpha"), home.join("usb")).unwrap();
    });
    let (storage, _, releases, _events) = Storage::recording_releases();
    pad.harness.state_mut().storage = storage;
    let alpha = pad.path("alpha");
    update(&mut pad, vec![volume("usb", "USB Games", Some(alpha))]);
    stage_copy_of_first_entry(&mut pad, "usb");
    assert_eq!(pad.app().staged.as_ref().unwrap().from_dir, pad.path("usb"));
    let home = pad.home.path().to_path_buf();
    pad.harness.state_mut().open(home, None);
    pad.settle();
    fs::remove_file(pad.path("usb")).unwrap();
    pad.harness.state_mut().remove_safely("usb");
    assert!(pad.app().staged.is_none());
    assert_eq!(releases.try_recv().unwrap(), "usb");
    assert_eq!(pad.notice().as_deref(), Some("Removing USB Games safely…"));
}

#[rstest]
#[case::on_the_same_drive("stick", true)]
#[case::on_another_drive("other", false)]
fn a_clipboard_from_a_sibling_partition_is_dropped_and_one_from_elsewhere_stays(
    #[case] drive: &str,
    #[case] dropped: bool,
) {
    let mut pad = Pad::new(|home| {
        folders(home);
        fs::write(home.join("beta/save.txt"), "save\n").unwrap();
    });
    let (storage, _, releases, _events) = Storage::recording_releases();
    pad.harness.state_mut().storage = storage;
    let mut first = volume("p1", "GAMES", Some(pad.path("alpha")));
    let mut second = volume("p2", "SAVES", Some(pad.path("beta")));
    first.drive = "stick".into();
    second.drive = drive.into();
    update(&mut pad, vec![first, second]);
    stage_copy_of_first_entry(&mut pad, "beta");
    let home = pad.home.path().to_path_buf();
    pad.harness.state_mut().open(home, None);
    pad.settle();
    pad.harness.state_mut().remove_safely("p1");
    assert_eq!(releases.try_recv().unwrap(), "p1");
    assert_eq!(pad.app().staged.is_none(), dropped);
}

#[test]
fn the_terminal_inside_a_drive_keeps_it_from_being_removed() {
    let mut pad = Pad::new(|home| {
        folders(home);
        std::os::unix::fs::symlink(home.join("alpha"), home.join("usb")).unwrap();
    });
    let (storage, _, releases, _events) = Storage::recording_releases();
    pad.harness.state_mut().storage = storage;
    let alpha = pad.path("alpha");
    update(
        &mut pad,
        vec![volume("usb", "USB Games", Some(alpha.clone()))],
    );
    let usb = pad.path("usb");
    pad.harness.state_mut().open(usb.clone(), None);
    pad.settle();
    pad.go_to_action(Action::Terminal);
    pad.press(A);
    assert!(matches!(pad.app().app(), Some(EmbeddedApp::Terminal)));
    pad.presses(&[B, A]);
    assert!(pad.app().app().is_none());
    pad.until("the shell to be in the drive", |app| {
        app.terminal.cwd().as_deref() == Some(alpha.as_path())
    });
    assert_eq!(pad.app().browser.cwd(), usb);
    pad.harness.state_mut().remove_safely("usb");
    assert!(releases.try_recv().is_err());
    assert_eq!(
        pad.notice().as_deref(),
        Some("The terminal is in USB Games: change its folder or exit it first")
    );
    assert!(!pad.app().storage.is_releasing("usb"));
    pad.go_to_action(Action::Terminal);
    pad.press(A);
    pad.presses(&[Right, A]);
    assert!(pad.app().terminal.cwd().is_none());
}
