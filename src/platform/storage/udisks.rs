use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use futures_lite::StreamExt;
use zbus::{
    Connection, MatchRule, Message, MessageStream, OwnedObjectPath, OwnedVariant, Variant,
    connection,
};

use super::{Event, MountRequest, Volume};

const BUS: &str = "org.freedesktop.UDisks2";
const ROOT: &str = "/org/freedesktop/UDisks2";
const BLOCK: &str = "org.freedesktop.UDisks2.Block";
const FILESYSTEM: &str = "org.freedesktop.UDisks2.Filesystem";
const DRIVE: &str = "org.freedesktop.UDisks2.Drive";
const LOOP: &str = "org.freedesktop.UDisks2.Loop";
const ENCRYPTED: &str = "org.freedesktop.UDisks2.Encrypted";
const OBJECT_MANAGER: &str = "org.freedesktop.DBus.ObjectManager";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const MOUNT_TIMEOUT: Duration = Duration::from_secs(600);

type Properties = HashMap<String, OwnedVariant>;
type Interfaces = HashMap<String, Properties>;
type Objects = HashMap<OwnedObjectPath, Interfaces>;

pub(super) type Connect = Box<dyn FnOnce() -> zbus::Result<Connection> + Send>;

pub(super) fn system() -> zbus::Result<Connection> {
    zbus::block_on(
        connection::Builder::system()
            .method_timeout(MOUNT_TIMEOUT)
            .build(),
    )
}

#[derive(Clone)]
struct Wake {
    sender: Sender<Event>,
    ctx: egui::Context,
}

impl Wake {
    fn send(&self, event: Event) {
        let _ = self.sender.send(event);
        self.ctx.request_repaint();
    }
}

pub(super) struct Client {
    connection: Arc<Mutex<Option<Connection>>>,
    paths: Arc<Mutex<HashMap<String, OwnedObjectPath>>>,
    wake: Wake,
}

impl Client {
    pub(super) fn spawn(ctx: egui::Context, sender: Sender<Event>, connect: Connect) -> Self {
        let client = Self {
            connection: Arc::default(),
            paths: Arc::default(),
            wake: Wake { sender, ctx },
        };
        let (shared, paths, wake) = (
            client.connection.clone(),
            client.paths.clone(),
            client.wake.clone(),
        );
        thread::Builder::new()
            .name("udisks".into())
            .spawn(move || {
                let result = connect().and_then(|connection| {
                    *shared.lock().unwrap_or_else(PoisonError::into_inner) =
                        Some(connection.clone());
                    zbus::block_on(watch(&connection, &paths, &wake))
                });
                if let Err(why) = result {
                    log::warn!("removable drives are unavailable: {why}");
                    wake.send(Event::Unavailable(format!(
                        "Removable drives are unavailable: {why}"
                    )));
                }
            })
            .expect("failed to spawn the UDisks client");
        client
    }
}

impl super::Client for Client {
    fn mount(&self, request: MountRequest) -> Option<()> {
        let path = self
            .paths
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&request.id)?
            .clone();
        let connection = self
            .connection
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()?;
        let wake = self.wake.clone();
        thread::Builder::new()
            .name("udisks-mount".into())
            .spawn(move || {
                let result = zbus::block_on(mount(&connection, &path)).map_err(|why| explain(&why));
                match &result {
                    Ok(at) => log::info!("{} mounted at {}", device(&path), at.display()),
                    Err(why) => log::warn!("{} didn't mount: {why}", device(&path)),
                }
                wake.send(Event::Mounted(request, result));
            })
            .ok()
            .map(drop)
    }

    fn release(&self, id: String) -> Option<()> {
        let path = self
            .paths
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&id)?
            .clone();
        let connection = self
            .connection
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()?;
        let wake = self.wake.clone();
        thread::Builder::new()
            .name("udisks-release".into())
            .spawn(move || {
                let result = zbus::block_on(release(&connection, &path));
                match &result {
                    Ok(()) => log::info!("{} can be removed now", device(&path)),
                    Err(why) => log::warn!("{} wasn't removed safely: {why}", device(&path)),
                }
                wake.send(Event::Released(id, result));
            })
            .ok()
            .map(drop)
    }
}

