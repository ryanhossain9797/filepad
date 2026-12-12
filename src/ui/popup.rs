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
    selected: usize,
    follow: bool,
}

impl<A: Choice> Menu<A> {
    fn new(actions: Vec<A>) -> Self {
        Self {
            actions,
            selected: 0,
            follow: true,
        }
    }

    fn selected(&self) -> A {
        self.actions[self.selected]
    }

    fn handle(&mut self, input: Input) -> Option<A> {
        self.follow = true;
        let last = self.actions.len() - 1;
        match input {
            Input::Left => self.selected = self.selected.saturating_sub(1),
            Input::Right => self.selected = (self.selected + 1).min(last),
            Input::Up if self.selected >= COLS => self.selected -= COLS,
            Input::Down if self.selected / COLS < last / COLS => {
                self.selected = (self.selected + COLS).min(last);
            }
            Input::Confirm => return Some(self.selected()),
            _ => {}
        }
        None
    }

    fn show(&mut self, ui: &mut Ui, prompt: Option<egui::Rect>) -> Option<A> {
        let follow = std::mem::take(&mut self.follow);
        let options: Vec<_> = self
            .actions
            .iter()
            .enumerate()
            .map(|(i, &action)| (action.option(), i == self.selected, action.danger()))
            .collect();
        let clicked = option_grid(ui, &options, follow, prompt)?;
        self.selected = clicked;
        Some(self.selected())
    }
}

fn modal(ctx: &egui::Context, id: egui::Id, help: &str, contents: impl FnOnce(&mut Ui)) -> bool {
    let frame = egui::Frame::popup(&ctx.global_style());
    let available = ctx.content_rect().size() - frame.total_margin().sum() - vec2(16.0, 16.0);
    let response = dimmed(id).frame(frame).show(ctx, |ui| {
        ui.set_width(WIDTH.min(available.x).max(1.0));
        let footer = ui.text_style_height(&egui::TextStyle::Small)
            + 12.0
            + ui.spacing().item_spacing.y * 2.0;
        egui::ScrollArea::vertical()
            .id_salt(id.with("contents"))
            .max_height((available.y - footer).max(1.0))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.vertical_centered(contents);
            });
        ui.vertical_centered(|ui| hint(ui, help));
    });
    response.backdrop_response.clicked()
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

fn option_grid(
    ui: &mut Ui,
    options: &[((Icon, &str), bool, bool)],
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
    let grid_width = ui.available_width().min(WIDTH);
    let tile_width = OPTION_TILE
        .x
        .min(((grid_width - (COLS - 1) as f32 * OPTION_GAP) / COLS as f32).max(1.0));
    let mut clicked = None;
    for (row, chunk) in options.chunks(COLS).enumerate() {
        let (rect, _) = ui.allocate_exact_size(vec2(grid_width, OPTION_TILE.y), Sense::hover());
        let width = COLS as f32 * tile_width + (COLS - 1) as f32 * OPTION_GAP;
        let left = rect.center().x - width / 2.0;
        for (col, &(option, highlighted, danger)) in chunk.iter().enumerate() {
            let tile = egui::Rect::from_min_size(
                pos2(left + col as f32 * (tile_width + OPTION_GAP), rect.top()),
                vec2(tile_width, OPTION_TILE.y),
            );
            let index = row * COLS + col;
            let id = ui.scope_id().with(("popup-option", index));
            let response = widgets::option_tile(ui, tile, id, option, highlighted, danger);
            if highlighted {
                focused = prompt.map_or(tile, |prompt| prompt.union(tile));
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
        if (row + 1) * COLS < options.len() {
            ui.add_space(OPTION_GAP);
        }
    }
    ui.ctx()
        .data_mut(|data| data.insert_temp(focus_id, (viewport, focused, pending)));
    clicked
}
