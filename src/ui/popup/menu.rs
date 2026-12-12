use egui::{Sense, Ui, pos2, vec2};

use super::{COLS, OPTION_GAP, WIDTH};
use crate::input::Input;
use crate::ui::widgets::{self, Icon, OPTION_TILE};

#[derive(Clone, Copy)]
pub(super) struct Look {
    pub option: (Icon, &'static str),
    pub danger: bool,
}

pub(super) struct Menu {
    looks: Vec<Look>,
    enabled: Vec<bool>,
    selected: usize,
    pub cols: usize,
    follow: bool,
}

impl Menu {
    pub fn new(looks: Vec<Look>, enabled: Vec<bool>) -> Self {
        Self {
            selected: enabled.iter().position(|&on| on).unwrap_or(0),
            looks,
            enabled,
            cols: COLS,
            follow: true,
        }
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    #[cfg(test)]
    pub fn look(&self, index: usize) -> Look {
        self.looks[index]
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.looks.len()
    }

    pub fn is_enabled(&self, index: usize) -> bool {
        self.enabled[index]
    }

    pub fn enable_all_but_selected(&mut self) {
        self.enabled.fill(true);
        self.enabled[self.selected] = false;
    }

    pub fn refocus(&mut self) {
        self.follow = true;
    }

    pub fn handle(&mut self, input: Input) -> Option<usize> {
        self.follow = true;
        let (last, cols) = (self.looks.len() - 1, self.cols);
        match input {
            Input::Left => self.selected = self.selected.saturating_sub(1),
            Input::Right => self.selected = (self.selected + 1).min(last),
            Input::Up if self.selected >= cols => self.selected -= cols,
            Input::Down if self.selected / cols < last / cols => {
                self.selected = (self.selected + cols).min(last);
            }
            Input::Confirm if self.is_enabled(self.selected) => return Some(self.selected),
            _ => {}
        }
        None
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        prompt: Option<egui::Rect>,
        room: egui::Vec2,
    ) -> Option<usize> {
        let cols = columns(self.looks.len(), room, ui.spacing().item_spacing.y);
        if cols != self.cols {
            self.cols = cols;
            self.follow = true;
            ui.ctx().request_repaint();
        }
        let follow = std::mem::take(&mut self.follow);
        let tiles: Vec<_> = self
            .looks
            .iter()
            .zip(&self.enabled)
            .enumerate()
            .map(|(i, (look, &enabled))| Tile {
                option: look.option,
                highlighted: i == self.selected,
                danger: look.danger,
                enabled,
            })
            .collect();
        let clicked = option_grid(ui, &tiles, cols, follow, prompt)?;
        self.selected = clicked;
        self.is_enabled(clicked).then_some(clicked)
    }
}

pub(super) fn columns(count: usize, room: egui::Vec2, spacing: f32) -> usize {
    let fit = |space: f32, pitch: f32| (((space + OPTION_GAP) / pitch).floor() as usize).max(1);
    let rows = fit(room.y, OPTION_TILE.y + OPTION_GAP + spacing);
    let widest = fit(room.x, OPTION_TILE.x + OPTION_GAP).max(COLS);
    count.div_ceil(rows).clamp(COLS, widest)
}

pub(super) fn grid_width(cols: usize) -> f32 {
    cols as f32 * OPTION_TILE.x + (cols - 1) as f32 * OPTION_GAP
}

#[derive(Clone, Copy)]
struct Tile<'a> {
    option: (Icon, &'a str),
    highlighted: bool,
    danger: bool,
    enabled: bool,
}

fn option_grid(
    ui: &mut Ui,
    options: &[Tile],
    cols: usize,
    follow: bool,
    prompt: Option<egui::Rect>,
) -> Option<usize> {
    let viewport = ui.clip_rect();
    let focus_id = ui.scope_id().with("option-grid-focus");
    let previous = ui
        .ctx()
        .data(|data| data.get_temp::<(egui::Rect, egui::Rect, bool)>(focus_id));
    let follow = follow || previous.is_none_or(|(rect, _, pending)| rect != viewport || pending);
    let mut pending = false;
    let mut focused = egui::Rect::NOTHING;
    let span = ui.available_width().min(grid_width(cols).max(WIDTH));
    let tile_width = OPTION_TILE
        .x
        .min(((span - (cols - 1) as f32 * OPTION_GAP) / cols as f32).max(1.0));
    let mut clicked = None;
    for (row, chunk) in options.chunks(cols).enumerate() {
        let (rect, _) = ui.allocate_exact_size(vec2(span, OPTION_TILE.y), Sense::hover());
        let width = cols as f32 * tile_width + (cols - 1) as f32 * OPTION_GAP;
        let left = rect.center().x - width / 2.0;
        for (col, tile) in chunk.iter().enumerate() {
            let rect = egui::Rect::from_min_size(
                pos2(left + col as f32 * (tile_width + OPTION_GAP), rect.top()),
                vec2(tile_width, OPTION_TILE.y),
            );
            let index = row * cols + col;
            let id = ui.scope_id().with(("popup-option", index));
            let response = widgets::option_tile(
                ui,
                rect,
                id,
                tile.option,
                tile.highlighted,
                tile.danger,
                tile.enabled,
            );
            if tile.highlighted {
                focused = prompt.map_or(rect, |prompt| prompt.union(rect));
                if follow {
                    ui.scroll_to_rect_animation(
                        focused,
                        None,
                        egui::style::ScrollAnimation::none(),
                    );
                    pending = !viewport
                        .expand(ui.ctx().pixels_per_point().recip())
                        .contains_rect(focused)
                        || previous.is_none_or(|(_, rect, _)| rect != focused);
                }
            }
            if response.clicked() {
                clicked = Some(index);
            }
        }
        if (row + 1) * cols < options.len() {
            ui.add_space(OPTION_GAP);
        }
    }
    ui.ctx()
        .data_mut(|data| data.insert_temp(focus_id, (viewport, focused, pending)));
    clicked
}