struct Release {
    unmount: Vec<OwnedObjectPath>,
    lock: Vec<OwnedObjectPath>,
    stop: Option<(OwnedObjectPath, &'static str)>,
}

async fn call(
    connection: &Connection,
    path: &OwnedObjectPath,
    interface: &str,
    method: &str,
) -> Result<(), String> {
    let options: HashMap<&str, Variant<'_>> = HashMap::new();
    connection
        .call_method(Some(BUS), path, Some(interface), method, &(options,))
        .await
        .map(drop)
        .map_err(|why| explain(&why))
}

async fn release(connection: &Connection, block: &OwnedObjectPath) -> Result<(), String> {
    let mut model = Model::default();
    model.sync(
        managed_objects(connection)
            .await
            .map_err(|why| explain(&why))?,
    );
    let plan = model
        .release(block)
        .ok_or_else(|| "The drive is no longer connected".to_owned())?;
    for filesystem in &plan.unmount {
        call(connection, filesystem, FILESYSTEM, "Unmount").await?;
    }
    for encrypted in &plan.lock {
        call(connection, encrypted, ENCRYPTED, "Lock").await?;
    }
    if let Some((drive, method)) = &plan.stop
        && let Err(why) = call(connection, drive, DRIVE, method).await
    {
        log::info!(
            "{method} of {} failed, which is harmless: {why}",
            device(drive)
        );
    }
    Ok(())
}

async fn mount(connection: &Connection, path: &OwnedObjectPath) -> zbus::Result<PathBuf> {
    let options: HashMap<&str, Variant<'_>> = HashMap::new();
    let reply = connection
        .call_method(Some(BUS), path, Some(FILESYSTEM), "Mount", &(options,))
        .await?;
    Ok(PathBuf::from(reply.body().deserialize::<String>()?))
}

fn explain(why: &zbus::Error) -> String {
    match why {
        zbus::Error::MethodError(_, Some(message), _) => message.clone(),
        other => other.to_string(),
    }
}

async fn watch(
    connection: &Connection,
    paths: &Mutex<HashMap<String, OwnedObjectPath>>,
    wake: &Wake,
) -> zbus::Result<()> {
    let udisks = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(BUS)
        .build()?;
    let owner = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender("org.freedesktop.DBus")
        .member("NameOwnerChanged")
        .arg(0, BUS)
        .build()?;
    let signals = MessageStream::for_match_rule(udisks, connection, None)
        .await?
        .or(MessageStream::for_match_rule(owner, connection, None).await?);
    let mut signals = std::pin::pin!(signals);
    let mut model = Model::default();
    let mut shown = None;
    if let Ok(objects) = managed_objects(connection).await {
        model.sync(objects);
    }
    publish(&mut model, &mut shown, paths, wake);
    while let Some(message) = signals.next().await {
        let message = message?;
        if is_owner_change(&message) {
            if let Ok(objects) = managed_objects(connection).await {
                model.sync(objects);
            }
        } else {
            model.apply(&message);
        }
        publish(&mut model, &mut shown, paths, wake);
    }
    Ok(())
}

fn is_owner_change(message: &Message) -> bool {
    let header = message.header();
    header
        .member()
        .is_some_and(|m| m.as_str() == "NameOwnerChanged")
        && message
            .body()
            .deserialize::<(String, String, String)>()
            .is_ok_and(|(_, _, new)| !new.is_empty())
}

async fn managed_objects(connection: &Connection) -> zbus::Result<Objects> {
    connection
        .call_method(
            Some(BUS),
            ROOT,
            Some(OBJECT_MANAGER),
            "GetManagedObjects",
            &(),
        )
        .await?
        .body()
        .deserialize()
}

fn publish(
    model: &mut Model,
    shown: &mut Option<Vec<Volume>>,
    paths: &Mutex<HashMap<String, OwnedObjectPath>>,
    wake: &Wake,
) {
    let volumes = model.volumes();
    if shown.as_ref() == Some(&volumes) {
        return;
    }
    log_changes(shown.as_deref().unwrap_or_default(), &volumes, &model.ids);
    *paths.lock().unwrap_or_else(PoisonError::into_inner) = model
        .ids
        .iter()
        .map(|(path, id)| (id.clone(), path.clone()))
        .collect();
    *shown = Some(volumes.clone());
    wake.send(Event::Changed(volumes));
}

#[derive(Default)]
struct Model {
    objects: Objects,
    ids: HashMap<OwnedObjectPath, String>,
    next_id: u64,
}

impl Model {
    fn sync(&mut self, objects: Objects) {
        self.ids.retain(|path, _| {
            objects
                .get(path)
                .is_some_and(|interfaces| interfaces.contains_key(BLOCK))
        });
        self.objects = objects;
    }

