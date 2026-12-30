use super::*;

#[test]
fn settings_and_its_updates_file_carry_a_dot_when_a_release_is_out() {
    let mut pad = Pad::new(folders);
    assert!((0..pad.app().sidebar_rows()).all(|row| !pad.app().sidebar_dot(row)));
    pad.harness.state_mut().update = newer("9.9.9");
    pad.settle();
    let dotted: Vec<usize> = (0..pad.app().sidebar_rows())
        .filter(|&row| pad.app().sidebar_dot(row))
        .collect();
    assert_eq!(dotted, [0]);
    pad.go_to_sidebar_row(0);
    assert!(pad.app().highlighted().1.contains("9.9.9 is out"));
    pad.press(A);
    assert!(matches!(
        pad.app().browser.view(),
        View::Settings(Page::Main)
    ));
    pad.go_to_action(Action::Updates);
    assert!(pad.harness.query_by_label("Updates").is_some());
    assert!(pad.app().action_dot(Action::Updates));
    assert_eq!(pad.app().highlighted().0, "Filepad 9.9.9 is out");
    pad.press(A);
    let Some(EmbeddedApp::Updater(updater)) = pad.app().app() else {
        panic!("Updates didn't open the updater");
    };
    assert_eq!(updater.title(), "Updates · Filepad 9.9.9");
    assert!(updater.target.is_none());
    assert_eq!(updater.controls(), [Control::SkipVersion, Control::Close]);
    pad.press(B);
    assert!(pad.app().app().is_none());
}

fn newer(version: &str) -> crate::update::Update {
    crate::update::Update::with(crate::update::Checked::Newer(crate::update::Release {
        version: version.to_owned(),
        ..crate::update::Release::default()
    }))
}

#[test]
fn skip_this_version_hides_the_dot_until_a_newer_release() {
    let mut pad = Pad::new(folders);
    pad.harness.state_mut().update = newer("9.9.9");
    pad.go_to_sidebar_row(0);
    pad.press(A);
    pad.go_to_action(Action::Updates);
    pad.press(A);
    pad.press(A);
    assert_eq!(pad.app().settings.ignore_until(), Some("9.9.9"));
    assert!(!pad.app().update_dot());
    let Some(EmbeddedApp::Updater(updater)) = pad.app().app() else {
        panic!("the updater closed");
    };
    assert_eq!(updater.controls(), [Control::Unskip, Control::Close]);
    pad.press(B);
    assert!(!pad.app().action_dot(Action::Updates));
    assert!(pad.app().highlighted().1.contains("You skipped 9.9.9"));

    pad.harness.state_mut().update = newer("9.9.10");
    pad.settle();
    assert!(pad.app().action_dot(Action::Updates));
    pad.harness.state_mut().update = newer("9.9.9");
    pad.settle();
    pad.press(A);
    pad.press(A);
    assert_eq!(pad.app().settings.ignore_until(), None);
    assert!(pad.app().update_dot());
}

#[test]
fn an_installed_update_offers_a_restart_and_keeps_the_dot() {
    let mut pad = Pad::new(folders);
    let (inhibit, held) = crate::platform::inhibit::Inhibitor::recording();
    pad.harness.state_mut().inhibit = Some(inhibit);
    pad.harness.state_mut().update =
        crate::update::Update::with(crate::update::Checked::Newer(crate::update::Release {
            version: "9.9.9".to_owned(),
            highlights: vec!["Faster".to_owned()],
            ..crate::update::Release::default()
        }));
    pad.harness
        .state_mut()
        .settings
        .set_ignore_until(Some("9.9.9".to_owned()))
        .unwrap();
    pad.go_to_sidebar_row(0);
    pad.press(A);
    pad.go_to_action(Action::Updates);
    pad.press(A);
    let ctx = pad.harness.ctx.clone();
    let Some(EmbeddedApp::Updater(updater)) = pad.harness.state_mut().app_mut() else {
        panic!("Updates didn't open the updater");
    };
    updater.phase = Phase::Updating {
        job: Job::spawn(
            "test-update",
            wake(&ctx),
            |_, _| Ok(()),
            || Err(crate::update::install::Error::Crashed),
        ),
        bytes: (0, 0),
        stopping: false,
    };
    std::thread::sleep(Duration::from_millis(200));
    pad.until("the update to finish", |app| {
        matches!(app.app(), Some(EmbeddedApp::Updater(u)) if matches!(u.phase, Phase::Installed))
    });
    assert_eq!(held.try_iter().collect::<Vec<_>>(), [false; 0]);
    assert_eq!(pad.app().settings.ignore_until(), None);
    let Some(EmbeddedApp::Updater(updater)) = pad.app().app() else {
        panic!("the updater closed");
    };
    assert_eq!(updater.controls(), [Control::Restart, Control::Later]);
    pad.press(B);
    assert!(pad.app().update_dot());
    assert!(
        pad.app()
            .settings_update_detail()
            .unwrap()
            .contains("9.9.9 is installed")
    );
    pad.press(A);
    let Some(EmbeddedApp::Updater(updater)) = pad.app().app() else {
        panic!("Updates didn't reopen the updater");
    };
    assert!(matches!(updater.phase, Phase::Installed));
    assert_eq!(updater.release.highlights, ["Faster"]);
}

