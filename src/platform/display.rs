use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

const ROOT: &str = "/sys/class/drm";
const RESCAN: Duration = Duration::from_secs(1);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Display {
    pub key: String,
    pub name: String,
}

#[derive(Clone, PartialEq, Eq)]
struct Connector {
    name: String,
    display: Option<Display>,
    enabled: bool,
}

struct Watcher {
    connectors: Arc<Mutex<Vec<Connector>>>,
    stop: Option<mpsc::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Watcher {
    fn connectors(&self) -> MutexGuard<'_, Vec<Connector>> {
        self.connectors
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.stop.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[derive(Default)]
pub struct Displays {
    watcher: Option<Watcher>,
}

impl Displays {
    #[cfg(test)]
    pub fn without_sysfs() -> Self {
        Self {
            watcher: Some(Watcher {
                connectors: Arc::default(),
                stop: None,
                thread: None,
            }),
        }
    }

    pub fn current(
        &mut self,
        ctx: &egui::Context,
        monitor: Option<&str>,
        size: [u32; 2],
        fit: bool,
    ) -> Display {
        let watcher = self
            .watcher
            .get_or_insert_with(|| watch(ctx.clone(), PathBuf::from(ROOT)));
        identify(&watcher.connectors(), monitor, size, fit)
    }
}

fn watch(ctx: egui::Context, root: PathBuf) -> Watcher {
    let connectors = Arc::new(Mutex::new(scan(&root)));
    let shared = Arc::clone(&connectors);
    let (stop, stopped) = mpsc::channel::<()>();
    let thread = std::thread::Builder::new()
        .name("displays".into())
        .spawn(move || {
            while let Err(RecvTimeoutError::Timeout) = stopped.recv_timeout(RESCAN) {
                let fresh = scan(&root);
                let mut current = shared.lock().unwrap_or_else(PoisonError::into_inner);
                if *current != fresh {
                    *current = fresh;
                    ctx.request_repaint();
                }
            }
        })
        .ok();
    Watcher {
        connectors,
        stop: Some(stop),
        thread,
    }
}

fn scan(root: &Path) -> Vec<Connector> {
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut connectors = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if fs::read_to_string(path.join("status")).is_ok_and(|s| s.trim() == "connected") {
            let file_name = entry.file_name();
            let Some((_, name)) = file_name.to_str().and_then(|s| s.split_once('-')) else {
                continue;
            };
            connectors.push(Connector {
                name: name.to_owned(),
                display: fs::read(path.join("edid"))
                    .ok()
                    .and_then(|data| edid(&data)),
                enabled: fs::read_to_string(path.join("enabled"))
                    .is_ok_and(|s| s.trim() == "enabled"),
            });
        }
    }
    connectors.sort_by(|a, b| a.name.cmp(&b.name));
    connectors
}

fn identify(connectors: &[Connector], monitor: Option<&str>, size: [u32; 2], fit: bool) -> Display {
    let fallback = |name: &str| Display {
        key: format!("{name}-{}x{}", size[0], size[1]),
        name: name.to_owned(),
    };
    let matched = monitor.and_then(|name| {
        aliases(name).find_map(|alias| {
            let found: Vec<&Connector> = connectors
                .iter()
                .filter(|c| same_connector(&c.name, &alias))
                .collect();
            (!found.is_empty()).then_some(found)
        })
    });
    let connector = match matched.as_deref() {
        Some([one]) => Some(*one),
        Some(_) => return fallback(monitor.unwrap_or_default()),
        None if fit => {
            let active = connectors.iter().any(|c| c.enabled);
            connectors
                .iter()
                .filter(|c| !active || c.enabled)
                .min_by_key(|c| {
                    (
                        c.name.starts_with("eDP") || c.name.starts_with("LVDS"),
                        &c.name,
                    )
                })
        }
        None => None,
    };
    if let Some(display) = connector.and_then(|c| c.display.clone()) {
        return display;
    }
    fallback(connector.map_or_else(|| monitor.unwrap_or("Unknown display"), |c| &c.name))
}

fn same_connector(sysfs: &str, monitor: &str) -> bool {
    sysfs.replace("HDMI-A-", "HDMI-") == monitor.replace("HDMI-A-", "HDMI-")
}

fn aliases(name: &str) -> impl Iterator<Item = String> {
    let amdgpu = name
        .rsplit_once('-')
        .and_then(|(kind, index)| Some((kind, index.parse::<u32>().ok()?)))
        .and_then(|(kind, index)| {
            let kind = match kind {
                "DisplayPort" => "DP",
                "HDMI-A" => kind,
                "DVI-D" | "DVI-I" | "VGA" if index == 0 => kind,
                _ => return None,
            };
            Some(format!("{kind}-{}", index + 1))
        })
        .or_else(|| (name == "eDP").then(|| "eDP-1".to_owned()));
    let exact = (!name.starts_with("DisplayPort-")).then(|| name.to_owned());
    exact.into_iter().chain(amdgpu)
}

fn edid(data: &[u8]) -> Option<Display> {
    let block = data.get(..128)?;
    if block[..8] != [0, 255, 255, 255, 255, 255, 255, 0]
        || block.iter().fold(0u8, |sum, byte| sum.wrapping_add(*byte)) != 0
    {
        return None;
    }
    let vendor = u16::from_be_bytes([block[8], block[9]]);
    let letters = [10, 5, 0].map(|shift| ((vendor >> shift) & 31) as u8);
    if !letters.iter().all(|c| (1..=26).contains(c)) {
        return None;
    }
    let vendor: String = letters
        .map(|c| char::from(b'A' + c - 1))
        .into_iter()
        .collect();
    let product = u16::from_le_bytes([block[10], block[11]]);
    let serial = u32::from_le_bytes(block[12..16].try_into().ok()?);
    let descriptor = |tag| {
        block[54..126]
            .as_chunks::<18>()
            .0
            .iter()
            .find_map(|d| {
                (d[..3] == [0, 0, 0] && d[3] == tag).then(|| {
                    String::from_utf8_lossy(&d[5..18])
                        .trim_matches(|c: char| c.is_ascii_control() || c.is_whitespace())
                        .to_owned()
                })
            })
            .unwrap_or_default()
    };
    let name = descriptor(0xfc);
    let text_serial = descriptor(0xff);
    Some(Display {
        key: format!("{vendor}-{product:04x}-{serial:08x}-{text_serial}-{name}"),
        name: if name.is_empty() {
            format!("{vendor} {product:04x}")
        } else {
            name
        },
    })
}

#[cfg(test)]
mod tests;