    fn apply(&mut self, message: &Message) {
        let header = message.header();
        let (Some(interface), Some(member)) = (header.interface(), header.member()) else {
            return;
        };
        match (interface.as_str(), member.as_str()) {
            (OBJECT_MANAGER, "InterfacesAdded") => {
                if let Ok((path, interfaces)) = message
                    .body()
                    .deserialize::<(OwnedObjectPath, Interfaces)>()
                {
                    self.objects.entry(path).or_default().extend(interfaces);
                }
            }
            (OBJECT_MANAGER, "InterfacesRemoved") => {
                if let Ok((path, removed)) = message
                    .body()
                    .deserialize::<(OwnedObjectPath, Vec<String>)>()
                {
                    if removed.iter().any(|i| i == BLOCK) {
                        self.ids.remove(&path);
                    }
                    if let Some(interfaces) = self.objects.get_mut(&path) {
                        interfaces.retain(|name, _| !removed.contains(name));
                        if interfaces.is_empty() {
                            self.objects.remove(&path);
                        }
                    }
                }
            }
            (PROPERTIES, "PropertiesChanged") => {
                let Some(path) = header.path().map(|p| OwnedObjectPath::from(p.to_owned())) else {
                    return;
                };
                if let Ok((interface, changed, invalidated)) =
                    message
                        .body()
                        .deserialize::<(String, Properties, Vec<String>)>()
                    && let Some(properties) = self
                        .objects
                        .get_mut(&path)
                        .and_then(|interfaces| interfaces.get_mut(&interface))
                {
                    properties.extend(changed);
                    for name in invalidated {
                        properties.remove(&name);
                    }
                }
            }
            _ => {}
        }
    }

    fn volumes(&mut self) -> Vec<Volume> {
        let mut shown: Vec<(OwnedObjectPath, String, Option<PathBuf>, String)> = self
            .objects
            .iter()
            .filter(|(_, interfaces)| self.removable_filesystem(interfaces))
            .filter_map(|(path, interfaces)| {
                Some((
                    path.clone(),
                    label(&interfaces[BLOCK]),
                    mount_point(&interfaces[FILESYSTEM]),
                    self.drive_path(&interfaces[BLOCK], 4)?.as_str().to_owned(),
                ))
            })
            .collect();
        shown.sort_by(|a, b| a.0.cmp(&b.0));
        let mut volumes: Vec<Volume> = shown
            .into_iter()
            .map(|(path, label, mount, drive)| {
                let id = self
                    .ids
                    .entry(path)
                    .or_insert_with(|| {
                        self.next_id += 1;
                        format!("volume-{}", self.next_id)
                    })
                    .clone();
                Volume {
                    id,
                    label,
                    mount,
                    drive,
                }
            })
            .collect();
        let listed: Vec<&String> = volumes.iter().map(|v| &v.id).collect();
        self.ids.retain(|_, id| listed.contains(&&*id));
        volumes.sort_by(|a, b| {
            a.label
                .to_lowercase()
                .cmp(&b.label.to_lowercase())
                .then(a.id.cmp(&b.id))
        });
        volumes
    }

    fn removable_filesystem(&self, interfaces: &Interfaces) -> bool {
        let (Some(block), true) = (interfaces.get(BLOCK), interfaces.contains_key(FILESYSTEM))
        else {
            return false;
        };
        if flag(block, "HintIgnore")
            || flag(block, "HintSystem")
            || text(block, "IdUsage").as_deref() != Some("filesystem")
            || (interfaces.contains_key(LOOP) && !flag(block, "HintAuto"))
        {
            return false;
        }
        self.drive_of(block, 4).is_some_and(|drive| {
            flag(drive, "Removable")
                || flag(drive, "MediaRemovable")
                || matches!(
                    text(drive, "ConnectionBus").as_deref(),
                    Some("usb" | "sdio")
                )
        })
    }

    fn drive_of(&self, block: &Properties, hops: u8) -> Option<&Properties> {
        self.objects.get(&self.drive_path(block, hops)?)?.get(DRIVE)
    }