#[test]
fn updates_says_whether_it_checked_when_nothing_newer_is_shown() {
    use crate::update::{Checked, Update};
    for (update, said) in [
        (Update::default(), "Still checking for a newer release"),
        (Update::with(Checked::Latest), "This is the latest version"),
        (
            Update::with(Checked::Failed),
            "Couldn't check for a newer release",
        ),
    ] {
        let mut pad = Pad::new(folders);
        pad.harness.state_mut().update = update;
        pad.go_to_sidebar_row(0);
        assert!(!pad.app().sidebar_dot(pad.app().sidebar_sel));
        pad.press(A);
        pad.go_to_action(Action::Updates);
        assert!(!pad.app().action_dot(Action::Updates));
        assert!(pad.app().highlighted().1.ends_with(said), "{said}");
        pad.press(A);
        let notice = pad.notice().unwrap_or_default();
        assert!(notice.starts_with(said), "{notice}");
        assert!(
            notice.contains("github.com/ryanhossain9797/filepad/releases"),
            "{notice}"
        );
    }
}

#[rstest]
#[case::installed(true)]
#[case::failed(false)]
fn a_press_in_the_frame_an_update_ends_goes_to_cancel_not_what_replaces_it(
    #[case] installs: bool,
    #[values(false, true)] same_time: bool,
) {
    let mut pad = Pad::new(folders);
    pad.harness.state_mut().update =
        crate::update::Update::with(crate::update::Checked::Newer(crate::update::Release {
            version: "9.9.9".to_owned(),
            ..crate::update::Release::default()
        }));
    pad.go_to_sidebar_row(0);
    pad.press(A);
    pad.go_to_action(Action::Updates);
    pad.press(A);
    let (release, gate) = mpsc::channel::<()>();
    let gate = std::sync::Mutex::new(gate);
    let delivered = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let (seen, ctx) = (std::sync::Arc::clone(&delivered), pad.harness.ctx.clone());
    let Some(EmbeddedApp::Updater(updater)) = pad.harness.state_mut().app_mut() else {
        panic!("Updates didn't open the updater");
    };
    updater.phase = Phase::Updating {
        job: Job::spawn(
            "test-update",
            std::sync::Arc::new(move || {
                seen.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                ctx.request_repaint();
            }),
            move |_, _| {
                gate.lock().unwrap().recv().unwrap();
                if installs {
                    Ok(())
                } else {
                    Err(crate::update::install::Error::Crashed)
                }
            },
            || Err(crate::update::install::Error::Crashed),
        ),
        bytes: (0, 0),
        stopping: false,
    };
    pad.harness.run_steps(2);
    release.send(()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while delivered.load(std::sync::atomic::Ordering::SeqCst) == 0 {
        assert!(Instant::now() < deadline, "the update never finished");
        std::thread::sleep(Duration::from_millis(5));
    }
    if same_time {
        same_input_time(&mut pad);
    }
    send(&mut pad, A, true);
    send(&mut pad, A, false);
    let Some(EmbeddedApp::Updater(updater)) = pad.app().app() else {
        panic!("the updater closed");
    };
    assert_eq!(matches!(updater.phase, Phase::Installed), installs);
    assert_eq!(matches!(updater.phase, Phase::Failed(_)), !installs);
    assert_eq!(pad.notice(), None);
    assert_eq!(pad.app().settings.ignore_until(), None);
}

#[test]
fn an_update_ending_after_the_frame_was_drawn_asks_for_another() {
    let mut pad = Pad::new(folders);
    pad.harness.state_mut().update =
        crate::update::Update::with(crate::update::Checked::Newer(crate::update::Release {
            version: "9.9.9".to_owned(),
            ..crate::update::Release::default()
        }));
    pad.go_to_sidebar_row(0);
    pad.press(A);
    pad.go_to_action(Action::Updates);
    pad.press(A);
    let (release, gate) = mpsc::channel::<()>();
    let gate = std::sync::Mutex::new(gate);
    let delivered = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let seen = std::sync::Arc::clone(&delivered);
    let Some(EmbeddedApp::Updater(updater)) = pad.harness.state_mut().app_mut() else {
        panic!("Updates didn't open the updater");
    };
    updater.phase = Phase::Updating {
        job: Job::spawn(
            "test-update",
            std::sync::Arc::new(move || {
                seen.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }),
            move |_, _| {
                gate.lock().unwrap().recv().unwrap();
                Ok(())
            },
            || Err(crate::update::install::Error::Crashed),
        ),
        bytes: (0, 0),
        stopping: false,
    };
    pad.harness.run_steps(3);
    release.send(()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while delivered.load(std::sync::atomic::Ordering::SeqCst) == 0 {
        assert!(Instant::now() < deadline, "the update never finished");
        std::thread::sleep(Duration::from_millis(5));
    }
    pad.harness.step();
    assert!(matches!(
        pad.app().app(),
        Some(EmbeddedApp::Updater(updater)) if matches!(updater.phase, Phase::Installed)
    ));
    assert_eq!(
        pad.harness.output().viewport_output[&egui::ViewportId::ROOT].repaint_delay,
        Duration::ZERO,
        "the end landed after the frame was drawn and asked for no other"
    );
}
