use egui::{Context, ViewportCommand};

use super::Filepad;
use crate::embedded::EmbeddedApp;
use crate::embedded::updater::{Outcome, Phase, Updater};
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
        let (release, skipped, phase) = match self.offer() {
            Offer::Installed(version) => (
                Release {
                    version: version.to_owned(),
                    ..Release::default()
                },
                false,
                Phase::Installed,
            ),
            Offer::Newer(release) => (release.clone(), false, Phase::Offer),
            Offer::Skipped(release) => (release.clone(), true, Phase::Offer),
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
            phase,
        }));
    }

    pub(super) fn start_update(&mut self) {
        let ctx = self.egui_ctx.clone();
        if let Some(EmbeddedApp::Updater(updater)) = self.app_mut() {
            updater.start(&ctx);
        }
        if let Some(session) = self.session_mut() {
            session.control = 0;
        }
    }

    pub(super) fn poll_updater(&mut self) {
        let Some(session) = self.session_mut() else {
            return;
        };
        let EmbeddedApp::Updater(updater) = &mut session.app else {
            return;
        };
        let outcome = updater.poll();
        let version = updater.release.version.clone();
        session.control = session
            .control
            .min(updater.controls().len().saturating_sub(1));
        if let Some(Outcome::Installed) = outcome {
            self.finish_update(version);
        }
    }

    pub(super) fn finish_update(&mut self, version: String) {
        if self.settings.ignore_until.is_some()
            && let Err(why) = self.settings.set_ignore_until(None)
        {
            self.show_error(why);
        }
        self.installed = Some(version);
        if let Some(session) = self.session_mut() {
            session.control = 0;
        }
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
