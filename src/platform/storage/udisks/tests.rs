use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use futures_lite::StreamExt;
use zbus::{
    Connection, MessageStream, ObjectPath, OwnedObjectPath, OwnedVariant, Variant, connection,
};

use super::super::{Storage, Update, Volume};
use super::{
    BLOCK, BUS, DRIVE, FILESYSTEM, Interfaces, LOOP, OBJECT_MANAGER, PROPERTIES, ROOT, size,
};

struct Bus {
    child: Child,
    address: String,
    _directory: tempfile::TempDir,
}

impl Bus {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let config = directory.path().join("bus.conf");
        std::fs::write(&config, "<busconfig><type>session</type><listen>unix:tmpdir=/tmp</listen><auth>EXTERNAL</auth><policy context=\"default\"><allow own=\"*\"/><allow send_destination=\"*\"/><allow receive_sender=\"*\"/></policy></busconfig>").unwrap();
        let mut child = Command::new("dbus-daemon")
            .arg(format!("--config-file={}", config.display()))
            .args(["--nofork", "--print-address=1"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut address = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        Self {
            child,
            address: address.trim().into(),
            _directory: directory,
        }
    }

    fn connect(&self) -> Connection {
        zbus::block_on(
            connection::Builder::address(self.address.as_str())
                .method_timeout(Duration::from_secs(10))
                .build(),
        )
        .unwrap()
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn owned(value: Variant<'_>) -> OwnedVariant {
    OwnedVariant::try_from(value).unwrap()
}

fn path(name: &str) -> OwnedObjectPath {
    OwnedObjectPath::try_from(format!("/org/freedesktop/UDisks2/{name}")).unwrap()
}

fn drive(removable: bool, bus: &str) -> Interfaces {
    HashMap::from([(
        DRIVE.to_owned(),
        HashMap::from([
            ("Removable".to_owned(), owned(Variant::from(removable))),
            ("MediaRemovable".to_owned(), owned(Variant::from(false))),
            ("ConnectionBus".to_owned(), owned(Variant::from(bus))),
        ]),
    )])
}

struct Partition<'a> {
    label: &'a str,
    drive: &'a str,
    usage: &'a str,
    system: bool,
    backing: &'a str,
    looped: bool,
}

impl Default for Partition<'_> {
    fn default() -> Self {
        Self {
            label: "",
            drive: "drives/usb",
            usage: "filesystem",
            system: false,
            backing: "",
            looped: false,
        }
    }
}

fn partition(part: &Partition<'_>) -> Interfaces {
    let object = |name: &str| {
        if name.is_empty() {
            owned(Variant::from(ObjectPath::try_from("/").unwrap()))
        } else {
            owned(Variant::from(path(name).into_inner()))
        }
    };
    let mut interfaces = HashMap::from([
        (
            BLOCK.to_owned(),
            HashMap::from([
                ("IdLabel".to_owned(), owned(Variant::from(part.label))),
                ("IdUsage".to_owned(), owned(Variant::from(part.usage))),
                ("Size".to_owned(), owned(Variant::from(31_914_983_424_u64))),
                ("HintIgnore".to_owned(), owned(Variant::from(false))),
                ("HintSystem".to_owned(), owned(Variant::from(part.system))),
                ("HintAuto".to_owned(), owned(Variant::from(false))),
                ("Drive".to_owned(), object(part.drive)),
                ("CryptoBackingDevice".to_owned(), object(part.backing)),
            ]),
        ),
        (
            FILESYSTEM.to_owned(),
            HashMap::from([(
                "MountPoints".to_owned(),
                owned(Variant::from(Vec::<Vec<u8>>::new())),
            )]),
        ),
    ]);
    if part.looped {
        interfaces.insert(LOOP.to_owned(), HashMap::new());
    }
    interfaces
}

#[derive(Default)]
struct State {
    objects: HashMap<OwnedObjectPath, Interfaces>,
    mounts: Vec<OwnedObjectPath>,
    refuse: Option<String>,
    hold: Option<Receiver<()>>,
    busy: bool,
    calls: Vec<(String, String)>,
}

struct Fake {
    connection: Connection,
    state: Arc<Mutex<State>>,
}

impl Fake {
    fn start(bus: &Bus, objects: Vec<(&str, Interfaces)>) -> Self {
        let connection = bus.connect();
        let state = Arc::new(Mutex::new(State {
            objects: objects
                .into_iter()
                .map(|(name, interfaces)| (path(name), interfaces))
                .collect(),
            ..State::default()
        }));
        let (serving, shared) = (connection.clone(), state.clone());
        let calls = MessageStream::from(&connection);
        thread::spawn(move || zbus::block_on(serve(serving, calls, shared)));
        zbus::block_on(connection.request_name(BUS)).unwrap();
        Self { connection, state }
    }

