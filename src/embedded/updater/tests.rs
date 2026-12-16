use std::path::PathBuf;

use super::{Control, Outcome, Phase, Updater, amount, progress};
use crate::update::Release;

fn updater(target: Option<&str>, skipped: bool, phase: Phase) -> Updater {
    Updater {
        release: Release {
            version: "9.9.9".to_owned(),
            highlights: vec!["Faster".to_owned()],
            ..Release::default()
        },
        target: target.map(PathBuf::from),
        skipped,
        phase,
    }
}

const APP: Option<&str> = Some("/apps/Filepad.AppImage");

#[test]
fn controls_follow_what_can_be_done() {
    assert_eq!(
        updater(APP, false, Phase::Offer).controls(),
        [Control::Update, Control::SkipVersion, Control::Close]
    );
    assert_eq!(
        updater(APP, true, Phase::Offer).controls(),
        [Control::Update, Control::Unskip, Control::Close]
    );
    assert_eq!(
        updater(None, false, Phase::Offer).controls(),
        [Control::SkipVersion, Control::Close]
    );
    assert_eq!(
        updater(APP, false, Phase::Failed("no".to_owned())).controls(),
        [Control::Update, Control::SkipVersion, Control::Close]
    );
    assert_eq!(
        updater(APP, true, Phase::Failed("no".to_owned())).controls(),
        [Control::Update, Control::Unskip, Control::Close]
    );
    assert_eq!(
        updater(APP, false, Phase::Installed).controls(),
        [Control::Restart, Control::Later]
    );
}

#[test]
fn it_says_what_update_replaces_or_where_to_download() {
    let (headline, _, notes) = updater(APP, true, Phase::Offer).lines();
    assert_eq!(headline, "Filepad 9.9.9 is out");
    assert!(notes[0].contains("replaces Filepad.AppImage"), "{notes:?}");
    assert!(notes[1].contains("skipped"), "{notes:?}");
    let (_, _, notes) = updater(None, false, Phase::Offer).lines();
    assert!(
        notes[0].contains("github.com/ryanhossain9797/filepad/releases"),
        "{notes:?}"
    );
    let (_, _, notes) = updater(APP, false, Phase::Failed("no network".to_owned())).lines();
    assert_eq!(notes[0], "Couldn't update: no network");
    let (headline, _, _) = updater(None, false, Phase::Installed).lines();
    assert_eq!(headline, "Filepad 9.9.9 is installed");
}

#[test]
fn progress_reads_in_sizes_then_checking() {
    assert_eq!(progress((0, 0)), "Starting…");
    assert_eq!(progress((1 << 20, 28 << 20)), "Downloading…");
    assert_eq!(progress((28 << 20, 28 << 20)), "Checking the download…");
}

#[test]
fn the_ring_shows_the_amount_once_the_size_is_known() {
    assert_eq!(amount((0, 0)), None);
    assert!(amount((1 << 20, 28 << 20)).is_some_and(|text| text.contains(" of ")));
}

#[test]
fn a_real_failure_reads_once() {
    let ctx = egui::Context::default();
    let mut updater = updater(APP, false, Phase::Offer);
    updater.start(&ctx);
    updater.cancel();
    let started = std::time::Instant::now();
    while updater.updating() {
        assert!(
            started.elapsed() < std::time::Duration::from_secs(10),
            "the update never finished"
        );
        updater.poll();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let Phase::Failed(why) = &updater.phase else {
        panic!("a release without an AppImage didn't fail");
    };
    assert_eq!(why, "this release has no AppImage for this computer");
    let (_, _, notes) = updater.lines();
    assert_eq!(
        notes[0],
        "Couldn't update: this release has no AppImage for this computer"
    );
}

#[test]
fn back_cancels_a_running_update_and_otherwise_closes() {
    let ctx = egui::Context::default();
    assert_eq!(updater(APP, false, Phase::Offer).back(), Outcome::Close);
    assert_eq!(updater(APP, false, Phase::Installed).back(), Outcome::Close);
    let mut updating = updater(APP, false, Phase::Offer);
    assert_eq!(updating.run(Control::Update, &ctx), Outcome::Focus);
    assert!(updating.updating());
    assert_eq!(updating.back(), Outcome::Stay);
    assert!(matches!(
        updating.phase,
        Phase::Updating { stopping: true, .. }
    ));
}

#[test]
fn the_controls_skip_restart_or_close() {
    let ctx = egui::Context::default();
    let mut updater = updater(APP, false, Phase::Offer);
    assert_eq!(
        updater.run(Control::SkipVersion, &ctx),
        Outcome::Skip(Some("9.9.9".into()))
    );
    assert!(updater.skipped);
    assert_eq!(updater.run(Control::Unskip, &ctx), Outcome::Skip(None));
    assert!(!updater.skipped);
    assert_eq!(updater.run(Control::Close, &ctx), Outcome::Close);
    assert_eq!(updater.run(Control::Later, &ctx), Outcome::Close);
    assert_eq!(updater.run(Control::Restart, &ctx), Outcome::Restart);
}
