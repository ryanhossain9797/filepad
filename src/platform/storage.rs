use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Volume {
    pub id: String,
    pub label: String,
    pub mount: Option<PathBuf>,
    pub drive: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MountRequest {
    pub id: String,
    token: u64,
}

#[derive(Debug)]
pub(crate) enum Event {
    Changed(Vec<Volume>),
    Mounted(MountRequest, Result<PathBuf, String>),
    Released(String, Result<(), String>),
    Unavailable(String),
}

#[derive(Default)]
pub struct Update {
    pub removed: Vec<PathBuf>,
    pub completed: Option<(MountRequest, Result<PathBuf, String>)>,
    pub released: Option<(String, Result<(), String>)>,
    pub problem: Option<String>,
}

pub struct Storage {
    volumes: Vec<Volume>,
    mounting: HashMap<String, MountRequest>,
    releasing: HashMap<String, String>,
    client: Option<udisks::Client>,
    events: Receiver<Event>,
    sender: Sender<Event>,
    updates: VecDeque<Update>,
    next_token: u64,
    #[cfg(test)]
    recording: Option<recording::Recording>,
}

impl Default for Storage {
    fn default() -> Self {
        let (sender, events) = mpsc::channel();
        Self {
            volumes: Vec::new(),
            mounting: HashMap::new(),
            releasing: HashMap::new(),
            client: None,
            events,
            sender,
            updates: VecDeque::new(),
            next_token: 0,
            #[cfg(test)]
            recording: None,
        }
    }
}

impl Storage {
    pub fn spawn(ctx: egui::Context) -> Self {
        if !cfg!(target_os = "linux") {
            return Self::default();
        }
        Self::spawn_with(ctx, Box::new(udisks::system))
    }

    fn spawn_with(ctx: egui::Context, connect: udisks::Connect) -> Self {
        let mut storage = Self::default();
        storage.client = Some(udisks::Client::spawn(ctx, storage.sender.clone(), connect));
        storage
    }

    pub fn volumes(&self) -> &[Volume] {
        &self.volumes
    }

    pub fn is_mounting(&self, id: &str) -> bool {
        self.mounting.contains_key(id)
    }

    pub fn is_releasing(&self, id: &str) -> bool {
        self.releasing.contains_key(id)
    }

    pub fn release(&mut self, id: &str) -> bool {
        if self.releasing.contains_key(id) {
            return true;
        }
        let Some(volume) = self.volumes.iter().find(|volume| volume.id == id) else {
            return false;
        };
        let label = volume.label.clone();
        let started = match &self.client {
            Some(client) => client.release(id.to_owned()).is_some(),
            #[cfg(test)]
            None => self
                .recording
                .as_ref()
                .is_some_and(|recording| recording.release(id.to_owned()).is_some()),
            #[cfg(not(test))]
            None => false,
        };
        if started {
            self.releasing.insert(id.to_owned(), label);
        }
        started
    }

    pub fn mount(&mut self, id: String) -> Option<MountRequest> {
        if let Some(request) = self.mounting.get(&id) {
            return Some(request.clone());
        }
        if !self.volumes.iter().any(|volume| volume.id == id) {
            return None;
        }
        self.next_token = self.next_token.checked_add(1)?;
        let request = MountRequest {
            id,
            token: self.next_token,
        };
        if let Some(client) = &self.client {
            client.mount(request.clone())?;
        } else {
            #[cfg(test)]
            if let Some(recording) = &self.recording {
                recording.request(request.clone())?;
            } else {
                return None;
            }
            #[cfg(not(test))]
            return None;
        }
        self.mounting.insert(request.id.clone(), request.clone());
        Some(request)
    }

    pub fn poll(&mut self) -> Option<Update> {
        if let Some(update) = self.updates.pop_front() {
            return Some(update);
        }
        while let Ok(event) = self.events.try_recv() {
            match event {
                Event::Unavailable(problem) => self.updates.push_back(Update {
                    problem: Some(problem),
                    ..Update::default()
                }),
                Event::Changed(volumes) => self.changed(volumes),
                Event::Released(id, result) => {
                    if let Some(label) = self.releasing.remove(&id) {
                        self.updates.push_back(Update {
                            released: Some((label, result)),
                            ..Update::default()
                        });
                    }
                }
                Event::Mounted(request, result) => {
                    if self.mounting.get(&request.id) == Some(&request) {
                        let current = self
                            .volumes
                            .iter()
                            .find(|volume| volume.id == request.id)
                            .and_then(|volume| volume.mount.clone());
                        let result = if let Some(path) = current {
                            Ok(path)
                        } else {
                            Err(result.err().unwrap_or_else(|| {
                                "The drive did not provide an accessible mount path".into()
                            }))
                        };
                        self.finish(request, result);
                    }
                }
            }
            if let Some(update) = self.updates.pop_front() {
                return Some(update);
            }
        }
        None
    }

    fn changed(&mut self, volumes: Vec<Volume>) {
        if volumes == self.volumes {
            return;
        }
        let removed = self
            .volumes
            .iter()
            .filter(|old| {
                !volumes
                    .iter()
                    .any(|new| new.id == old.id && new.mount == old.mount)
            })
            .filter_map(|old| old.mount.clone())
            .collect();
        self.mounting
            .retain(|id, _| volumes.iter().any(|volume| &volume.id == id));
        self.volumes = volumes;
        self.updates.push_back(Update {
            removed,
            ..Update::default()
        });
        let ready: Vec<_> = self
            .volumes
            .iter()
            .filter_map(|volume| {
                Some((
                    self.mounting.get(&volume.id)?.clone(),
                    volume.mount.clone()?,
                ))
            })
            .collect();
        for (request, path) in ready {
            self.finish(request, Ok(path));
        }
    }

    fn finish(&mut self, request: MountRequest, result: Result<PathBuf, String>) {
        self.mounting.remove(&request.id);
        self.updates.push_back(Update {
            completed: Some((request, result)),
            ..Update::default()
        });
    }
}

mod udisks;

#[cfg(test)]
mod recording;
#[cfg(test)]
mod tests;
