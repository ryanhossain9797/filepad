use std::path::PathBuf;

use super::Updater;
use crate::embedded::Control;
use crate::update::Release;

fn updater(target: Option<&str>, skipped: bool, installed: bool) -> Updater {
    Updater {
        release: Release {
            version: "9.9.9".to_owned(),
            ..Release::default()
        },
        target: target.map(PathBuf::from),
        skipped,
        installed,
    }
}

#[test]
fn controls_follow_what_can_be_done() {
    let app = Some("/apps/Filepad.AppImage");
    assert_eq!(
        updater(app, false, false).controls(),
        [Control::Update, Control::SkipVersion, Control::Close]
    );
    assert_eq!(
        updater(app, true, false).controls(),
        [Control::Update, Control::Unskip, Control::Close]
    );
    assert_eq!(
        updater(None, false, false).controls(),
        [Control::SkipVersion, Control::Close]
    );
    assert_eq!(
        updater(app, false, true).controls(),
        [Control::Restart, Control::Later]
    );
}

#[test]
fn it_says_what_update_replaces_or_where_to_download() {
    let (headline, _, notes) = updater(Some("/apps/Filepad.AppImage"), true, false).lines();
    assert_eq!(headline, "Filepad 9.9.9 is out");
    assert!(notes[0].contains("replaces Filepad.AppImage"), "{notes:?}");
    assert!(notes[1].contains("skipped"), "{notes:?}");
    let (_, _, notes) = updater(None, false, false).lines();
    assert!(
        notes[0].contains("github.com/ryanhossain9797/filepad/releases"),
        "{notes:?}"
    );
    let (headline, _, _) = updater(None, false, true).lines();
    assert_eq!(headline, "Filepad 9.9.9 is installed");
}