    fn add(&self, name: &str, interfaces: Interfaces) {
        self.state
            .lock()
            .unwrap()
            .objects
            .insert(path(name), interfaces.clone());
        zbus::block_on(self.connection.emit_signal(
            None::<()>,
            ROOT,
            OBJECT_MANAGER,
            "InterfacesAdded",
            &(path(name), interfaces),
        ))
        .unwrap();
    }

    fn remove(&self, name: &str) {
        let removed = self.state.lock().unwrap().objects.remove(&path(name));
        let names: Vec<String> = removed.unwrap().into_keys().collect();
        zbus::block_on(self.connection.emit_signal(
            None::<()>,
            ROOT,
            OBJECT_MANAGER,
            "InterfacesRemoved",
            &(path(name), names),
        ))
        .unwrap();
    }

    fn mounts(&self) -> usize {
        self.state.lock().unwrap().mounts.len()
    }
}

async fn serve(connection: Connection, mut calls: MessageStream, state: Arc<Mutex<State>>) {
    while let Some(Ok(call)) = calls.next().await {
        let (member, target) = {
            let header = call.header();
            if header.message_type() != zbus::message::Type::MethodCall {
                continue;
            }
            (
                header.member().map(ToString::to_string).unwrap_or_default(),
                header.path().map(|p| OwnedObjectPath::from(p.to_owned())),
            )
        };
        match member.as_str() {
            "GetManagedObjects" => {
                let objects = state.lock().unwrap().objects.clone();
                connection.reply(&call.header(), &objects).await.unwrap();
            }
            "Unmount" | "Lock" | "PowerOff" | "Eject" => {
                let target = target.unwrap();
                let busy = {
                    let mut state = state.lock().unwrap();
                    let name = target.as_str().trim_start_matches(ROOT).to_owned();
                    state.calls.push((member.clone(), name));
                    state.busy && member == "Unmount"
                };
                if busy {
                    let _ = connection
                        .reply_error(
                            &call.header(),
                            "org.freedesktop.UDisks2.Error.DeviceBusy",
                            &"Error unmounting /dev/sdb1: target is busy",
                        )
                        .await;
                    continue;
                }
                if member == "Unmount" {
                    set_mount_points(&connection, &state, &target, Vec::new()).await;
                }
                connection.reply(&call.header(), &()).await.unwrap();
            }
            "Mount" => {
                let target = target.unwrap();
                let (refuse, hold) = {
                    let mut state = state.lock().unwrap();
                    state.mounts.push(target.clone());
                    (state.refuse.clone(), state.hold.take())
                };
                let (connection, state) = (connection.clone(), state.clone());
                thread::spawn(move || {
                    zbus::block_on(mount(&connection, &state, &call, target, refuse, hold));
                });
            }
            _ => {}
        }
    }
}

async fn set_mount_points(
    connection: &Connection,
    state: &Mutex<State>,
    target: &OwnedObjectPath,
    points: Vec<Vec<u8>>,
) {
    let changed = HashMap::from([("MountPoints".to_owned(), owned(Variant::from(points)))]);
    if let Some(interfaces) = state.lock().unwrap().objects.get_mut(target) {
        interfaces.get_mut(FILESYSTEM).unwrap().extend(
            changed
                .iter()
                .map(|(k, v)| (k.clone(), v.try_clone().unwrap())),
        );
    }
    connection
        .emit_signal(
            None::<()>,
            target,
            PROPERTIES,
            "PropertiesChanged",
            &(FILESYSTEM, changed, Vec::<String>::new()),
        )
        .await
        .unwrap();
}

async fn mount(
    connection: &Connection,
    state: &Mutex<State>,
    call: &zbus::Message,
    target: OwnedObjectPath,
    refuse: Option<String>,
    hold: Option<Receiver<()>>,
) {
    if let Some(message) = refuse {
        if let Some(hold) = &hold {
            let _ = hold.recv();
        }
        let _ = connection
            .reply_error(
                &call.header(),
                "org.freedesktop.UDisks2.Error.NotAuthorized",
                &message,
            )
            .await;
        return;
    }
    let point = format!(
        "/run/media/deck/{}",
        target.as_str().rsplit('/').next().unwrap()
    );
    let mut bytes = point.clone().into_bytes();
    bytes.push(0);
    let changed = HashMap::from([("MountPoints".to_owned(), owned(Variant::from(vec![bytes])))]);
    if let Some(interfaces) = state.lock().unwrap().objects.get_mut(&target) {
        interfaces.get_mut(FILESYSTEM).unwrap().extend(
            changed
                .iter()
                .map(|(k, v)| (k.clone(), v.try_clone().unwrap())),
        );
    }
    connection
        .emit_signal(
            None::<()>,
            &target,
            PROPERTIES,
            "PropertiesChanged",
            &(FILESYSTEM, changed, Vec::<String>::new()),
        )
        .await
        .unwrap();
    if let Some(hold) = &hold {
        let _ = hold.recv();
    }
    let _ = connection.reply(&call.header(), &point).await;
}

fn storage(bus: &Bus) -> Storage {
    let address = bus.address.clone();
    Storage::spawn_with(
        egui::Context::default(),
        Box::new(move || {
            zbus::block_on(
                connection::Builder::address(address.as_str())
                    .method_timeout(Duration::from_secs(10))
                    .build(),
            )
        }),
    )
}

fn until(
    storage: &mut Storage,
    what: &str,
    mut done: impl FnMut(&Storage, &[Update]) -> bool,
) -> Vec<Update> {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut updates = Vec::new();
    loop {
        while let Some(update) = storage.poll() {
            updates.push(update);
        }
        if done(storage, &updates) {
            return updates;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for {what}: {:?}",
            storage.volumes()
        );
        thread::sleep(Duration::from_millis(10));
    }
}

fn labels(storage: &Storage) -> Vec<&str> {
    storage.volumes().iter().map(|v| v.label.as_str()).collect()
}

fn usb_stick() -> Vec<(&'static str, Interfaces)> {
    vec![
        ("drives/usb", drive(true, "usb")),
        (
            "block_devices/sdb1",
            partition(&Partition {
                label: "STICK",
                ..Partition::default()
            }),
        ),
    ]
}

#[test]
fn only_removable_filesystems_are_listed_with_their_names() {
    let bus = Bus::new();
    let _fake = Fake::start(
        &bus,
        vec![
            ("drives/usb", drive(true, "usb")),
            ("drives/sd", drive(false, "sdio")),
            ("drives/nvme", drive(false, "")),
            (
                "block_devices/sdb1",
                partition(&Partition {
                    label: "STICK",
                    ..Partition::default()
                }),
            ),
            (
                "block_devices/mmcblk0p1",
                partition(&Partition {
                    drive: "drives/sd",
                    ..Partition::default()
                }),
            ),
            (
                "block_devices/nvme0n1p8",
                partition(&Partition {
                    label: "home",
                    drive: "drives/nvme",
                    system: true,
                    ..Partition::default()
                }),
            ),
            (
                "block_devices/sdc1",
                partition(&Partition {
                    label: "LOCKED",
                    usage: "crypto",
                    ..Partition::default()
                }),
            ),
            (
                "block_devices/dm_2d0",
                partition(&Partition {
                    label: "SECRET",
                    drive: "",
                    backing: "block_devices/sdc1",
                    ..Partition::default()
                }),
            ),
            (
                "block_devices/loop0",
                partition(&Partition {
                    label: "SNAP",
                    looped: true,
                    ..Partition::default()
                }),
            ),
        ],
    );
    let mut storage = storage(&bus);
    until(&mut storage, "the drives", |s, _| s.volumes().len() == 3);
    assert_eq!(labels(&storage), ["31.9 GB Volume", "SECRET", "STICK"]);
}

#[test]
fn mounting_reports_the_path_and_the_mounted_snapshot_finishes_it() {
    let bus = Bus::new();
    let fake = Fake::start(&bus, usb_stick());
    let mut storage = storage(&bus);
    until(&mut storage, "the stick", |s, _| s.volumes().len() == 1);
    let (release, hold) = mpsc::channel();
    fake.state.lock().unwrap().hold = Some(hold);
    let id = storage.volumes()[0].id.clone();
    let request = storage.mount(id.clone()).unwrap();
    assert_eq!(storage.mount(id), Some(request.clone()));
    let updates = until(&mut storage, "the mount", |_, u| {
        u.iter().any(|u| u.completed.is_some())
    });
    let completed = updates.iter().find_map(|u| u.completed.clone()).unwrap();
    assert_eq!(
        completed,
        (request, Ok(PathBuf::from("/run/media/deck/sdb1")))
    );
    assert_eq!(
        storage.volumes()[0].mount,
        Some(PathBuf::from("/run/media/deck/sdb1"))
    );
    assert_eq!(fake.mounts(), 1);
    release.send(()).unwrap();
}

#[test]
fn a_refused_mount_reports_udisks_message() {
    let bus = Bus::new();
    let fake = Fake::start(&bus, usb_stick());
    fake.state.lock().unwrap().refuse = Some("Not authorized to perform operation".into());
    let mut storage = storage(&bus);
    until(&mut storage, "the stick", |s, _| s.volumes().len() == 1);
    let request = storage.mount(storage.volumes()[0].id.clone()).unwrap();
    let updates = until(&mut storage, "the refusal", |_, u| {
        u.iter().any(|u| u.completed.is_some())
    });
    assert_eq!(
        updates.iter().find_map(|u| u.completed.clone()),
        Some((request, Err("Not authorized to perform operation".into())))
    );
}

#[test]
fn a_replacement_at_the_same_path_is_a_new_volume_and_late_replies_cant_touch_it() {
    let bus = Bus::new();
    let fake = Fake::start(&bus, usb_stick());
    let mut storage = storage(&bus);
    until(&mut storage, "the stick", |s, _| s.volumes().len() == 1);
    let old = storage.volumes()[0].id.clone();
    fake.state.lock().unwrap().refuse = Some("held".into());
    fake.remove("block_devices/sdb1");
    until(&mut storage, "the removal", |s, _| s.volumes().is_empty());
    fake.add(
        "block_devices/sdb1",
        partition(&Partition {
            label: "OTHER",
            ..Partition::default()
        }),
    );
    until(&mut storage, "the replacement", |s, _| {
        labels(s) == ["OTHER"]
    });
    let new = storage.volumes()[0].id.clone();
    assert_ne!(old, new);
    assert!(storage.mount(old).is_none());
}

#[test]
fn removal_cancels_a_pending_mount_and_its_late_reply_is_ignored() {
    let bus = Bus::new();
    let fake = Fake::start(&bus, usb_stick());
    let mut storage = storage(&bus);
    until(&mut storage, "the stick", |s, _| s.volumes().len() == 1);
    let (release, hold) = mpsc::channel::<()>();
    fake.state.lock().unwrap().refuse = Some("late".into());
    fake.state.lock().unwrap().hold = Some(hold);
    let id = storage.volumes()[0].id.clone();
    storage.mount(id.clone()).unwrap();
    fake.remove("block_devices/sdb1");
    until(&mut storage, "the removal", |s, _| s.volumes().is_empty());
    assert!(!storage.is_mounting(&id));
    drop(release);
    thread::sleep(Duration::from_millis(200));
    let updates = until(&mut storage, "quiet", |_, _| true);
    assert!(updates.iter().all(|u| u.completed.is_none()));
}

#[test]
fn a_restarted_udisks_is_listed_again() {
    let bus = Bus::new();
    let fake = Fake::start(&bus, usb_stick());
    let mut storage = storage(&bus);
    until(&mut storage, "the stick", |s, _| s.volumes().len() == 1);
    drop(fake);
    let _restarted = Fake::start(
        &bus,
        vec![
            ("drives/usb", drive(true, "usb")),
            (
                "block_devices/sdd1",
                partition(&Partition {
                    label: "AFTER",
                    ..Partition::default()
                }),
            ),
        ],
    );
    until(&mut storage, "the restart", |s, _| labels(s) == ["AFTER"]);
}

#[test]
fn no_bus_reports_drives_unavailable_once() {
    let mut storage = Storage::spawn_with(
        egui::Context::default(),
        Box::new(|| Err(zbus::Error::Failure("no system bus".into()))),
    );
    let updates = until(&mut storage, "the problem", |_, u| {
        u.iter().any(|u| u.problem.is_some())
    });
    assert_eq!(
        updates
            .iter()
            .filter_map(|u| u.problem.clone())
            .collect::<Vec<_>>(),
        ["Removable drives are unavailable: no system bus"]
    );
    assert_eq!(storage.volumes(), &[] as &[Volume]);
}

#[test]
fn sizes_read_like_glib() {
    assert_eq!(size(512), "512 bytes");
    assert_eq!(size(31_914_983_424), "31.9 GB");
    assert_eq!(size(1_500_000), "1.5 MB");
}

#[test]
fn signals_from_a_restarted_udisks_still_arrive() {
    let bus = Bus::new();
    let fake = Fake::start(&bus, usb_stick());
    let mut storage = storage(&bus);
    until(&mut storage, "the stick", |s, _| s.volumes().len() == 1);
    drop(fake);
    let restarted = Fake::start(&bus, vec![("drives/usb", drive(true, "usb"))]);
    until(&mut storage, "the restart", |s, _| s.volumes().is_empty());
    restarted.add(
        "block_devices/sde1",
        partition(&Partition {
            label: "PLUGGED",
            ..Partition::default()
        }),
    );
    until(&mut storage, "a signal from the new owner", |s, _| {
        labels(s) == ["PLUGGED"]
    });
}

#[test]
fn a_crypto_backing_cycle_is_not_followed_forever() {
    let bus = Bus::new();
    let _fake = Fake::start(
        &bus,
        vec![
            (
                "block_devices/dm_2d0",
                partition(&Partition {
                    label: "A",
                    drive: "",
                    backing: "block_devices/dm_2d1",
                    ..Partition::default()
                }),
            ),
            (
                "block_devices/dm_2d1",
                partition(&Partition {
                    label: "B",
                    drive: "",
                    backing: "block_devices/dm_2d0",
                    ..Partition::default()
                }),
            ),
            ("drives/usb", drive(true, "usb")),
            (
                "block_devices/sdb1",
                partition(&Partition {
                    label: "STICK",
                    ..Partition::default()
                }),
            ),
        ],
    );
    let mut storage = storage(&bus);
    until(&mut storage, "the stick", |s, _| labels(s) == ["STICK"]);
}

fn stoppable(removable: bool, bus: &str, power_off: bool, eject: bool) -> Interfaces {
    let mut interfaces = drive(removable, bus);
    let properties = interfaces.get_mut(DRIVE).unwrap();
    properties.insert("CanPowerOff".to_owned(), owned(Variant::from(power_off)));
    properties.insert("Ejectable".to_owned(), owned(Variant::from(eject)));
    interfaces
}

fn mounted(mut interfaces: Interfaces, point: &str) -> Interfaces {
    let mut bytes = point.as_bytes().to_vec();
    bytes.push(0);
    interfaces
        .get_mut(FILESYSTEM)
        .unwrap()
        .insert("MountPoints".to_owned(), owned(Variant::from(vec![bytes])));
    interfaces
}

fn release(storage: &mut Storage, label: &str) -> Result<(), String> {
    let id = storage
        .volumes()
        .iter()
        .find(|v| v.label == label)
        .unwrap()
        .id
        .clone();
    assert!(storage.release(&id));
    assert!(storage.is_releasing(&id));
    let updates = until(storage, "the release", |_, u| {
        u.iter().any(|u| u.released.is_some())
    });
    assert!(!storage.is_releasing(&id));
    let (released, result) = updates.into_iter().find_map(|u| u.released).unwrap();
    assert_eq!(released, label);
    result
}

#[test]
fn remove_safely_unmounts_the_whole_drive_locks_it_and_powers_it_off() {
    let bus = Bus::new();
    let fake = Fake::start(
        &bus,
        vec![
            ("drives/usb", stoppable(true, "usb", true, true)),
            ("drives/other", stoppable(true, "usb", true, false)),
            (
                "block_devices/sdb1",
                mounted(
                    partition(&Partition {
                        label: "STICK",
                        ..Partition::default()
                    }),
                    "/run/media/deck/STICK",
                ),
            ),
            (
                "block_devices/sdb2",
                partition(&Partition {
                    label: "SPARE",
                    ..Partition::default()
                }),
            ),
            (
                "block_devices/sdb3",
                partition(&Partition {
                    label: "LOCKED",
                    usage: "crypto",
                    ..Partition::default()
                }),
            ),
            (
                "block_devices/dm_2d0",
                mounted(
                    partition(&Partition {
                        label: "SECRET",
                        drive: "",
                        backing: "block_devices/sdb3",
                        ..Partition::default()
                    }),
                    "/run/media/deck/SECRET",
                ),
            ),
            (
                "block_devices/sdc1",
                mounted(
                    partition(&Partition {
                        label: "OTHER",
                        drive: "drives/other",
                        ..Partition::default()
                    }),
                    "/run/media/deck/OTHER",
                ),
            ),
        ],
    );
    let mut storage = storage(&bus);
    until(&mut storage, "the drives", |s, _| s.volumes().len() == 4);
    assert_eq!(release(&mut storage, "STICK"), Ok(()));
    let calls = fake.state.lock().unwrap().calls.clone();
    let call = |member: &str, target: &str| (member.to_owned(), format!("/{target}"));
    assert_eq!(
        calls,
        [
            call("Unmount", "block_devices/dm_2d0"),
            call("Unmount", "block_devices/sdb1"),
            call("Lock", "block_devices/sdb3"),
            call("PowerOff", "drives/usb"),
        ]
    );
}

#[test]
fn a_busy_drive_isnt_powered_off_and_says_why() {
    let bus = Bus::new();
    let fake = Fake::start(
        &bus,
        vec![
            ("drives/usb", stoppable(true, "usb", true, false)),
            (
                "block_devices/sdb1",
                mounted(
                    partition(&Partition {
                        label: "STICK",
                        ..Partition::default()
                    }),
                    "/run/media/deck/STICK",
                ),
            ),
        ],
    );
    fake.state.lock().unwrap().busy = true;
    let mut storage = storage(&bus);
    until(&mut storage, "the stick", |s, _| s.volumes().len() == 1);
    assert_eq!(
        release(&mut storage, "STICK"),
        Err("Error unmounting /dev/sdb1: target is busy".to_owned())
    );
    let calls = fake.state.lock().unwrap().calls.clone();
    assert_eq!(calls.len(), 1);
    assert!(storage.volumes()[0].mount.is_some());
}

#[test]
fn a_card_reader_ejects_and_an_sd_slot_only_unmounts() {
    for (drive, expected) in [
        (stoppable(true, "usb", false, true), Some("Eject")),
        (stoppable(false, "sdio", false, false), None),
    ] {
        let bus = Bus::new();
        let fake = Fake::start(
            &bus,
            vec![
                ("drives/usb", drive),
                (
                    "block_devices/sdb1",
                    mounted(
                        partition(&Partition {
                            label: "CARD",
                            ..Partition::default()
                        }),
                        "/run/media/deck/CARD",
                    ),
                ),
            ],
        );
        let mut storage = storage(&bus);
        until(&mut storage, "the card", |s, _| s.volumes().len() == 1);
        assert_eq!(release(&mut storage, "CARD"), Ok(()));
        until(&mut storage, "the unmount", |s, _| {
            s.volumes()[0].mount.is_none()
        });
        let calls = fake.state.lock().unwrap().calls.clone();
        let stopped: Vec<_> = calls.iter().skip(1).map(|(m, _)| m.as_str()).collect();
        assert_eq!(stopped, expected.into_iter().collect::<Vec<_>>());
    }
}