    fn drive_path(&self, block: &Properties, hops: u8) -> Option<OwnedObjectPath> {
        if let Some(drive) = object(block, "Drive").filter(|p| p.as_str() != "/") {
            return Some(drive);
        }
        let backing = object(block, "CryptoBackingDevice").filter(|p| p.as_str() != "/")?;
        self.drive_path(
            self.objects.get(&backing)?.get(BLOCK)?,
            hops.checked_sub(1)?,
        )
    }

    fn release(&self, block: &OwnedObjectPath) -> Option<Release> {
        let drive = self.drive_path(self.objects.get(block)?.get(BLOCK)?, 4)?;
        let mut plan = Release {
            unmount: Vec::new(),
            lock: Vec::new(),
            stop: None,
        };
        let mut paths: Vec<_> = self.objects.keys().collect();
        paths.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        for path in paths {
            let interfaces = &self.objects[path];
            let Some(properties) = interfaces.get(BLOCK) else {
                continue;
            };
            if self.drive_path(properties, 4).as_ref() != Some(&drive) {
                continue;
            }
            if interfaces.get(FILESYSTEM).and_then(mount_point).is_some() {
                plan.unmount.push(path.clone());
            }
            if let Some(backing) =
                object(properties, "CryptoBackingDevice").filter(|p| p.as_str() != "/")
            {
                plan.lock.push(backing);
            }
        }
        let properties = self.objects.get(&drive)?.get(DRIVE)?;
        plan.stop = if flag(properties, "CanPowerOff") {
            Some((drive, "PowerOff"))
        } else if flag(properties, "Ejectable") {
            Some((drive, "Eject"))
        } else {
            None
        };
        Some(plan)
    }
}

fn value<T: TryFrom<OwnedVariant>>(properties: &Properties, name: &str) -> Option<T> {
    T::try_from(properties.get(name)?.try_clone().ok()?).ok()
}

fn flag(properties: &Properties, name: &str) -> bool {
    value::<bool>(properties, name).unwrap_or(false)
}

fn text(properties: &Properties, name: &str) -> Option<String> {
    value::<String>(properties, name)
}

fn object(properties: &Properties, name: &str) -> Option<OwnedObjectPath> {
    value::<OwnedObjectPath>(properties, name)
}

fn mount_point(filesystem: &Properties) -> Option<PathBuf> {
    let points = value::<Vec<Vec<u8>>>(filesystem, "MountPoints")?;
    let mut first = points.into_iter().next()?;
    while first.last() == Some(&0) {
        first.pop();
    }
    (!first.is_empty()).then(|| super::super::fs::path_from_bytes(first))
}

fn label(block: &Properties) -> String {
    match text(block, "IdLabel").filter(|l| !l.trim().is_empty()) {
        Some(label) => label,
        None => format!("{} Volume", size(value::<u64>(block, "Size").unwrap_or(0))),
    }
}

fn size(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["kB", "MB", "GB", "TB", "PB", "EB"];
    if bytes < 1000 {
        return format!("{bytes} bytes");
    }
    let mut amount = bytes as f64 / 1000.0;
    let mut unit = 0;
    while amount >= 1000.0 && unit + 1 < UNITS.len() {
        amount /= 1000.0;
        unit += 1;
    }
    format!("{amount:.1} {}", UNITS[unit])
}

#[cfg(test)]
mod tests;

fn log_changes(before: &[Volume], after: &[Volume], ids: &HashMap<OwnedObjectPath, String>) {
    let name = |id: &str| {
        ids.iter()
            .find(|(_, known)| known.as_str() == id)
            .map_or_else(|| format!("volume {id}"), |(path, _)| device(path))
    };
    for volume in after {
        match before.iter().find(|old| old.id == volume.id) {
            None => log::info!(
                "{} appeared, mounted: {}",
                name(&volume.id),
                volume.mount.is_some()
            ),
            Some(old) if old.mount.is_some() != volume.mount.is_some() => log::info!(
                "{} is now mounted: {}",
                name(&volume.id),
                volume.mount.is_some()
            ),
            Some(_) => {}
        }
    }
    for volume in before {
        if !after.iter().any(|new| new.id == volume.id) {
            log::info!("volume {} went away", volume.id);
        }
    }
}

fn device(path: &OwnedObjectPath) -> String {
    path.as_str()
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .to_owned()
}
