use std::f32::consts::TAU;

use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Stroke, Ui, vec2};

use super::{Mover, Phase, State};
use crate::files::entries::format_size;
use crate::ui::widgets::{self, CORAL};

const RING_MAX: f32 = 280.0;
const RING_ROOMY: f32 = 120.0;
const TOP_GAP: f32 = 16.0;
const RING_GAP: f32 = 20.0;
const STATUS_GAP: f32 = 14.0;
const LIST_GAP: f32 = 18.0;
const LIST_MARGIN: i8 = 8;
const LIST_ROWS_KEPT: f32 = 3.0;
const TILE_WIDTH: f32 = 150.0;
const TILE_HEIGHT: f32 = 58.0;
const TILE_GAP: f32 = 12.0;
const TILE_PADDING: f32 = 8.0;
const VALUE_SIZE: f32 = 19.0;

impl Mover {
    pub fn show(&self, ui: &mut Ui) {
        widgets::card(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_height(ui.available_height());
            let many = self.items.len() > 1;
            let height = ui.available_height();
            let status = status_height(ui);
            let list = if many {
                LIST_GAP + LIST_ROWS_KEPT * list_row(ui) + 2.0 * f32::from(LIST_MARGIN)
            } else {
                0.0
            };
            let below = RING_GAP + TILE_HEIGHT + STATUS_GAP + status;
            let mut ring = (height - TOP_GAP - below - list).min(RING_MAX);
            if many {
                ring = ring.min(height * 0.36);
            }
            ui.vertical_centered(|ui| {
                if ring < RING_ROOMY {
                    ui.add_space(TOP_GAP);
                    self.compact(ui);
                    if !many {
                        ui.add_space(STATUS_GAP);
                        self.status(ui, status);
                    }
                    return;
                }
                let top = if many {
                    TOP_GAP
                } else {
                    ((height - ring - below) / 2.0).max(TOP_GAP)
                };
                ui.add_space(top);
                let (rect, _) = ui.allocate_exact_size(vec2(ring, ring), Sense::hover());
                self.ring(ui, rect, true);
                ui.add_space(RING_GAP);
                let (row, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), TILE_HEIGHT), Sense::hover());
                paint_tiles(ui, row, &self.tiles(false));
                ui.add_space(STATUS_GAP);
                self.status(ui, status);
            });
            if many {
                ui.add_space(LIST_GAP);
                self.list(ui);
            }
        });
    }

    fn compact(&self, ui: &mut Ui) {
        let (row, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), TILE_HEIGHT), Sense::hover());
        let tiles = self.tiles(true);
        let room = row.width() - TILE_HEIGHT - TILE_GAP;
        let tiles_width = tiles_width(room, tiles.len());
        let gap = if tiles.is_empty() { 0.0 } else { TILE_GAP };
        let left = row.center().x - (TILE_HEIGHT + gap + tiles_width) / 2.0;
        let ring = Rect::from_min_size(egui::pos2(left, row.top()), vec2(TILE_HEIGHT, TILE_HEIGHT));
        let tiles_row = Rect::from_min_size(
            egui::pos2(ring.right() + gap, row.top()),
            vec2(tiles_width, TILE_HEIGHT),
        );
        self.ring(ui, ring, false);
        paint_tiles(ui, tiles_row, &tiles);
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

    fn amount(&self) -> String {
        let (done, total) = self.bytes;
        if total > 0 {
            format!("{} of {}", format_size(done), format_size(total))
        } else {
            format!("{} of {}", self.finished(), self.items.len())
        }
    }

    fn ring(&self, ui: &Ui, rect: Rect, amount: bool) {
        let size = rect.width();
        let painter = ui.painter();
        let width = (size * 0.075).max(5.0);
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
        let visuals = ui.visuals();
        let percent = format!("{}%", (fraction * 100.0).floor() as u32);
        if !amount {
            painter.text(
                center,
                Align2::CENTER_CENTER,
                percent,
                FontId::proportional(size * 0.28),
                visuals.strong_text_color(),
            );
            return;
        }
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
            self.amount(),
            FontId::proportional(size * 0.075),
            visuals.weak_text_color(),
        );
    }

    fn tiles(&self, compact: bool) -> Vec<(&'static str, String)> {
        let mut tiles = Vec::new();
        if compact && self.bytes.1 > 0 {
            tiles.push(("Done", self.amount()));
        }
        if let Some((speed, left)) = self.rate() {
            tiles.push(("Speed", format!("{}/s", format_size(speed as u64))));
            if let Some(left) = left {
                tiles.push(("Time left", time_left(left)));
            }
        }
        if self.items.len() > 1 {
            tiles.push((
                "Items",
                format!("{} of {}", self.finished(), self.items.len()),
            ));
        }
        tiles
    }

    fn status_line(&self, ui: &Ui) -> Option<RichText> {
        let weak = ui.visuals().weak_text_color();
        match self.items.as_slice() {
            [(name, _)] if !self.working() => Some(RichText::new(name).color(weak)),
            [(name, state)] => {
                let (text, color) = self.describe(ui, state);
                Some(RichText::new(format!("{name} · {text}")).color(color))
            }
            items => items
                .iter()
                .find(|(_, state)| *state == State::Working)
                .map(|(name, _)| RichText::new(format!("Now: {name}")).color(weak)),
        }
    }

    fn status(&self, ui: &mut Ui, height: f32) {
        let line = self.status_line(ui);
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), height),
            egui::Layout::top_down(egui::Align::Center),
            |ui| {
                ui.set_min_height(height);
                if let Some(line) = line {
                    ui.add(egui::Label::new(line).truncate());
                }
            },
        );
    }

    fn list(&self, ui: &mut Ui) {
        let row = list_row(ui);
        let visuals = ui.visuals();
        let fill = widgets::card_fill(visuals).lerp_to_gamma(Color32::BLACK, 0.25);
        egui::Frame::new()
            .fill(fill)
            .corner_radius(10)
            .inner_margin(egui::Margin::symmetric(14, LIST_MARGIN))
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
            State::Failed(why) => (format!("Failed: {why}"), CORAL),
        }
    }
}

