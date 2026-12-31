use egui::{Color32, Visuals};

use super::{DANGER_LABEL, Ink, ON_INK, WARN};

fn luminance(color: Color32) -> f32 {
    let channel = |c: u8| {
        let c = f32::from(c) / 255.0;
        if c <= 0.039_28 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(color.r()) + 0.7152 * channel(color.g()) + 0.0722 * channel(color.b())
}

fn contrast(a: Color32, b: Color32) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[test]
fn a_warning_or_danger_button_stays_readable_focused_and_unfocused() {
    let visuals = Visuals::dark();
    let button = visuals.widgets.inactive.weak_bg_fill;
    for ink in [Ink::Warn, Ink::Danger] {
        let fill = ink.color(&visuals, Color32::WHITE);
        assert!(contrast(ON_INK, fill) >= 4.5, "{ink:?} focused");
    }
    assert!(contrast(WARN, button) >= 4.5, "Warn unfocused");
    assert!(contrast(DANGER_LABEL, button) >= 4.5, "Danger unfocused");
    assert!(contrast(WARN, visuals.panel_fill) >= 4.5, "Warn message");
}
