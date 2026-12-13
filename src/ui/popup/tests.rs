use super::menu::columns;
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pick {
    One,
    Two,
    Three,
    Four,
    Risky,
}

fn choice(action: Pick, label: &'static str, enabled: bool) -> Choice<Pick> {
    Choice {
        enabled,
        ..Choice::new(action, (Icon::Check, label))
    }
}

fn risky() -> Choice<Pick> {
    Choice {
        danger: true,
        confirm: Some(Confirm {
            prompt: "Sure?".to_owned(),
            yes: (Icon::Delete, "Do it"),
        }),
        ..Choice::new(Pick::Risky, (Icon::Delete, "Risky"))
    }
}

fn popup() -> Popup<Pick> {
    Popup::with_enable_all(
        "test",
        vec![
            choice(Pick::One, "One", false),
            choice(Pick::Two, "Two", true),
            choice(Pick::Three, "Three", false),
            choice(Pick::Four, "Four", true),
            risky(),
        ],
    )
}

#[test]
fn greyed_choices_stay_listed_and_the_popup_opens_on_the_first_enabled() {
    let popup = popup();
    assert_eq!(
        popup.labels(),
        ["One", "Two", "Three", "Four", "Risky", "Enable all"]
    );
    assert_eq!(
        popup.enabled_labels(),
        ["Two", "Four", "Risky", "Enable all"]
    );
    assert_eq!(popup.selected_label(), "Two");
}

#[test]
fn a_greyed_choice_does_nothing_until_enable_all() {
    let mut popup = popup();
    popup.handle(Input::Left);
    assert_eq!(popup.selected_label(), "One");
    assert!(matches!(popup.handle(Input::Confirm), Outcome::Stay));
    assert_eq!(
        popup.help(),
        "Greyed out here. Enable all to try it anyway    B  Close"
    );
    while popup.selected_label() != "Enable all" {
        popup.handle(Input::Right);
    }
    assert!(matches!(popup.handle(Input::Confirm), Outcome::Stay));
    assert_eq!(
        popup.enabled_labels(),
        ["One", "Two", "Three", "Four", "Risky"]
    );
    assert_eq!(popup.help(), "Everything is enabled    B  Close");
    while popup.selected_label() != "One" {
        popup.handle(Input::Left);
    }
    assert!(matches!(
        popup.handle(Input::Confirm),
        Outcome::Run(Pick::One)
    ));
}

#[test]
fn enable_all_is_greyed_when_nothing_is() {
    let popup = Popup::with_enable_all("test", vec![choice(Pick::One, "One", true)]);
    assert_eq!(popup.enabled_labels(), ["One"]);
}

#[test]
fn moving_follows_the_columns() {
    let mut popup = popup();
    for (input, label) in [
        (Input::Down, "Risky"),
        (Input::Down, "Risky"),
        (Input::Up, "Two"),
        (Input::Right, "Three"),
        (Input::Down, "Enable all"),
    ] {
        popup.handle(input);
        assert_eq!(popup.selected_label(), label);
    }
}

#[test]
fn a_confirmation_asks_first_and_cancel_returns_to_the_choices() {
    let mut popup = popup();
    while popup.selected_label() != "Risky" {
        popup.handle(Input::Right);
    }
    assert!(matches!(popup.handle(Input::Confirm), Outcome::Stay));
    assert_eq!(popup.help(), "A  Confirm    B  Back");
    assert!(matches!(popup.handle(Input::Confirm), Outcome::Stay));
    assert_eq!(popup.selected_label(), "Risky");
    assert!(matches!(popup.handle(Input::Confirm), Outcome::Stay));
    assert!(matches!(popup.handle(Input::Back), Outcome::Stay));
    assert!(matches!(popup.handle(Input::Confirm), Outcome::Stay));
    popup.handle(Input::Right);
    assert!(matches!(
        popup.handle(Input::Confirm),
        Outcome::Run(Pick::Risky)
    ));
}

