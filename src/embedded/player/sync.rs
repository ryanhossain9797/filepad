use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use super::Player;
use super::controls::{Menu, SYNC_BUTTONS};
use super::engine::Command;

const GOLD: Color32 = Color32::from_rgb(255, 200, 60);

#[derive(Clone, Copy)]
struct Sizes {
    timeline: f32,
    label: f32,
    button: f32,
    hint: bool,
}

impl Sizes {
    fn for_height(height: f32) -> Self {
        if height >= 600.0 {
            Self {
                timeline: 130.0,
                label: 16.0,
                button: 56.0,
                hint: true,
            }
        } else {
            Self {
                timeline: 90.0,
                label: 13.0,
                button: 40.0,
                hint: false,
            }
        }
    }
}

fn half_span(delay: f64) -> f64 {
    (delay.abs() + 1.0).ceil().max(5.0)
}

fn tick_step(half_span: f64) -> f64 {
    if half_span <= 10.0 {
        1.0
    } else if half_span <= 30.0 {
        5.0
    } else {
        10.0
    }
}

fn seconds(value: f64) -> String {
    if value.abs() < 0.05 {
        "0.0 s".to_owned()
    } else {
        format!("{value:+.1} s")
    }
}

impl Player {
    pub(super) fn open_sync(&mut self) {
        let state = self.engine.state();
        let playing = !state.paused && !state.ended;
        if playing {
            self.run(Command::TogglePause);
        }
        self.sync_resume = playing;
        self.controls.menu = Some(Menu::Sync);
        self.controls.sync_focus = 0;
    }

    pub(super) fn close_sync(&mut self) {
        if std::mem::take(&mut self.sync_resume) && self.engine.state().paused {
            self.run(Command::TogglePause);
        }
    }

    pub(super) fn sync_panel(&mut self, ctx: &egui::Context, screen: Rect) {
        if !self.sync_ready() {
            self.controls.menu = None;
            self.close_sync();
            self.notice = Some("Choose a subtitle track first".to_owned());
            return;
        }
        let delay = self.engine.state().sub_delay;
        let sizes = Sizes::for_height(screen.height());
        egui::Area::new(egui::Id::unique("player-sync"))
            .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -8.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(Color32::from_black_alpha(235))
                    .corner_radius(10)
                    .inner_margin(12)
                    .show(ui, |ui| {
                        ui.set_width((screen.width() - 48.0).clamp(1.0, 1180.0));
                        self.sync_contents(ui, sizes, delay);
                    });
            });
    }

    fn sync_contents(&mut self, ui: &mut Ui, sizes: Sizes, delay: f64) {
        let (area, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), sizes.timeline), Sense::hover());
        draw_timeline(ui, area, sizes, delay, self.controls.sync_focus == 0);
        ui.add_space(12.0);
        let clicked = self.sync_buttons(ui, sizes, delay);
        let hint = if self.controls.sync_focus == 0 {
            "Left/Right  Move the subtitles     Down  Buttons     B  Done"
        } else {
            "Left/Right  Choose     A  Press     Up  Subtitles     B  Done"
        };
        let line = match &self.notice {
            Some(notice) => Some((notice.as_str(), ui.visuals().error_fg_color)),
            None => sizes.hint.then_some((hint, Color32::from_gray(140))),
        };
        if let Some((text, color)) = line {
            ui.add_space(6.0);
            ui.vertical_centered(|ui| {
                ui.label(egui::RichText::new(text).size(13.0).color(color));
            });
        }
        if let Some(focus) = clicked {
            self.controls.touch(ui.input(|i| i.time));
            let action = self.controls.press_sync(focus);
            self.perform(action, ui.ctx());
            if self.controls.menu != Some(Menu::Sync) {
                self.close_sync();
            }
        }
    }

    fn sync_buttons(&self, ui: &mut Ui, sizes: Sizes, delay: f64) -> Option<usize> {
        let height = sizes.button;
        let scale = height / 56.0;
        let (step, value, gap, pill) = (64.0 * scale, 170.0 * scale, 28.0 * scale, 120.0 * scale);
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        let mut x = row.center().x - (step * 2.0 + value + gap + pill * 2.0 + 12.0) * 0.5;
        let mut rects = Vec::with_capacity(SYNC_BUTTONS);
        for width in [step, value, step] {
            rects.push(Rect::from_min_size(pos2(x, row.top()), vec2(width, height)));
            x += width;
        }
        x += gap;
        for _ in 0..2 {
            rects.push(Rect::from_min_size(pos2(x, row.top()), vec2(pill, height)));
            x += pill + 12.0;
        }
        let group = rects[0].union(rects[2]);
        let round = (height / 2.0) as u8;
        ui.painter()
            .rect_filled(group, round, Color32::from_gray(38));
        for divider in [rects[1].left(), rects[1].right()] {
            ui.painter().line_segment(
                [
                    pos2(divider, group.top() + height * 0.2),
                    pos2(divider, group.bottom() - height * 0.2),
                ],
                Stroke::new(1.0, Color32::from_gray(70)),
            );
        }
        let mut clicked = None;
        for (index, rect) in rects.into_iter().enumerate() {
            let id = ui.scope_id().with(("sync-button", index));
            if ui.interact(rect, id, Sense::click()).clicked() {
                clicked = Some(index + 1);
            }
            let corner = match index {
                0 => egui::CornerRadius {
                    nw: round,
                    sw: round,
                    ne: 0,
                    se: 0,
                },
                1 => egui::CornerRadius::ZERO,
                2 => egui::CornerRadius {
                    nw: 0,
                    sw: 0,
                    ne: round,
                    se: round,
                },
                _ => egui::CornerRadius::same(round),
            };
            let focused = self.controls.sync_focus == index + 1;
            paint_button(ui, (rect, corner), index, focused, delay, scale);
        }
        clicked
    }
}

