use egui::{Align2, CornerRadius, FontId, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use super::layout::{COLUMNS, Cap, KEY_ROWS, KEYS};
use super::{Keyboard, Meta, Press, Slot};

const ROW: f32 = 0.78;
const META_ROW: f32 = 0.62;
const GAP: f32 = 0.08;
const PAD: f32 = 0.15;
const HEIGHT: f32 = META_ROW + KEY_ROWS as f32 * ROW + 2.0 * PAD + GAP;
const SCREEN_SHARE: f32 = 0.46;
const SIDE: f32 = 8.0;

pub fn height(width: f32, screen_height: f32) -> f32 {
    unit(width, screen_height) * HEIGHT
}

fn unit(width: f32, screen_height: f32) -> f32 {
    ((width - 2.0 * SIDE) / COLUMNS).min(screen_height * SCREEN_SHARE / HEIGHT)
}

impl Keyboard {
    pub fn show(
        &mut self,
        ui: &Ui,
        screen_height: f32,
        focused: bool,
        enabled: impl Fn(Meta) -> bool,
    ) -> Option<Press> {
        let area = ui.available_rect_before_wrap();
        let u = unit(area.width(), screen_height);
        let left = area.center().x - COLUMNS * u / 2.0;
        let top = area.bottom() - HEIGHT * u;
        let row_top =
            |row: usize| top + PAD * u + META_ROW * u + GAP * u + (row - 1) as f32 * ROW * u;
        let mut clicked = None;

        let meta_rect =
            Rect::from_min_size(pos2(left, top + PAD * u), vec2(COLUMNS * u, META_ROW * u));
        ui.painter().text(
            pos2(left + GAP * u, meta_rect.center().y),
            Align2::LEFT_CENTER,
            self.status(),
            FontId::proportional(0.26 * u),
            ui.visuals().strong_text_color(),
        );
        for i in 0..self.meta_slots() {
            let (start, end) = self.meta_span(i);
            let rect = Rect::from_min_max(
                pos2(left + start * u, meta_rect.top()),
                pos2(left + end * u, meta_rect.bottom()),
            )
            .shrink(GAP * u / 2.0);
            let action = self.meta_action(i);
            let slot = Slot::Meta(i);
            let state = Look {
                focused: focused && self.focus == slot,
                active: false,
                enabled: enabled(action),
            };
            if paint_key(ui, rect, action.label(), 0.22 * u, state, ("kb-meta", i)) {
                clicked = Some(slot);
            }
        }

        for (i, key) in KEYS.iter().enumerate() {
            let rect = Rect::from_min_size(
                pos2(left + key.x * u, row_top(key.row)),
                vec2(key.width * u, ROW * u),
            )
            .shrink(GAP * u / 2.0);
            let size = match key.cap {
                Cap::Char { .. } => 0.36 * u,
                _ => 0.22 * u,
            };
            let slot = Slot::Key(i);
            let state = Look {
                focused: focused && self.focus == slot,
                active: self.active(key.cap),
                enabled: true,
            };
            if paint_key(ui, rect, &self.legend(key.cap), size, state, ("kb-key", i)) {
                clicked = Some(slot);
            }
            if let Cap::Named { key, .. } = key.cap {
                paint_arrow(ui, rect, key, state);
            }
        }

        let slot = clicked?;
        self.focus = slot;
        if let Slot::Meta(i) = slot
            && !enabled(self.meta_action(i))
        {
            return None;
        }
        self.activate()
    }
}

#[derive(Clone, Copy)]
struct Look {
    focused: bool,
    active: bool,
    enabled: bool,
}

fn paint_key(ui: &Ui, rect: Rect, label: &str, size: f32, look: Look, salt: (&str, usize)) -> bool {
    let response = ui.interact(rect, ui.scope_id().with(salt), Sense::click());
    let visuals = ui.visuals();
    let radius = CornerRadius::same((rect.height() * 0.16) as u8);
    let fill = if look.focused {
        visuals.selection.bg_fill
    } else if look.active {
        visuals.selection.bg_fill.gamma_multiply(0.5)
    } else {
        visuals.widgets.inactive.weak_bg_fill
    };
    let painter = ui.painter();
    painter.rect_filled(rect, radius, fill);
    if look.focused {
        painter.rect_stroke(
            rect,
            radius,
            Stroke::new(2.0, visuals.selection.stroke.color),
            StrokeKind::Inside,
        );
    } else if look.active {
        painter.rect_stroke(
            rect,
            radius,
            Stroke::new(1.5, visuals.selection.stroke.color.gamma_multiply(0.7)),
            StrokeKind::Inside,
        );
    }
    let color = match (look.enabled, look.focused) {
        (false, _) => visuals.weak_text_color(),
        (true, true) => visuals.selection.stroke.color,
        (true, false) => visuals.strong_text_color(),
    };
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(size),
        if look.enabled {
            color
        } else {
            color.gamma_multiply(0.7)
        },
    );
    response.clicked() && look.enabled
}

fn paint_arrow(ui: &Ui, rect: Rect, key: egui::Key, look: Look) {
    let direction = match key {
        egui::Key::ArrowUp => vec2(0.0, -1.0),
        egui::Key::ArrowDown => vec2(0.0, 1.0),
        egui::Key::ArrowLeft => vec2(-1.0, 0.0),
        egui::Key::ArrowRight => vec2(1.0, 0.0),
        _ => return,
    };
    let visuals = ui.visuals();
    let color = if look.focused {
        visuals.selection.stroke.color
    } else {
        visuals.strong_text_color()
    };
    let size = rect.height() * 0.22;
    let side = vec2(-direction.y, direction.x) * size;
    let tip = rect.center() + direction * size;
    let back = rect.center() - direction * size * 0.6;
    ui.painter().add(egui::Shape::convex_polygon(
        vec![tip, back + side, back - side],
        color,
        Stroke::NONE,
    ));
}