#[test]
fn a_confirmation_on_its_own_closes_when_cancelled() {
    let mut popup = Popup::confirm("test", risky());
    assert!(matches!(popup.handle(Input::Back), Outcome::Close));
    let mut popup = Popup::confirm("test", risky());
    assert!(matches!(popup.handle(Input::Confirm), Outcome::Close));
    let mut popup = Popup::confirm("test", risky());
    popup.handle(Input::Right);
    assert!(matches!(
        popup.handle(Input::Confirm),
        Outcome::Run(Pick::Risky)
    ));
}

#[test]
fn columns_grow_until_the_rows_fit() {
    let tall = egui::vec2(1200.0, 1000.0);
    assert_eq!(columns(14, tall, 3.0), 3);
    assert_eq!(columns(14, egui::vec2(1200.0, 420.0), 3.0), 4);
    assert_eq!(columns(14, egui::vec2(1200.0, 400.0), 3.0), 5);
    assert_eq!(columns(14, egui::vec2(300.0, 100.0), 3.0), 3);
    assert_eq!(columns(2, tall, 3.0), 3);
}

fn message() -> Popup<Pick> {
    Popup::new(
        "message",
        vec![
            choice(Pick::One, "Cancel", true),
            choice(Pick::Two, "Run", true),
        ],
    )
    .required()
}

#[test]
fn a_required_message_ignores_back_and_start_until_answered() {
    let mut popup = message();
    assert_eq!(popup.selected_label(), "Cancel");
    assert!(matches!(popup.handle(Input::Back), Outcome::Stay));
    assert!(matches!(popup.handle(Input::Menu), Outcome::Stay));
    assert_eq!(popup.help(), "A  Select");
    popup.handle(Input::Right);
    assert!(matches!(
        popup.handle(Input::Confirm),
        Outcome::Run(Pick::Two)
    ));
}

#[test]
fn a_message_that_isnt_required_closes_with_back() {
    let mut popup = Popup::new("message", vec![choice(Pick::One, "OK", true)]);
    assert!(matches!(popup.handle(Input::Back), Outcome::Close));
    assert_eq!(popup.help(), "A  Select    B  Close");
}

fn clicked_outside(mut popup: Popup<Pick>) -> bool {
    let mut closed = false;
    {
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(1280.0, 800.0))
            .build_ui(|ui| {
                let header = Header::Message("Heading", "Body");
                if matches!(popup.show(ui.ctx(), &header), Outcome::Close) {
                    closed = true;
                }
            });
        harness.run();
        let corner = egui::pos2(10.0, 10.0);
        harness.hover_at(corner);
        harness.drag_at(corner);
        harness.run();
        harness.drop_at(corner);
        harness.run();
    }
    closed
}

#[test]
fn a_click_outside_closes_a_message_only_when_no_answer_is_required() {
    assert!(clicked_outside(Popup::new(
        "message",
        vec![choice(Pick::One, "OK", true)]
    )));
    assert!(!clicked_outside(message()));
}

#[test]
fn a_message_shows_its_heading_and_its_body() {
    use egui_kittest::kittest::Queryable;
    let mut popup = message();
    let mut harness = egui_kittest::Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .build_ui(|ui| {
            let header = Header::Message(
                "Run this program?",
                "Filepad can't guarantee how it works with a controller.",
            );
            popup.show(ui.ctx(), &header);
        });
    harness.run();
    harness.get_by_label("Run this program?");
    harness.get_by_label("Filepad can't guarantee how it works with a controller.");
    harness.get_by_label("A  Select");
}

#[test]
fn a_required_popup_stays_open_while_confirming_until_answered() {
    let mut popup = Popup::new("required", vec![risky()]).required();
    assert!(matches!(popup.handle(Input::Confirm), Outcome::Stay));
    assert!(matches!(popup.handle(Input::Menu), Outcome::Stay));
    assert!(matches!(popup.handle(Input::Back), Outcome::Stay));
    assert_eq!(popup.help(), "A  Select");
    assert!(matches!(popup.handle(Input::Back), Outcome::Stay));

    let mut only = Popup::confirm("required", risky()).required();
    assert!(matches!(only.handle(Input::Menu), Outcome::Stay));
    assert!(matches!(only.handle(Input::Back), Outcome::Stay));
}
