use std::sync::Arc;
use std::time::Duration;

use egui::{Color32, FontId, Galley, Rect, Response, Sense, Ui, pos2, vec2};

#[cfg(test)]
mod tests;

const PAUSE: f32 = 1.5;
const SPEED: f32 = 40.0;
const FADE: f32 = 18.0;
const FADE_STEPS: usize = 6;
const FRAME: f32 = 1.0 / 60.0;

fn distance(text: f32, avail: f32) -> f32 {
    (text - avail).max(0.0)
}

fn cycle(distance: f32) -> f32 {
    2.0 * PAUSE + distance / SPEED
}

fn offset(elapsed: f32, distance: f32) -> f32 {
    if distance <= 0.0 {
        return 0.0;
    }
    let scroll = distance / SPEED;
    let t = elapsed % cycle(distance);
    if t < PAUSE {
        0.0
    } else if t < PAUSE + scroll {
        (t - PAUSE) * SPEED
    } else {
        distance
    }
}

fn wake(elapsed: f32, distance: f32) -> Duration {
    if distance <= 0.0 {
        return Duration::ZERO;
    }
    let scroll = distance / SPEED;
    let t = elapsed % cycle(distance);
    let left = if t < PAUSE {
        PAUSE - t
    } else if t < PAUSE + scroll {
        FRAME
    } else {
        cycle(distance) - t
    };
    Duration::from_secs_f32(left.max(0.0))
}

pub fn measure(ui: &Ui, text: &str, font: &FontId, color: Color32) -> f32 {
    ui.fonts_mut(|f| f.layout_no_wrap(text.to_owned(), font.clone(), color))
        .size()
        .x
}

pub fn body(ui: &Ui) -> FontId {
    ui.style().text_styles[&egui::TextStyle::Body].clone()
}

pub struct Marquee<'a> {
    text: &'a str,
    font: FontId,
    color: Color32,
    fade: Color32,
    width: Option<f32>,
    center: bool,
    salt: Option<&'static str>,
    show_end: bool,
}

impl<'a> Marquee<'a> {
    pub fn new(text: &'a str, font: FontId, color: Color32, fade: Color32) -> Self {
        Self {
            text,
            font,
            color,
            fade,
            width: None,
            center: false,
            salt: None,
            show_end: false,
        }
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width.max(1.0));
        self
    }

    pub fn center_when_it_fits(mut self) -> Self {
        self.center = true;
        self
    }

    pub fn salt(mut self, salt: &'static str) -> Self {
        self.salt = Some(salt);
        self
    }

    pub fn show_end(mut self) -> Self {
        self.show_end = true;
        self
    }

    fn draw(self, ui: &Ui, rect: Rect, width: f32, galley: Arc<Galley>, id: egui::Id) {
        let span = distance(galley.size().x, width);
        let shift = if self.show_end {
            span
        } else {
            let now = ui.input(|i| i.time) as f32;
            let id = id.with(("marquee", self.salt));
            let text = egui::util::hash(self.text);
            let started = match ui.data(|d| d.get_temp::<(u64, f32)>(id)) {
                Some((shown, started)) if shown == text => started,
                _ => {
                    ui.data_mut(|d| d.insert_temp(id, (text, now)));
                    now
                }
            };
            let elapsed = (now - started).max(0.0);
            let shift = offset(elapsed, span);
            if span > 0.0 {
                ui.ctx().request_repaint_after(wake(elapsed, span));
            }
            shift
        };

        let mut painter = ui.painter_at(rect);
        painter.set_clip_rect(rect);
        let y = rect.center().y - galley.rect.height() * 0.5 - galley.rect.min.y;
        let x = match (span, self.center) {
            (0.0, true) => rect.center().x - galley.size().x * 0.5,
            _ => rect.min.x - shift,
        };
        painter.galley(pos2(x, y), galley, self.color);

        if span > 0.0 {
            self.fade_edges(ui, rect, shift, span);
        }
    }

    fn fade_edges(self, ui: &Ui, rect: Rect, shift: f32, span: f32) {
        let step = FADE / FADE_STEPS as f32;
        let size = vec2(step + 0.5, rect.height());
        for i in 0..FADE_STEPS {
            let left = 1.0 - i as f32 / FADE_STEPS as f32;
            let color = Color32::from_rgba_unmultiplied(
                self.fade.r(),
                self.fade.g(),
                self.fade.b(),
                (left * f32::from(self.fade.a())) as u8,
            );
            if shift > 0.0 {
                let x = rect.min.x + i as f32 * step;
                ui.painter().rect_filled(
                    Rect::from_min_size(pos2(x, rect.min.y), size),
                    0.0,
                    color,
                );
            }
            if shift < span {
                let x = rect.max.x - (i + 1) as f32 * step;
                ui.painter().rect_filled(
                    Rect::from_min_size(pos2(x, rect.min.y), size),
                    0.0,
                    color,
                );
            }
        }
    }
}

impl egui::Widget for Marquee<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let width = self.width.unwrap_or(ui.available_width()).max(1.0);
        let galley: Arc<Galley> =
            ui.fonts_mut(|f| f.layout_no_wrap(self.text.to_owned(), self.font.clone(), self.color));
        let (rect, response) =
            ui.allocate_exact_size(vec2(width, galley.size().y.max(1.0)), Sense::hover());
        if ui.is_rect_visible(rect) {
            self.draw(ui, rect, width, galley, response.id);
        }
        response
    }
}
