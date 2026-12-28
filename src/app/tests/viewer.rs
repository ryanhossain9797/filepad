use image::{Rgb, RgbImage};

use super::*;
use crate::embedded::viewer::Viewer;
use crate::input::gamepad::PadButton::RightStickUp;

fn viewer(pad: &Pad) -> Option<&Viewer> {
    match pad.app().app() {
        Some(EmbeddedApp::Viewer(viewer)) => Some(viewer),
        _ => None,
    }
}

fn picture(home: &Path, name: &str, width: u32, height: u32) {
    RgbImage::from_pixel(width, height, Rgb([30, 160, 220]))
        .save(home.join(name))
        .unwrap();
}

fn gallery(home: &Path) {
    fs::create_dir(home.join("photos")).unwrap();
    picture(home, "a.png", 3000, 2000);
    fs::write(home.join("b.png"), "not really a picture").unwrap();
    picture(home, "c.jpg", 64, 48);
    fs::write(home.join("d.heic"), "heic").unwrap();
    fs::write(home.join("notes.txt"), "text").unwrap();
}

fn select(pad: &mut Pad, name: &str) {
    for _ in 0..12 {
        if pad.selected_name() == name {
            return;
        }
        pad.press(Right);
    }
    panic!("never reached {name}");
}

fn first_label(pad: &mut Pad, name: &str) -> &'static str {
    select(pad, name);
    pad.press(Start);
    let label = pad.item_popup().unwrap().selected_label();
    pad.press(B);
    label
}

fn open_on(pad: &mut Pad, name: &str) {
    select(pad, name);
    pad.presses(&[Start, A]);
    assert!(viewer(pad).is_some());
}

fn until_shown(pad: &mut Pad) {
    pad.until("the image", |app| {
        matches!(app.app(), Some(EmbeddedApp::Viewer(v)) if v.loaded() || v.error().is_some())
    });
    pad.harness.run_steps(2);
}

fn strip(pad: &mut Pad, visible: bool) {
    if viewer(pad).unwrap().strip.visible != visible {
        pad.press(Start);
    }
    assert_eq!(viewer(pad).unwrap().strip.visible, visible);
}

fn current(pad: &Pad) -> String {
    viewer(pad).unwrap().current().unwrap().name.clone()
}

#[test]
fn view_is_offered_first_for_images_it_decodes_only() {
    let mut pad = Pad::new(gallery);
    assert_eq!(first_label(&mut pad, "a.png"), "View");
    assert_eq!(first_label(&mut pad, "c.jpg"), "View");
    assert_eq!(first_label(&mut pad, "d.heic"), "Cut");
    pad.presses(&[Left, Left, Left, Left]);
    assert_eq!(first_label(&mut pad, "photos"), "Add to sidebar");
}

#[test]
fn left_and_right_step_through_the_images_in_grid_order_and_stop_at_the_ends() {
    let mut pad = Pad::new(gallery);
    open_on(&mut pad, "a.png");
    until_shown(&mut pad);
    assert!(
        viewer(&pad)
            .unwrap()
            .title()
            .starts_with("a.png · 3000×2000 · ")
    );
    assert!(viewer(&pad).unwrap().title().ends_with(" · 1/3"));
    strip(&mut pad, false);
    pad.press(Left);
    assert_eq!(viewer(&pad).unwrap().edge, Some("First image"));
    assert!(viewer(&pad).unwrap().strip.visible);
    strip(&mut pad, false);
    pad.press(Right);
    assert_eq!(current(&pad), "b.png");
    until_shown(&mut pad);
    strip(&mut pad, false);
    assert!(
        viewer(&pad)
            .unwrap()
            .error()
            .unwrap()
            .starts_with("Can't show b.png: it isn't a readable image")
    );
    pad.press(Right);
    assert_eq!(current(&pad), "c.jpg");
    until_shown(&mut pad);
    strip(&mut pad, false);
    assert!(viewer(&pad).unwrap().loaded());
    pad.press(Right);
    assert_eq!(current(&pad), "c.jpg");
    assert_eq!(viewer(&pad).unwrap().edge, Some("Last image"));
    pad.press(B);
    assert!(pad.app().app().is_none());
    assert_eq!(pad.selected_name(), "c.jpg");
}