fn draw_timeline(ui: &Ui, area: Rect, sizes: Sizes, delay: f64, focused: bool) {
    let painter = ui.painter_at(area);
    let accent = ui.visuals().selection.stroke.color;
    painter.rect_filled(area, 8.0, Color32::from_gray(22));
    if focused {
        painter.rect_filled(area, 8.0, accent.gamma_multiply(0.12));
        painter.rect_stroke(area, 8.0, Stroke::new(2.0, accent), StrokeKind::Inside);
    }
    let span = half_span(delay);
    let x = |offset: f64| area.center().x + (offset / span) as f32 * (area.width() * 0.5 - 24.0);
    let top = area.top() + sizes.label + 16.0;
    let axis = area.bottom() - sizes.label - 12.0;
    painter.line_segment(
        [
            pos2(area.left() + 12.0, axis),
            pos2(area.right() - 12.0, axis),
        ],
        Stroke::new(1.5, Color32::from_gray(80)),
    );
    let step = tick_step(span);
    let ticks = (span / step) as i64;
    for tick in -ticks..=ticks {
        let offset = tick as f64 * step;
        let at = x(offset);
        painter.line_segment(
            [pos2(at, axis), pos2(at, axis + 5.0)],
            Stroke::new(1.0, Color32::from_gray(100)),
        );
        let label = if tick == 0 {
            "0".to_owned()
        } else {
            format!("{offset:+.0} s")
        };
        painter.text(
            pos2(at, axis + 7.0),
            Align2::CENTER_TOP,
            label,
            FontId::proportional(sizes.label * 0.75),
            Color32::from_gray(130),
        );
    }
    let now = x(0.0);
    let subtitles = x(delay);
    painter.rect_filled(
        Rect::from_x_y_ranges(now.min(subtitles)..=now.max(subtitles), top..=axis),
        0.0,
        GOLD.gamma_multiply(0.12),
    );
    painter.line_segment(
        [pos2(now, top), pos2(now, axis)],
        Stroke::new(3.0, Color32::WHITE),
    );
    painter.line_segment(
        [pos2(subtitles, top), pos2(subtitles, axis)],
        Stroke::new(3.0, GOLD),
    );
    painter.circle_filled(pos2(subtitles, top), 5.0, GOLD);
    let font = FontId::proportional(sizes.label);
    let now_side = if delay < -0.05 {
        Align2::LEFT_BOTTOM
    } else {
        Align2::RIGHT_BOTTOM
    };
    let label = format!("Subtitles {}", seconds(delay));
    let width = painter
        .layout_no_wrap(label.clone(), font.clone(), GOLD)
        .size()
        .x;
    let subtitle_side = label_side(delay, subtitles, width, (area.left(), area.right()));
    let label_y = top - 6.0;
    painter.text(
        pos2(now, label_y) + beside(now_side),
        now_side,
        "Picture & sound",
        font.clone(),
        Color32::WHITE,
    );
    painter.text(
        pos2(subtitles, label_y) + beside(subtitle_side),
        subtitle_side,
        label,
        font,
        GOLD,
    );
}

fn label_side(delay: f64, line: f32, width: f32, (left, right): (f32, f32)) -> Align2 {
    let outward_right = delay >= -0.05;
    let fits = if outward_right {
        line + 6.0 + width <= right - 8.0
    } else {
        line - 6.0 - width >= left + 8.0
    };
    if outward_right == fits {
        Align2::LEFT_BOTTOM
    } else {
        Align2::RIGHT_BOTTOM
    }
}

fn beside(side: Align2) -> egui::Vec2 {
    if side == Align2::LEFT_BOTTOM {
        vec2(6.0, 0.0)
    } else {
        vec2(-6.0, 0.0)
    }
}

fn paint_button(
    ui: &Ui,
    (rect, corner): (Rect, egui::CornerRadius),
    index: usize,
    focused: bool,
    delay: f64,
    scale: f32,
) {
    let painter = ui.painter();
    let accent = ui.visuals().selection.stroke.color;
    if index >= 3 {
        painter.rect_filled(rect, corner, Color32::from_gray(38));
    }
    if focused {
        painter.rect_filled(rect, corner, accent.gamma_multiply(0.35));
        painter.rect_stroke(rect, corner, Stroke::new(2.0, accent), StrokeKind::Inside);
    }
    let color = if focused {
        Color32::WHITE
    } else {
        Color32::from_gray(215)
    };
    let text = |at: Pos2, text: &str, size: f32, color: Color32| {
        painter.text(
            at,
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(size * scale),
            color,
        );
    };
    let settled = delay.abs() < 0.05;
    match index {
        0 => text(rect.center(), "−", 30.0, color),
        2 => text(rect.center(), "+", 30.0, color),
        1 => {
            let tint = if settled { color } else { GOLD };
            text(
                rect.center() - vec2(0.0, 7.0 * scale),
                &seconds(delay),
                22.0,
                tint,
            );
            let direction = if settled {
                "in step"
            } else if delay < 0.0 {
                "earlier"
            } else {
                "later"
            };
            let below = rect.center() + vec2(0.0, 14.0 * scale);
            text(below, direction, 12.0, Color32::from_gray(140));
        }
        3 => text(rect.center(), "Reset", 18.0, color),
        _ => text(rect.center(), "Done", 18.0, color),
    }
}

#[cfg(test)]
mod tests;
