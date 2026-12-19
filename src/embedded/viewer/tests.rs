use std::path::PathBuf;

use super::{Control, Image, Viewer};
use crate::input::Input;

fn viewer(names: &[&str]) -> Viewer {
    let images = names
        .iter()
        .map(|name| Image {
            path: PathBuf::from("/nowhere").join(name),
            name: (*name).to_owned(),
            size: 1,
        })
        .collect();
    Viewer::open(images, 0, &egui::Context::default())
}

fn current(viewer: &Viewer) -> &str {
    &viewer.current().unwrap().name
}

#[test]
fn the_strip_steps_rotates_and_closes() {
    let mut viewer = viewer(&["a.png", "b.png"]);
    assert_eq!(
        viewer.controls(),
        [
            Control::Previous,
            Control::Next,
            Control::Actual,
            Control::Rotate,
            Control::Close
        ]
    );
    assert!(!viewer.run(Control::Previous, 0.0));
    assert_eq!(viewer.edge, Some("First image"));
    assert!(!viewer.run(Control::Next, 0.0));
    assert_eq!(current(&viewer), "b.png");
    assert!(!viewer.run(Control::Next, 0.0));
    assert_eq!(viewer.edge, Some("Last image"));
    assert!(!viewer.run(Control::Rotate, 0.0));
    assert_eq!(viewer.viewport.turns(), 1);
    assert!(!viewer.run(Control::Previous, 0.0));
    assert_eq!(current(&viewer), "a.png");
    assert_eq!(viewer.viewport.turns(), 0);
    assert!(viewer.run(Control::Close, 0.0));
}

#[test]
fn a_on_the_strip_runs_the_focused_control_and_b_closes_at_fit() {
    let mut viewer = viewer(&["a.png", "b.png"]);
    viewer.strip.show(0.0);
    assert_eq!(viewer.controls()[viewer.control], Control::Next);
    assert!(!viewer.handle(Input::Confirm, 0.0));
    assert_eq!(current(&viewer), "b.png");
    viewer.control = viewer.controls().len() - 1;
    assert!(viewer.handle(Input::Confirm, 0.0));
    assert!(viewer.handle(Input::Back, 0.0));
}

#[test]
fn a_control_clears_the_end_note_however_it_was_pressed() {
    let mut clicked = viewer(&["a.png", "b.png"]);
    clicked.run(Control::Previous, 0.0);
    assert_eq!(clicked.edge, Some("First image"));
    clicked.run(Control::Rotate, 0.1);
    assert_eq!(clicked.edge, None);

    let mut pressed = viewer(&["a.png", "b.png"]);
    pressed.run(Control::Previous, 0.0);
    pressed.control = 3;
    pressed.handle(Input::Confirm, 0.1);
    assert_eq!(pressed.edge, None);
}
