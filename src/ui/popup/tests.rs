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
