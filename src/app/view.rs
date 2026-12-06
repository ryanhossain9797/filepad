use egui::{Color32, FontId, Ui, Vec2, vec2};

use super::actions::Tile;
use super::{Filepad, Focus, GAP, Screen};
use crate::files::entries::{self, Entry, Kind};
use crate::files::ops;
use crate::files::trash;
use crate::ui::widgets::{self, Highlight, Marquee, TILE};

impl Filepad {
    pub(super) fn top_bar(&self, ui: &mut Ui) {
        let (name, detail) = self.highlighted();
        egui::Panel::top("path")
            .frame(widgets::card(ui))
            .show_separator_line(false)
            .show(ui, |ui| {
                let fade = widgets::card_fill(ui.visuals());
                let weak = ui.visuals().weak_text_color();
                let strong = ui.visuals().strong_text_color();
                ui.add_space(6.0);
                let path = if self.shows_trash() {
                    "Trash".to_owned()
                } else if self.shows_settings() {
                    "Settings".to_owned()
                } else {
                    self.shown_path().display().to_string()
                };
                ui.add(
                    Marquee::new(&path, FontId::proportional(15.0), weak, fade)
                        .show_end()
                        .salt("path"),
                );
                let room = ui.available_width();
                let font = FontId::proportional(22.0);
                let name_width = widgets::measure(ui, &name, &font, strong).min(room * 0.55);
                ui.horizontal(|ui| {
                    ui.add(
                        Marquee::new(&name, font, strong, fade)
                            .width(name_width)
                            .center_when_it_fits()
                            .salt("name"),
                    );
                    ui.add_space(8.0);
                    self.status_lines(ui, &detail, fade);
                });
                ui.add_space(6.0);
            });
    }

    pub(super) fn highlighted(&self) -> (String, String) {
        match self.focus {
            Focus::Grid if self.loading().is_some() => ("Loading…".to_owned(), String::new()),
            Focus::Grid => match self.tile(self.grid_sel) {
                Some(Tile::Entry(e)) => (e.name.clone(), self.detail(e)),
                Some(Tile::Action(action)) => self.action_detail(action),
                None => (String::new(), String::new()),
            },
            Focus::Sidebar => self.sidebar_highlighted(),
        }
    }

    pub(super) fn status_lines(&self, ui: &mut Ui, detail: &str, fade: Color32) {
        if let Some(notice) = &self.notice {
            let color = widgets::notice_color(ui, notice.is_error);
            ui.add(Marquee::new(&notice.text, widgets::body(ui), color, fade).salt("notice"));
        } else {
            let weak = ui.visuals().weak_text_color();
            ui.add(Marquee::new(detail, widgets::body(ui), weak, fade).salt("detail"));
        }
    }

    fn grid_clicks(
        &mut self,
        [clicked, double_clicked, right_clicked]: [Option<usize>; 3],
        ctx: &egui::Context,
    ) {
        if matches!(self.screen, Screen::App(_)) {
            return;
        }
        if self.click_drops_move(clicked.or(double_clicked).or(right_clicked).is_some()) {
            return;
        }
        if let Some(i) = clicked.or(double_clicked).or(right_clicked) {
            self.notice = None;
            self.focus = Focus::Grid;
            self.select(i);
        }
        if self.select_mode {
            if let Some(i) = clicked.or(double_clicked) {
                self.activate(i, ctx);
            }
        } else if let Some(i) = clicked
            && self.entry_at(i).is_none_or(|entry| {
                entry.kind == Kind::Parent || (entry.kind == Kind::Folder && !self.in_trash())
            })
        {
            self.activate(i, ctx);
        }
        if right_clicked.is_some() {
            self.open_popup();
        }
    }

