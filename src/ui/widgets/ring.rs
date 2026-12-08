use std::f32::consts::TAU;

use egui::{Align2, Color32, FontId, Pos2, Rect, Stroke, Ui, vec2};

use super::card_fill;

pub fn ring_accent(visuals: &egui::Visuals) -> Color32 {
    visuals
        .selection
        .bg_fill
        .lerp_to_gamma(Color32::WHITE, 0.25)
}

pub fn progress_ring(ui: &Ui, rect: Rect, fraction: f32, color: Color32, amount: Option<&str>) {
    let size = rect.width();
    let painter = ui.painter();
    let width = (size * 0.075).max(5.0);
    let radius = size / 2.0 - width / 2.0;
    let center = rect.center();
    let track = card_fill(ui.visuals()).lerp_to_gamma(Color32::BLACK, 0.45);
    painter.circle_stroke(center, radius, Stroke::new(width, track));
    if fraction > 0.0 {
        let at = |turn: f32| {
            let angle = turn * TAU - TAU / 4.0;
            center + vec2(angle.cos(), angle.sin()) * radius
        };
        let steps = ((fraction * 120.0).ceil() as usize).max(2);
        let points: Vec<Pos2> = (0..=steps)
            .map(|i| at(fraction * i as f32 / steps as f32))
            .collect();
        for end in [at(0.0), at(fraction)] {
            painter.circle_filled(end, width / 2.0, color);
        }
        painter.add(egui::Shape::line(points, Stroke::new(width, color)));
    }
    let visuals = ui.visuals();
    let percent = format!("{}%", (fraction * 100.0).floor() as u32);
    let Some(amount) = amount else {
        painter.text(
            center,
            Align2::CENTER_CENTER,
            percent,
            FontId::proportional(size * 0.28),
            visuals.strong_text_color(),
        );
        return;
    };
    painter.text(
        center - vec2(0.0, size * 0.04),
        Align2::CENTER_CENTER,
        percent,
        FontId::proportional(size * 0.24),
        visuals.strong_text_color(),
    );
    painter.text(
        center + vec2(0.0, size * 0.15),
        Align2::CENTER_CENTER,
        amount,
        FontId::proportional(size * 0.075),
        visuals.weak_text_color(),
    );
}
