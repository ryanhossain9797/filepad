use egui::{Context, ViewportCommand};

use super::Filepad;
use crate::embedded::EmbeddedApp;
use crate::embedded::updater::Updater;
use crate::files::operation::Operation;
use crate::update::{self, Checked, OWN, RELEASES, Release};

pub(super) enum Offer<'a> {
    Installed(&'a str),
    Newer(&'a Release),
    Skipped(&'a Release),
    Nothing,
}

impl Filepad {
    pub(super) fn offer(&self) -> Offer<'_> {
        if let Some(version) = &self.installed {
            return Offer::Installed(version);
        }
        match self.update.available() {
            Some(release)
                if update::skipped(&release.version, self.settings.ignore_until.as_deref()) =>
            {
                Offer::Skipped(release)
            }
            Some(release) => Offer::Newer(release),
            None => Offer::Nothing,
        }
    }

    pub(super) fn update_dot(&self) -> bool {
        matches!(self.offer(), Offer::Installed(_) | Offer::Newer(_))
    }

    pub(super) fn settings_update_detail(&self) -> Option<String> {
        match self.offer() {
            Offer::Installed(version) => Some(format!(
                "Filepad {version} is installed. Restart it from Updates in here"
            )),
            Offer::Newer(release) => Some(format!(
                "Filepad {} is out. Updates is in here",
                release.version
            )),
            Offer::Skipped(_) | Offer::Nothing => None,
        }
    }

    pub(super) fn updates_text(&self) -> (String, String, String) {
        let status = match (self.offer(), self.update.checked()) {
            (Offer::Installed(version), _) => {
                return (
                    format!("Filepad {version} is installed"),
                    "A restarts Filepad to use it".to_owned(),
                    String::new(),
                );
            }
            (Offer::Newer(release), _) => {
                return (
                    format!("Filepad {} is out", release.version),
                    format!("You have {OWN}. A opens the updater"),
                    String::new(),
                );
            }
            (Offer::Skipped(release), _) => {
                return (
                    "Updates".to_owned(),
                    format!(
                        "Filepad {OWN}. You skipped {}. A opens the updater",
                        release.version
                    ),
                    String::new(),
                );
            }
            (Offer::Nothing, None) => "Still checking for a newer release",
            (Offer::Nothing, Some(Checked::Latest)) => "This is the latest version",
            (Offer::Nothing, Some(Checked::Failed | Checked::Newer(_))) => {
                "Couldn't check for a newer release"
            }
        };
        (
            "Updates".to_owned(),
            format!("Filepad {OWN}. {status}"),
            format!("{status}. Releases are at {RELEASES}"),
        )
    }

    pub(super) fn open_updates(&mut self) {
        let (release, skipped, installed) = match self.offer() {
            Offer::Installed(version) => (
                Release {
                    version: version.to_owned(),
                    ..Release::default()
                },
                false,
                true,
            ),
            Offer::Newer(release) => (release.clone(), false, false),
            Offer::Skipped(release) => (release.clone(), true, false),
            Offer::Nothing => {
                let (_, _, message) = self.updates_text();
                self.show_info(message);
                return;
            }
        };
        self.leave_select_mode();
        self.open_app(EmbeddedApp::Updater(Updater {
            release,
            target: update::running_appimage(),
            skipped,
            installed,
        }));
    }

    pub(super) fn start_update(&mut self) {
        let Some(EmbeddedApp::Updater(updater)) = self.app() else {
            return;
        };
        let Some(target) = updater.target.clone() else {
            return;
        };
        let release = updater.release.clone();
        self.close_app();
        self.installing = Some(release.version.clone());
        self.start(Operation::Update { release, target });
    }

    pub(super) fn finish_update(&mut self, version: String) {
        if self.settings.ignore_until.is_some()
            && let Err(why) = self.settings.set_ignore_until(None)
        {
            self.show_error(why);
        }
        self.installed = Some(version);
        self.open_updates();
    }

    pub(super) fn set_skip(&mut self, skip: bool) {
        let Some(EmbeddedApp::Updater(updater)) = self.app_mut() else {
            return;
        };
        updater.skipped = skip;
        let version = skip.then(|| updater.release.version.clone());
        if let Some(session) = self.session_mut() {
            session.control = 0;
        }
        if let Err(why) = self.settings.set_ignore_until(version) {
            self.show_error(why);
        }
    }

    pub(super) fn restart(&mut self, ctx: &Context) {
        let Some(target) = update::running_appimage() else {
            self.show_error("Filepad isn't running from an AppImage, so start it again yourself");
            return;
        };
        match update::install::restart(&target) {
            Ok(()) => ctx.send_viewport_cmd(ViewportCommand::Close),
            Err(why) => self.show_error(format!("Couldn't start the new version: {why}")),
        }
    }
}