#[test]
fn zoomed_in_the_directions_pan_and_b_returns_to_fit_before_closing() {
    let mut pad = Pad::new(gallery);
    open_on(&mut pad, "a.png");
    until_shown(&mut pad);
    strip(&mut pad, false);
    pad.presses(&[RightStickUp, RightStickUp]);
    assert!(viewer(&pad).unwrap().viewport.zoomed());
    let before = viewer(&pad).unwrap().viewport;
    pad.presses(&[Right, Down]);
    assert_eq!(current(&pad), "a.png");
    assert_ne!(viewer(&pad).unwrap().viewport, before);
    pad.press(B);
    assert!(!viewer(&pad).unwrap().viewport.zoomed());
    assert!(viewer(&pad).is_some());
    pad.press(B);
    assert!(pad.app().app().is_none());
    assert_eq!(pad.selected_name(), "a.png");
}

#[test]
fn the_controls_step_rotate_and_switch_between_fit_and_full_size() {
    let mut pad = Pad::new(gallery);
    open_on(&mut pad, "a.png");
    until_shown(&mut pad);
    strip(&mut pad, true);
    pad.press(A);
    assert_eq!(current(&pad), "b.png");
    pad.presses(&[Left, A]);
    assert_eq!(current(&pad), "a.png");
    until_shown(&mut pad);
    strip(&mut pad, true);
    pad.presses(&[Right, Right, A]);
    assert!(viewer(&pad).unwrap().viewport.zoomed());
    assert!(pad.harness.query_by_label("Fit").is_some());
    pad.press(A);
    assert!(!viewer(&pad).unwrap().viewport.zoomed());
    assert!(pad.harness.query_by_label("100%").is_some());
    pad.presses(&[Right, A]);
    assert_eq!(viewer(&pad).unwrap().viewport.turns(), 1);
    pad.presses(&[Left, Left, A]);
    assert_eq!(current(&pad), "b.png");
    assert_eq!(viewer(&pad).unwrap().viewport.turns(), 0);
}

#[test]
fn thumbnails_replace_the_icons_of_images_it_can_read() {
    let mut pad = Pad::new(gallery);
    let entry = |pad: &Pad, name: &str| {
        pad.app()
            .browser
            .entries()
            .iter()
            .find(|e| e.name == name)
            .cloned()
            .unwrap()
    };
    let (a, b) = (entry(&pad, "a.png"), entry(&pad, "b.png"));
    pad.until("the thumbnails", |app| app.thumbnails.get(&a).is_some());
    pad.harness.run_steps(4);
    let texture = pad.app().thumbnails.get(&a).unwrap();
    assert_eq!(texture.size(), [128, 85]);
    assert!(pad.app().thumbnails.get(&b).is_none());
    assert!(pad.app().thumbnails.get(&entry(&pad, "photos")).is_none());
}

#[test]
fn a_pipe_named_like_an_image_doesnt_hold_up_the_other_thumbnails() {
    let mut pad = Pad::new(|home| {
        let made = std::process::Command::new("mkfifo")
            .arg(home.join("a.png"))
            .status()
            .unwrap();
        assert!(made.success());
        picture(home, "b.png", 300, 200);
    });
    let b = pad
        .app()
        .browser
        .entries()
        .iter()
        .find(|e| e.name == "b.png")
        .cloned()
        .unwrap();
    pad.until("b's thumbnail", |app| app.thumbnails.get(&b).is_some());
}

#[test]
fn a_video_gets_a_thumbnail_from_one_of_its_frames() {
    let clip = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/clip.mp4");
    let mut pad = Pad::new(move |home| {
        fs::copy(&clip, home.join("clip.mp4")).unwrap();
        fs::write(home.join("fake.mkv"), "not a video").unwrap();
    });
    let entry = |pad: &Pad, name: &str| {
        pad.app()
            .browser
            .entries()
            .iter()
            .find(|e| e.name == name)
            .cloned()
            .unwrap()
    };
    let (clip, fake) = (entry(&pad, "clip.mp4"), entry(&pad, "fake.mkv"));
    pad.until("the video's thumbnail", |app| {
        app.thumbnails.get(&clip).is_some()
    });
    let [width, height] = pad.app().thumbnails.get(&clip).unwrap().size();
    assert_eq!(width.max(height), 128);
    pad.harness.run_steps(4);
    assert!(pad.app().thumbnails.get(&fake).is_none());
}

