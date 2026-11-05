use std::fs;
use std::path::{Path, PathBuf};

use egui::Ui;

use super::view::SidebarRow;
use super::{Filepad, Overlay, Screen};
use crate::platform::storage::Volume;
use crate::ui::popup::{DrivePopup, Outcome};

impl Filepad {
    pub(super) fn open_volume(&mut self, index: usize) {
        let volume = &self.storage.volumes()[index];
        if self.storage.is_releasing(&volume.id) {
            self.show_info(format!("Removing {}…", volume.label));
            return;
        }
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

    pub(super) fn current_volume(&self) -> Option<&Volume> {
        self.storage.volumes().iter().find(|volume| {
            volume.mount.as_ref().is_some_and(|mount| {
                self.cwd.starts_with(mount) || self.resolved_cwd.starts_with(mount)
            })
        })
    }

    pub(super) fn here_volume(&self) -> Option<&Volume> {
        let id = self.drive_here.as_ref()?;
        self.storage
            .volumes()
            .iter()
            .find(|volume| &volume.id == id && volume.mount.is_some())
    }

    fn drive_mates<'a>(&'a self, volume: &'a Volume) -> impl Iterator<Item = &'a Volume> {
        self.storage
            .volumes()
            .iter()
            .filter(move |other| other.drive == volume.drive && other.id != volume.id)
    }

    pub(super) fn open_drive_popup(&mut self, row: usize) {
        if let SidebarRow::Volume(index) = self.sidebar_row(row) {
            let id = self.storage.volumes()[index].id.clone();
            self.show_overlay(Overlay::Drive(DrivePopup::new(id)));
        }
    }

    pub(super) fn drive_popup(&mut self, ui: &Ui) {
        let Screen::Browser(Overlay::Drive(popup)) = &self.screen else {
            return;
        };
        let Some(volume) = self.storage.volumes().iter().find(|v| v.id == popup.id) else {
            self.close_overlay();
            return;
        };
        let label = volume.label.clone();
        let detail = self.drive_detail(volume);
        let Screen::Browser(Overlay::Drive(popup)) = &mut self.screen else {
            return;
        };
        let outcome = popup.show(ui.ctx(), &label, &detail);
        self.on_drive_popup(outcome);
    }

    fn drive_detail(&self, volume: &Volume) -> String {
        if self.storage.is_releasing(&volume.id) {
            return "Removing safely…".to_owned();
        }
        let place = volume.mount.as_ref().map_or_else(
            || "Not mounted".to_owned(),
            |path| path.display().to_string(),
        );
        let mates: Vec<&str> = self
            .drive_mates(volume)
            .map(|mate| mate.label.as_str())
            .collect();
        if mates.is_empty() {
            place
        } else {
            format!("{place} · also removes {}", mates.join(", "))
        }
    }

    pub(super) fn on_drive_popup(&mut self, outcome: Outcome<()>) {
        match outcome {
            Outcome::Stay => {}
            Outcome::Close => self.close_overlay(),
            Outcome::Run(()) => {
                if let Overlay::Drive(popup) = self.take_overlay() {
                    self.remove_safely(&popup.id);
                }
            }
        }
    }

    pub(super) fn remove_safely(&mut self, id: &str) {
        let Some(volume) = self.storage.volumes().iter().find(|v| v.id == id).cloned() else {
            return;
        };
        let label = &volume.label;
        if self.storage.is_releasing(id) {
            self.show_info(format!("Already removing {label}…"));
            return;
        }
        let mounting = std::iter::once(&volume)
            .chain(self.drive_mates(&volume))
            .find(|v| self.storage.is_mounting(&v.id))
            .map(|v| (v.id == volume.id, v.label.clone()));
        if let Some((same, mounting)) = mounting {
            let target = if same { "it" } else { label };
            self.show_error(format!(
                "Wait for {mounting} to finish mounting before removing {target}"
            ));
            return;
        }
        if self.jobs.is_busy() {
            self.show_error(format!(
                "Wait for the current job to finish before removing {label}"
            ));
            return;
        }
        let mounts: Vec<PathBuf> = std::iter::once(&volume)
            .chain(self.drive_mates(&volume))
            .filter_map(|v| v.mount.clone())
            .collect();
        let on_drive = |path: &Path| {
            let resolved = fs::canonicalize(path).ok();
            mounts.iter().any(|mount| {
                path.starts_with(mount) || resolved.as_ref().is_some_and(|r| r.starts_with(mount))
            })
        };
        if self.terminal.cwd().is_some_and(|dir| on_drive(&dir)) {
            self.show_error(format!(
                "The terminal is in {label}: change its folder or exit it first"
            ));
            return;
        }
        if !self.storage.release(id) {
            self.show_error("The disk service is unavailable");
            return;
        }
        if self
            .staged
            .as_ref()
            .is_some_and(|staged| on_drive(&staged.from_dir))
        {
            self.unstage();
        }
        if self
            .current_volume()
            .is_some_and(|current| current.drive == volume.drive)
        {
            self.open(self.places[1].path.clone(), None);
        }
        self.show_info(format!("Removing {label} safely…"));
    }

    pub(super) fn poll_storage(&mut self) {
        let mut changed = false;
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
            changed = true;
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
            if update.removed.iter().any(|path| match &self.listing {
                Some(listing) if listing.keep.is_none() => listing.dir.starts_with(path),
                _ => self.cwd.starts_with(path) || self.resolved_cwd.starts_with(path),
            }) {
                let pending = self.volume_open.take();
                self.open(self.places[1].path.clone(), None);
                self.volume_open = pending;
                self.show_error("The drive was removed or unmounted; returned to Home");
            }
            if let Some((label, result)) = update.released {
                match result {
                    Ok(()) => self.show_info(format!("{label} can be removed now")),
                    Err(why) => self.show_error(format!("Couldn't remove {label} safely: {why}")),
                }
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
        if changed && self.trash.is_some() {
            self.reload();
        }
    }
}
