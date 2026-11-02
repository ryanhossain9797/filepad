use super::Filepad;
use super::view::SidebarRow;

impl Filepad {
    pub(super) fn open_volume(&mut self, index: usize) {
        let volume = &self.storage.volumes()[index];
        if let Some(path) = &volume.mount {
            self.open(path.clone(), None);
            return;
        }
        self.volume_open = self.storage.mount(volume.id.clone());
        if self.volume_open.is_some() {
            self.notice = None;
        } else {
            self.show_error("The disk service is unavailable");
        }
    }

    pub(super) fn poll_storage(&mut self) {
        loop {
            let selected = self.sidebar_row(self.sidebar_sel);
            let selected_id = if let SidebarRow::Volume(index) = selected {
                Some(self.storage.volumes()[index].id.clone())
            } else {
                None
            };
            let Some(update) = self.storage.poll() else {
                break;
            };
            let volumes = self.storage.volumes();
            let footer = self.places.len() + volumes.len();
            self.sidebar_sel = match selected {
                SidebarRow::Place(index) => index,
                SidebarRow::Volume(index) => {
                    self.places.len()
                        + volumes
                            .iter()
                            .position(|v| Some(&v.id) == selected_id.as_ref())
                            .unwrap_or(index.min(volumes.len()))
                }
                SidebarRow::Select => footer,
                SidebarRow::Hidden => footer + 1,
                SidebarRow::Zoom => footer + 2,
                SidebarRow::Exit => footer + 3,
            };
            if self
                .volume_open
                .as_ref()
                .is_some_and(|request| !volumes.iter().any(|volume| volume.id == request.id))
            {
                self.volume_open = None;
            }
            if update.removed.iter().any(|path| {
                self.cwd.starts_with(path)
                    || self.resolved_cwd.starts_with(path)
                    || self
                        .listing
                        .as_ref()
                        .is_some_and(|listing| listing.dir.starts_with(path))
            }) {
                let pending = self.volume_open.take();
                self.open(self.places[1].path.clone(), None);
                self.volume_open = pending;
                self.show_error("The drive was removed or unmounted; returned to Home");
            }
            if let Some(problem) = update.problem {
                self.show_error(problem);
            }
            if let Some((request, result)) = update.completed
                && self.volume_open.as_ref() == Some(&request)
            {
                self.volume_open = None;
                match result {
                    Ok(path) => {
                        self.notice = None;
                        self.open(path, None);
                    }
                    Err(why) => self.show_error(format!("Couldn't mount drive: {why}")),
                }
            }
        }
    }
}