    pub(super) fn grid(&mut self, ui: &mut Ui) {
        egui::CentralPanel::default_margins()
            .frame(widgets::card(ui))
            .show(ui, |ui| {
                if self.loading().is_some() {
                    ui.centered_and_justified(|ui| ui.add(egui::Spinner::new().size(32.0)));
                    return;
                }
                self.thumbnails.begin(&self.cwd);
                ui.spacing_mut().item_spacing = vec2(GAP, GAP);
                let width = ui.available_width() - ui.spacing().scroll.bar_width;
                let cols = (((width + GAP) / (TILE.x + GAP)).floor() as usize).max(1);
                if cols != self.cols {
                    self.cols = cols;
                    self.scroll_to_sel = true;
                }
                let layout = self.layout();
                let rows = layout.rows();

                let viewport_height = ui.available_height();
                if (viewport_height - self.viewport_height).abs() > 0.5 {
                    self.viewport_height = viewport_height;
                    self.scroll_to_sel = true;
                }

                if ui.input(|i| i.smooth_scroll_delta != Vec2::ZERO || i.pointer.any_pressed()) {
                    self.landing = false;
                }
                let scroll_selected = std::mem::take(&mut self.scroll_to_sel) && !self.landing;
                let mut area = egui::ScrollArea::vertical().auto_shrink(false);
                let landing = self.landing.then(|| {
                    let bottom = (layout.row(self.grid_sel) + 1) as f32 * (TILE.y + GAP) - GAP;
                    (bottom - viewport_height).max(0.0)
                });
                if let Some(offset) = landing {
                    area = area.vertical_scroll_offset(offset);
                }
                let (mut clicked, mut double_clicked, mut right_clicked) = (None, None, None);
                let output = area.show_rows(ui, TILE.y, rows, |ui, row_range| {
                    if scroll_selected {
                        let top = ui.max_rect().top()
                            + (layout.row(self.grid_sel) as f32 - row_range.start as f32)
                                * (TILE.y + GAP);
                        let rect =
                            egui::Rect::from_min_size(egui::pos2(ui.max_rect().left(), top), TILE);
                        ui.scroll_to_rect_animation(
                            rect,
                            None,
                            egui::style::ScrollAnimation::none(),
                        );
                    }
                    for row in row_range {
                        ui.horizontal(|ui| {
                            for i in layout.items(row) {
                                let highlight = match (i == self.grid_sel, self.focus) {
                                    (true, Focus::Grid) => Highlight::Focused,
                                    (true, _) => Highlight::Remembered,
                                    (false, _) => Highlight::None,
                                };
                                let response = match self.tile(i) {
                                    Some(Tile::Entry(entry)) => {
                                        let check = (self.select_mode
                                            && entry.kind != Kind::Parent)
                                            .then(|| self.selected.contains(&entry.path));
                                        let thumbnail = (!self.in_trash())
                                            .then(|| self.thumbnails.get(entry))
                                            .flatten();
                                        widgets::tile(
                                            ui,
                                            entry,
                                            highlight,
                                            check,
                                            thumbnail.as_ref(),
                                        )
                                    }
                                    Some(Tile::Action(action)) => {
                                        let (icon, label, enabled) = self.action_option(action);
                                        widgets::action_tile(ui, (icon, &label), highlight, enabled)
                                    }
                                    None => continue,
                                };
                                if response.double_clicked() {
                                    double_clicked = Some(i);
                                } else if response.clicked() {
                                    clicked = Some(i);
                                } else if response.secondary_clicked() {
                                    right_clicked = Some(i);
                                }
                            }
                        });
                    }
                });
                if landing
                    .is_some_and(|offset| (output.state.clamped_offset().y - offset).abs() > 0.5)
                {
                    ui.ctx().request_repaint();
                }

                self.thumbnails.end();
                self.grid_clicks([clicked, double_clicked, right_clicked], ui.ctx());
            });
    }
}

impl Filepad {
    pub(super) fn detail(&self, entry: &Entry) -> String {
        let kind = match entry.kind {
            Kind::Parent => return entry.path.display().to_string(),
            Kind::Folder => "Folder".to_owned(),
            Kind::File if self.runs(entry) => {
                format!("{} · executable", entries::format_size(entry.size))
            }
            Kind::File => entries::format_size(entry.size),
        };
        let from = self
            .trashed()
            .iter()
            .find(|item| trash::key(item) == entry.path);
        match from {
            Some(item) => format!("{kind} · from {}", item.original_parent.display()),
            None => kind,
        }
    }

    fn runs(&self, entry: &Entry) -> bool {
        if !entry.executable {
            return false;
        }
        let mut cache = self.runnable.borrow_mut();
        match &*cache {
            Some((path, modified, runs)) if *path == entry.path && *modified == entry.modified => {
                *runs
            }
            _ => {
                let runs = ops::runnable_contents(&entry.path);
                *cache = Some((entry.path.clone(), entry.modified, runs));
                runs
            }
        }
    }
}
