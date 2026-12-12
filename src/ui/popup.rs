mod drive;
mod folder;
mod item;
mod stage;

use egui::{FontId, RichText, Sense, Ui, pos2, vec2};

use crate::files::entries::{self, Entry};
use crate::input::Input;
use crate::ui::widgets::{self, Highlight, Icon, Marquee, OPTION_TILE};

pub use self::drive::DrivePopup;
pub use self::folder::{FolderAction, FolderPopup};
pub use self::item::{FileFacts, ItemAction, ItemPopup, Subject};
pub use self::stage::{StageAction, StagePopup};

const WIDTH: f32 = 360.0;
const COLS: usize = 3;
const OPTION_GAP: f32 = 10.0;
const FADE_SECONDS: f32 = 0.12;
const BACKDROP: egui::Color32 = egui::Color32::from_black_alpha(190);

#[expect(clippy::disallowed_methods)]
pub fn dimmed(id: egui::Id) -> egui::Modal {
    egui::Modal::new(id).backdrop_color(BACKDROP)
}

pub enum Header<'a> {
    One(&'a Entry, String, Option<egui::TextureHandle>),
    Many(usize, String),
}

#[derive(Clone, Copy)]
pub enum Outcome<A> {
    Stay,
    Close,
    Run(A),
}

trait Choice: Copy {
    fn option(self) -> (Icon, &'static str);

    fn danger(self) -> bool {
        false
    }
}

struct Menu<A> {
    actions: Vec<A>,
    enabled: Vec<bool>,
    selected: usize,
    cols: usize,
    follow: bool,
}

impl<A: Choice> Menu<A> {
    fn new(actions: Vec<A>) -> Self {
        let enabled = vec![true; actions.len()];
        Self::with(actions, enabled)
    }

    fn with(actions: Vec<A>, enabled: Vec<bool>) -> Self {
        Self {
            selected: enabled.iter().position(|&on| on).unwrap_or(0),
            actions,
            enabled,
            cols: COLS,
            follow: true,
        }
    }

    fn selected(&self) -> A {
        self.actions[self.selected]
    }

    fn selected_enabled(&self) -> bool {
        self.enabled[self.selected]
    }

    fn handle(&mut self, input: Input) -> Option<A> {
        self.follow = true;
        let (last, cols) = (self.actions.len() - 1, self.cols);
        match input {
            Input::Left => self.selected = self.selected.saturating_sub(1),
            Input::Right => self.selected = (self.selected + 1).min(last),
            Input::Up if self.selected >= cols => self.selected -= cols,
            Input::Down if self.selected / cols < last / cols => {
                self.selected = (self.selected + cols).min(last);
            }
            Input::Confirm if self.selected_enabled() => return Some(self.selected()),
            _ => {}
        }
        None
    }

    fn show(&mut self, ui: &mut Ui, prompt: Option<egui::Rect>, room: egui::Vec2) -> Option<A> {
        let cols = columns(self.actions.len(), room, ui.spacing().item_spacing.y);
        if cols != self.cols {
            self.cols = cols;
            self.follow = true;
            ui.ctx().request_repaint();
        }
        let follow = std::mem::take(&mut self.follow);
        let tiles: Vec<_> = self
            .actions
            .iter()
            .zip(&self.enabled)
            .enumerate()
            .map(|(i, (&action, &enabled))| Tile {
                option: action.option(),
                highlighted: i == self.selected,
                danger: action.danger(),
                enabled,
            })
            .collect();
        let clicked = option_grid(ui, &tiles, cols, follow, prompt)?;
        self.selected = clicked;
        self.selected_enabled().then(|| self.selected())
    }
}

fn columns(count: usize, room: egui::Vec2, spacing: f32) -> usize {
    let fit = |space: f32, pitch: f32| (((space + OPTION_GAP) / pitch).floor() as usize).max(1);
    let rows = fit(room.y, OPTION_TILE.y + OPTION_GAP + spacing);
    let widest = fit(room.x, OPTION_TILE.x + OPTION_GAP).max(COLS);
    count.div_ceil(rows).clamp(COLS, widest)
}

fn grid_width(cols: usize) -> f32 {
    cols as f32 * OPTION_TILE.x + (cols - 1) as f32 * OPTION_GAP
}

fn modal(
    ctx: &egui::Context,
    id: egui::Id,
    help: &str,
    cols: usize,
    contents: impl FnOnce(&mut Ui, egui::Vec2),
) -> bool {
    let frame = egui::Frame::popup(&ctx.global_style());
    let available = ctx.content_rect().size() - frame.total_margin().sum() - vec2(16.0, 16.0);
    let response = dimmed(id).frame(frame).show(ctx, |ui| {
        ui.set_width(grid_width(cols).max(WIDTH).min(available.x).max(1.0));
        let footer = ui.text_style_height(&egui::TextStyle::Small)
            + 12.0
            + ui.spacing().item_spacing.y * 2.0;
        let height = (available.y - footer).max(1.0);
        egui::ScrollArea::vertical()
            .id_salt(id.with("contents"))
            .max_height(height)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.vertical_centered(|ui| contents(ui, vec2(available.x, height)));
            });
        ui.vertical_centered(|ui| hint(ui, help));
    });
    response.backdrop_response.clicked()
}

fn below(ui: &Ui, top: f32, room: egui::Vec2) -> egui::Vec2 {
    room - vec2(0.0, ui.cursor().top() - top)
}

fn draw_header(ui: &mut Ui, header: &Header) {
    let (title, detail) = match header {
        Header::One(entry, detail, thumbnail) => {
            widgets::tile(
                ui,
                widgets::TILE.x,
                entry,
                Highlight::None,
                None,
                thumbnail.as_ref(),
                false,
            );
            (entry.name.clone(), detail)
        }
        Header::Many(count, detail) => {
            widgets::stack(ui);
            (entries::items(*count), detail)
        }
    };
    let fade = ui.visuals().window_fill;
    let strong = ui.visuals().strong_text_color();
    let weak = ui.visuals().weak_text_color();
    ui.add(
        Marquee::new(&title, FontId::proportional(20.0), strong, fade)
            .center_when_it_fits()
            .salt("title"),
    );
    ui.add(
        Marquee::new(detail.as_str(), widgets::body(ui), weak, fade)
            .center_when_it_fits()
            .salt("detail"),
    );
    ui.add_space(14.0);
}

fn hint(ui: &mut Ui, text: &str) {
    ui.add_space(12.0);
    ui.label(RichText::new(text).small().weak());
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
