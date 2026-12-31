use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::editor::Editor;
use super::mover::{Mover, Phase};
use super::updater::{self, Updater};
use super::{EmbeddedApp, NameApp, Quit};
use crate::files::operation::Operation;
use crate::ui::keyboard::Meta;
use crate::update::Release;

fn mover(phase: Phase) -> EmbeddedApp {
    let mut mover = Mover::start(
        Operation::Delete(Vec::new()),
        &egui::Context::default(),
        std::sync::Arc::new(|| {}),
    );
    mover.phase = phase;
    EmbeddedApp::Mover(mover)
}

fn updater(phase: updater::Phase) -> EmbeddedApp {
    EmbeddedApp::Updater(Updater {
        release: Release::default(),
        target: None,
        skipped: false,
        phase,
    })
}

fn asking() -> Phase {
    Phase::Asking(NameApp::password(PathBuf::from("/a/secret.zip"), false))
}

#[test]
fn only_apps_that_take_text_get_the_keyboard() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("notes.txt");
    fs::write(&path, "text").unwrap();
    let ctx = egui::Context::default();
    let mut editor = Editor::open_with(
        &path,
        "notes.txt".into(),
        &ctx,
        std::sync::Arc::new(crate::embedded::editor::Files),
        crate::embedded::wake(&ctx),
    );
    assert!(!editor.typing());
    let deadline = Instant::now() + Duration::from_secs(10);
    while editor.busy() {
        assert!(Instant::now() < deadline, "the editor never opened");
        editor.poll();
        std::thread::sleep(Duration::from_millis(5));
    }
    let editor = EmbeddedApp::Editor(editor);
    assert!(editor.typing());
    assert!(EmbeddedApp::Terminal.typing());
    assert!(EmbeddedApp::Name(NameApp::create(tmp.path().to_owned(), true)).typing());
    assert!(mover(asking()).typing());
    assert!(!mover(Phase::Running).typing());
    assert!(!updater(updater::Phase::Offer).typing());
    assert_eq!(EmbeddedApp::Terminal.keys(), Meta::TERMINAL);
    assert_eq!(mover(asking()).keys(), Meta::PASSWORD);
    assert_eq!(editor.keys(), Meta::TEXT);
}

#[test]
fn the_name_field_is_the_name_app_or_the_password_being_asked() {
    let tmp = tempfile::tempdir().unwrap();
    assert!(EmbeddedApp::Name(NameApp::create(tmp.path().to_owned(), false)).has_name_field());
    assert!(mover(asking()).has_name_field());
    assert!(!mover(Phase::Confirming).has_name_field());
    assert!(!EmbeddedApp::Terminal.has_name_field());
}

#[test]
fn work_in_progress_refuses_a_quit_and_holds_off_suspend() {
    for phase in [Phase::Running, Phase::Confirming, asking(), Phase::Stopping] {
        let mut app = mover(phase);
        assert!(app.holds_suspend());
        assert!(matches!(app.quit(), Quit::Refused(_)));
    }
    let mut ended = mover(Phase::Ended("Couldn't copy".into()));
    assert!(!ended.holds_suspend());
    assert!(matches!(ended.quit(), Quit::Allowed));
    let mut offer = updater(updater::Phase::Offer);
    assert!(!offer.holds_suspend());
    assert!(matches!(offer.quit(), Quit::Allowed));
    if let EmbeddedApp::Updater(running) = &mut offer {
        running.target = Some(PathBuf::from("/apps/Filepad.AppImage"));
        running.start(&egui::Context::default());
    }
    assert!(offer.holds_suspend());
    assert!(matches!(offer.quit(), Quit::Allowed));
    assert!(matches!(EmbeddedApp::Terminal.quit(), Quit::Allowed));
}

#[test]
fn the_strip_draws_each_button_and_its_notice_in_their_own_ink() {
    use super::Button;
    use crate::ui::widgets::{Icon, Ink, ON_INK, WARN};
    let controls = [
        super::CANCEL,
        Button::new(Icon::Reveal, "Reload").warn(),
        Button::new(Icon::Save, "Overwrite").danger(),
    ];
    let mut harness = egui_kittest::Harness::builder()
        .with_size([1280.0, 800.0])
        .build_ui(|ui| {
            let strip = super::Strip {
                controls: &controls,
                selected: Some(2),
                hint: "",
                notice: Some(("changed elsewhere", Ink::Warn)),
            };
            super::frame(ui, "Edit", strip, None, |_| {});
        });
    harness.run();
    let visuals = harness.ctx.global_style().visuals.clone();
    let color = |wanted: &str| {
        harness
            .output()
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.job.text == wanted => {
                    Some(text.galley.job.sections[0].format.color)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("{wanted} wasn't drawn"))
    };
    assert_eq!(color("Cancel"), visuals.text_color());
    assert_eq!(color("Reload"), WARN);
    assert_eq!(color("Overwrite"), ON_INK);
    assert_eq!(color("changed elsewhere"), WARN);
    let red_pill = harness.output().shapes.iter().any(|shape| {
        matches!(&shape.shape, egui::Shape::Rect(rect) if rect.fill == visuals.error_fg_color)
    });
    assert!(red_pill, "the focused Overwrite isn't a red pill");
}
