use super::*;

fn volume(id: &str, mount: Option<&str>) -> Volume {
    Volume {
        id: id.into(),
        label: id.into(),
        mount: mount.map(PathBuf::from),
        drive: id.into(),
    }
}

fn drain(storage: &mut Storage) -> Vec<Update> {
    std::iter::from_fn(|| storage.poll()).collect()
}

#[test]
fn mounting_an_already_pending_volume_shares_the_operation() {
    let (mut storage, requests, events) = Storage::recording();
    events
        .send(Event::Changed(vec![volume("usb", None)]))
        .unwrap();
    drain(&mut storage);
    let first = storage.mount("usb".into()).unwrap();
    assert_eq!(requests.try_recv().unwrap(), first);
    assert_eq!(storage.mount("usb".into()), Some(first.clone()));
    assert!(requests.try_recv().is_err());
    events
        .send(Event::Mounted(first.clone(), Err("denied".into())))
        .unwrap();
    assert_eq!(
        drain(&mut storage).pop().unwrap().completed.unwrap().1,
        Err("denied".into())
    );
    assert!(!storage.is_mounting("usb"));
    assert_ne!(storage.mount("usb".into()).unwrap(), first);
}

#[test]
fn a_mounted_snapshot_completes_the_open_without_waiting_for_its_mount_callback() {
    let (mut storage, requests, events) = Storage::recording();
    events
        .send(Event::Changed(vec![
            volume("usb", None),
            volume("sd", None),
        ]))
        .unwrap();
    drain(&mut storage);
    storage.mount("usb".into()).unwrap();
    let sd = storage.mount("sd".into()).unwrap();
    assert_eq!(requests.try_iter().count(), 2);
    events
        .send(Event::Changed(vec![
            volume("usb", None),
            volume("sd", Some("/media/SD")),
        ]))
        .unwrap();
    let updates = drain(&mut storage);
    assert_eq!(
        updates.last().unwrap().completed.as_ref(),
        Some(&(sd, Ok("/media/SD".into())))
    );
    assert!(storage.is_mounting("usb"));
    assert!(!storage.is_mounting("sd"));
}

#[test]
fn an_unrelated_removal_and_a_mount_completion_in_one_snapshot_are_both_reported() {
    let (mut storage, _requests, events) = Storage::recording();
    events
        .send(Event::Changed(vec![
            volume("usb", None),
            volume("sd", Some("/media/SD")),
        ]))
        .unwrap();
    drain(&mut storage);
    let usb = storage.mount("usb".into()).unwrap();
    events
        .send(Event::Changed(vec![volume("usb", Some("/media/USB"))]))
        .unwrap();
    let updates = drain(&mut storage);
    assert!(
        updates
            .iter()
            .any(|update| update.removed == [PathBuf::from("/media/SD")])
    );
    assert!(
        updates
            .iter()
            .any(|update| update.completed == Some((usb.clone(), Ok("/media/USB".into()))))
    );
    assert!(!storage.is_mounting("usb"));
    assert_eq!(storage.volumes(), &[volume("usb", Some("/media/USB"))]);
}

#[test]
fn a_removed_volume_cancels_its_operation_and_late_results_cannot_touch_its_replacement() {
    let (mut storage, _requests, events) = Storage::recording();
    events
        .send(Event::Changed(vec![volume("old-instance", None)]))
        .unwrap();
    drain(&mut storage);
    let old = storage.mount("old-instance".into()).unwrap();
    events
        .send(Event::Changed(vec![volume("new-instance", None)]))
        .unwrap();
    drain(&mut storage);
    assert!(!storage.is_mounting("old-instance"));
    let new = storage.mount("new-instance".into()).unwrap();
    events
        .send(Event::Mounted(old, Ok("/media/OLD".into())))
        .unwrap();
    assert_eq!(drain(&mut storage).len(), 0);
    assert_eq!(storage.volumes(), &[volume("new-instance", None)]);
    events
        .send(Event::Mounted(new.clone(), Ok("/media/NEW".into())))
        .unwrap();
    assert_eq!(
        drain(&mut storage).last().unwrap().completed.as_ref(),
        Some(&(new, Ok("/media/NEW".into())))
    );
}
