use std::f32::consts::TAU;

use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Stroke, Ui, vec2};

use super::{Mover, Phase, State};
use crate::files::entries::format_size;
use crate::ui::widgets;

const CORAL: Color32 = Color32::from_rgb(0xE5, 0x73, 0x73);
const TILE_WIDTH: f32 = 150.0;
const TILE_HEIGHT: f32 = 58.0;
const TILE_GAP: f32 = 12.0;

impl Mover {
    pub fn show(&self, ui: &mut Ui) {
        widgets::card(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_height(ui.available_height());
            let many = self.items.len() > 1;
            let height = ui.available_height();
            let ring = (height * if many { 0.36 } else { 0.5 }).clamp(96.0, 280.0);
            let content =
                ring + 20.0 + TILE_HEIGHT + 14.0 + ui.text_style_height(&egui::TextStyle::Body);
            let top = if many {
                16.0
            } else {
                ((height - content) / 2.0).max(8.0)
            };
            ui.vertical_centered(|ui| {
                ui.add_space(top);
                self.ring(ui, ring);
                ui.add_space(20.0);
                self.tiles(ui);
                ui.add_space(14.0);
                self.status(ui);
            });
            if many {
                ui.add_space(18.0);
                self.list(ui);
            }
        });
    }

    fn ring_color(&self, ui: &Ui) -> Color32 {
        let visuals = ui.visuals();
        match self.phase {
            Phase::Ended(_) => CORAL,
            Phase::Stopping => visuals.weak_text_color(),
            _ => visuals
                .selection
                .bg_fill
                .lerp_to_gamma(Color32::WHITE, 0.25),
        }
    }

    fn ring(&self, ui: &mut Ui, size: f32) {
        let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
        let painter = ui.painter();
        let width = (size * 0.075).max(6.0);
        let radius = size / 2.0 - width / 2.0;
        let center = rect.center();
        let track = widgets::card_fill(ui.visuals()).lerp_to_gamma(Color32::BLACK, 0.45);
        painter.circle_stroke(center, radius, Stroke::new(width, track));
        let fraction = self.fraction();
        let color = self.ring_color(ui);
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
        let strong = ui.visuals().strong_text_color();
        let weak = ui.visuals().weak_text_color();
        let percent = format!("{}%", (fraction * 100.0).floor() as u32);
        painter.text(
            center - vec2(0.0, size * 0.04),
            Align2::CENTER_CENTER,
            percent,
            FontId::proportional(size * 0.24),
            strong,
        );
        let (done, total) = self.bytes;
        let below = if total > 0 {
            format!("{} of {}", format_size(done), format_size(total))
        } else {
            format!("{} of {}", self.finished(), self.items.len())
        };
        painter.text(
            center + vec2(0.0, size * 0.15),
            Align2::CENTER_CENTER,
            below,
            FontId::proportional((size * 0.075).max(13.0)),
            weak,
        );
    }

    fn tiles(&self, ui: &mut Ui) {
        let mut tiles = Vec::new();
        if let Some((speed, left)) = self.rate() {
            tiles.push(("Speed", format!("{}/s", format_size(speed as u64))));
            if let Some(left) = left {
                tiles.push(("Time left", left));
            }
        }
        if self.items.len() > 1 {
            tiles.push((
                "Items",
                format!("{} of {}", self.finished(), self.items.len()),
            ));
        }
        let (row, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), TILE_HEIGHT), Sense::hover());
        let width = tiles.len() as f32 * (TILE_WIDTH + TILE_GAP) - TILE_GAP;
        let mut left = row.center().x - width / 2.0;
        let visuals = ui.visuals();
        let fill = widgets::card_fill(visuals).lerp_to_gamma(visuals.text_color(), 0.05);
        let painter = ui.painter();
        for (caption, value) in tiles {
            let tile =
                Rect::from_min_size(egui::pos2(left, row.top()), vec2(TILE_WIDTH, TILE_HEIGHT));
            painter.rect_filled(tile, CornerRadius::same(10), fill);
            painter.text(
                tile.center_top() + vec2(0.0, 10.0),
                Align2::CENTER_TOP,
                caption,
                FontId::proportional(13.0),
                visuals.weak_text_color(),
            );
            painter.text(
                tile.center_bottom() - vec2(0.0, 9.0),
                Align2::CENTER_BOTTOM,
                value,
                FontId::proportional(19.0),
                visuals.strong_text_color(),
            );
            left += TILE_WIDTH + TILE_GAP;
        }
    }

    fn status(&self, ui: &mut Ui) {
        let weak = ui.visuals().weak_text_color();
        let line = match self.items.as_slice() {
            [(name, state)] => {
                let (text, color) = self.describe(ui, state);
                RichText::new(format!("{name} · {text}")).color(color)
            }
            items => match items.iter().find(|(_, s)| *s == State::Working) {
                Some((name, _)) => RichText::new(format!("Now: {name}")).color(weak),
                None => RichText::new(" "),
            },
        };
        ui.add(egui::Label::new(line.size(17.0)).truncate());
    }

    fn list(&self, ui: &mut Ui) {
        let row = ui.text_style_height(&egui::TextStyle::Body) + 14.0;
        let visuals = ui.visuals();
        let fill = widgets::card_fill(visuals).lerp_to_gamma(Color32::BLACK, 0.25);
        egui::Frame::new()
            .fill(fill)
            .corner_radius(10)
            .inner_margin(egui::Margin::symmetric(14, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let name_width = (ui.available_width() * 0.45).min(460.0);
                egui::ScrollArea::vertical().auto_shrink(false).show_rows(
                    ui,
                    row,
                    self.items.len(),
                    |ui, rows| {
                        for (name, state) in &self.items[rows] {
                            let (text, color) = self.describe(ui, state);
                            ui.horizontal(|ui| {
                                ui.set_height(row);
                                ui.allocate_ui_with_layout(
                                    vec2(name_width, row),
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        ui.set_min_width(name_width);
                                        ui.add(egui::Label::new(name.as_str()).truncate());
                                    },
                                );
                                ui.add_space(12.0);
                                ui.add(
                                    egui::Label::new(RichText::new(text).color(color)).truncate(),
                                );
                            });
                        }
                    },
                );
            });
    }

    fn describe(&self, ui: &Ui, state: &State) -> (String, Color32) {
        let visuals = ui.visuals();
        let ended = !self.working();
        match state {
            State::Waiting if ended => ("Not done".to_owned(), visuals.weak_text_color()),
            State::Waiting => ("Waiting".to_owned(), visuals.weak_text_color()),
            State::Working => ("In progress".to_owned(), visuals.strong_text_color()),
            State::Done => ("Done".to_owned(), visuals.text_color()),
            State::As(name) => (format!("Done, as {name}"), visuals.text_color()),
            State::Locked => ("Needs a password".to_owned(), visuals.warn_fg_color),
            State::Skipped(why) => (format!("Skipped: {why}"), visuals.warn_fg_color),
            State::Failed(why) => (format!("Failed: {why}"), visuals.error_fg_color),
        }
    }
}