#[test]
fn svg_and_jpeg_xl_are_offered_view() {
    let jxl = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/halves.jxl");
    let mut pad = Pad::new(move |home| {
        fs::write(
            home.join("a.svg"),
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><rect width="40" height="20" fill="red"/></svg>"#,
        )
        .unwrap();
        fs::copy(&jxl, home.join("b.jxl")).unwrap();
    });
    assert_eq!(first_label(&mut pad, "a.svg"), "View");
    open_on(&mut pad, "a.svg");
    until_shown(&mut pad);
    assert!(
        viewer(&pad)
            .unwrap()
            .title()
            .starts_with("a.svg · 40×20 · ")
    );
    assert!(viewer(&pad).unwrap().loaded());
    strip(&mut pad, false);
    pad.press(Right);
    until_shown(&mut pad);
    strip(&mut pad, false);
    assert_eq!(current(&pad), "b.jxl");
    assert!(viewer(&pad).unwrap().loaded());
}

#[test]
fn clicking_the_controls_does_what_pressing_them_does() {
    let mut pad = Pad::new(gallery);
    open_on(&mut pad, "a.png");
    until_shown(&mut pad);
    strip(&mut pad, true);
    pad.harness.get_by_label("Next").click();
    pad.harness.run_steps(2);
    assert_eq!(current(&pad), "b.png");
    pad.harness.get_by_label("Previous").click();
    pad.harness.run_steps(2);
    assert_eq!(current(&pad), "a.png");
    until_shown(&mut pad);
    strip(&mut pad, true);
    pad.harness.get_by_label("100%").click();
    pad.harness.run_steps(2);
    assert!(viewer(&pad).unwrap().viewport.zoomed());
    pad.harness.get_by_label("Fit").click();
    pad.harness.run_steps(2);
    assert!(!viewer(&pad).unwrap().viewport.zoomed());
    pad.harness.get_by_label("Rotate").click();
    pad.harness.run_steps(2);
    assert_eq!(viewer(&pad).unwrap().viewport.turns(), 1);
    pad.harness.get_by_label("Next").click();
    pad.harness.run_steps(2);
    pad.harness.get_by_label("Close").click();
    pad.harness.run_steps(2);
    pad.settle();
    assert!(pad.app().app().is_none());
    assert_eq!(pad.selected_name(), "b.png");
}

#[test]
fn scrolling_a_large_folder_keeps_only_a_bounded_set_of_thumbnails() {
    let mut pad = Pad::new(|home| {
        for i in 0..150 {
            picture(home, &format!("p{i:03}.png"), 8, 6);
        }
    });
    let ctx = pad.harness.ctx.clone();
    pad.harness.state_mut().thumbnails = crate::ui::thumbnails::Thumbnails::with_budget(&ctx, 60);
    let shown = |pad: &Pad, name: &str| {
        let entry = pad
            .app()
            .browser
            .entries()
            .iter()
            .find(|e| e.name == name)
            .cloned()
            .unwrap();
        pad.app().thumbnails.get(&entry).is_some()
    };
    pad.until("the first thumbnails", |app| app.thumbnails.decoded() >= 20);
    let mut most = 0;
    for button in [Down; 18].into_iter().chain([Up; 18]) {
        pad.press(button);
        pad.harness.run_steps(3);
        most = most.max(pad.app().thumbnails.held());
    }
    assert!(most <= 60, "{most} thumbnails held");
    assert_eq!(pad.selected_name(), "p000.png");
    let deadline = Instant::now() + Duration::from_secs(10);
    while !shown(&pad, "p000.png") || pad.app().thumbnails.waiting() > 0 {
        assert!(
            Instant::now() < deadline,
            "the first screen never came back"
        );
        pad.harness.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    let settled = pad.app().thumbnails.landed();
    pad.harness.run_steps(30);
    assert_eq!(pad.app().thumbnails.landed(), settled);
    assert!(pad.app().thumbnails.held() <= 60);
}
