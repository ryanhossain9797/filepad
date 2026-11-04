use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver, Sender};

use super::{Event, MountRequest, Storage, Volume};

pub(super) struct Recording {
    requests: Sender<MountRequest>,
    releases: Sender<String>,
    recorder: Recorder,
}

impl Recording {
    pub(super) fn request(&self, request: MountRequest) -> Option<()> {
        self.requests.send(request).ok()
    }

    pub(super) fn release(&self, id: String) -> Option<()> {
        self.releases.send(id).ok()
    }
}

pub(crate) struct Recorder {
    sender: Sender<Event>,
    volumes: Rc<RefCell<Vec<Volume>>>,
}

impl Recorder {
    pub(crate) fn send(&self, event: Event) -> Result<(), mpsc::SendError<Event>> {
        match &event {
            Event::Changed(volumes) => {
                self.volumes.replace(volumes.clone());
            }
            Event::Mounted(request, Ok(path)) => {
                let mut volumes = self.volumes.borrow_mut();
                if let Some(volume) = volumes.iter_mut().find(|v| v.id == request.id) {
                    volume.mount = Some(path.clone());
                    self.sender.send(Event::Changed(volumes.clone()))?;
                }
            }
            Event::Mounted(_, Err(_)) | Event::Released(..) | Event::Unavailable(_) => {}
        }
        self.sender.send(event)
    }
}

impl Storage {
    pub(crate) fn inject(&self, event: Event) {
        if let Some(recording) = &self.recording {
            recording.recorder.send(event).unwrap();
        } else {
            self.sender.send(event).unwrap();
        }
    }

    pub(crate) fn recording() -> (Self, Receiver<MountRequest>, Recorder) {
        let (storage, requests, _, recorder) = Self::recording_releases();
        (storage, requests, recorder)
    }

    pub(crate) fn recording_releases() -> (Self, Receiver<MountRequest>, Receiver<String>, Recorder)
    {
        let mut storage = Self::default();
        let (releases, released) = mpsc::channel();
        let (requests, receiver) = mpsc::channel();
        let volumes = Rc::new(RefCell::new(Vec::new()));
        storage.recording = Some(Recording {
            requests,
            releases,
            recorder: Recorder {
                sender: storage.sender.clone(),
                volumes: volumes.clone(),
            },
        });
        let recorder = Recorder {
            sender: storage.sender.clone(),
            volumes,
        };
        (storage, receiver, released, recorder)
    }
}