fn tiles_width(room: f32, count: usize) -> f32 {
    if count == 0 {
        return 0.0;
    }
    let count = count as f32;
    count * (tile_width(room, count) + TILE_GAP) - TILE_GAP
}

fn tile_width(room: f32, count: f32) -> f32 {
    TILE_WIDTH
        .min((room - (count - 1.0) * TILE_GAP) / count.max(1.0))
        .max(1.0)
}

fn paint_tiles(ui: &Ui, row: Rect, tiles: &[(&str, String)]) {
    let count = tiles.len() as f32;
    let width = tile_width(row.width(), count);
    let mut left = row.center().x - tiles_width(row.width(), tiles.len()) / 2.0;
    let visuals = ui.visuals();
    let fill = widgets::card_fill(visuals).lerp_to_gamma(visuals.text_color(), 0.05);
    let painter = ui.painter();
    for (caption, value) in tiles {
        let tile = Rect::from_min_size(egui::pos2(left, row.top()), vec2(width, TILE_HEIGHT));
        let text = painter.with_clip_rect(tile);
        painter.rect_filled(tile, CornerRadius::same(10), fill);
        text.text(
            tile.center_top() + vec2(0.0, 10.0),
            Align2::CENTER_TOP,
            *caption,
            FontId::proportional(13.0),
            visuals.weak_text_color(),
        );
        let strong = visuals.strong_text_color();
        let full = painter.layout_no_wrap(value.clone(), FontId::proportional(VALUE_SIZE), strong);
        let room = tile.width() - 2.0 * TILE_PADDING;
        let size = VALUE_SIZE * (room / full.size().x).min(1.0);
        text.text(
            tile.center_bottom() - vec2(0.0, 9.0),
            Align2::CENTER_BOTTOM,
            value,
            FontId::proportional(size),
            strong,
        );
        left += width + TILE_GAP;
    }
}

fn status_height(ui: &Ui) -> f32 {
    ui.text_style_height(&egui::TextStyle::Body)
}

fn list_row(ui: &Ui) -> f32 {
    ui.text_style_height(&egui::TextStyle::Body) + 14.0
}

fn time_left(seconds: f64) -> String {
    let seconds = seconds.ceil() as u64;
    match seconds {
        0..60 => format!("{seconds} s"),
        60..3600 => format!("about {} min", seconds.div_ceil(60)),
        _ => format!("about {} h {} min", seconds / 3600, seconds % 3600 / 60),
    }
}

#[cfg(test)]
mod tests;
