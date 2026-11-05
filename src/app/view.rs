use egui::{Align, Color32, FontId, RichText, Ui, Vec2, ViewportCommand, vec2};

use super::actions::Tile;
use super::{Filepad, Focus, GAP, Overlay, SIDEBAR_WIDTH, VERSION};
use crate::files::entries::{self, Entry, Kind};
use crate::files::trash;
use crate::ui::popup::ZoomPopup;
use crate::ui::widgets::{self, Highlight, Icon, Marquee, TILE};

impl Filepad {
    pub(super) fn top_bar(&self, ui: &mut Ui) {
        let (name, detail) = self.highlighted();
        let mut clicked = None;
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
                    clicked = self.status_lines(ui, &detail, fade);
                });
                ui.add_space(6.0);
            });
        if let Some(index) = clicked {
            self.run_job_control(index);
        }
    }

    pub(super) fn highlighted(&self) -> (String, String) {
        match self.focus {
            Focus::Grid if self.loading().is_some() => ("Loading…".to_owned(), String::new()),
            Focus::Jobs if self.job_sel == 1 => (
                "Cancel all".to_owned(),
                "A stops the running job and drops the queued ones".to_owned(),
            ),
            Focus::Jobs => (
                "Cancel".to_owned(),
                "A stops the running job and removes what it partly wrote".to_owned(),
            ),
            Focus::Grid => match self.tile(self.grid_sel) {
                Some(Tile::Entry(e)) => (e.name.clone(), self.detail(e)),
                Some(Tile::Action(action)) => self.action_detail(action),
                None => (String::new(), String::new()),
            },
            Focus::Sidebar => match self.sidebar_row(self.sidebar_sel) {
                SidebarRow::Place(i) => {
                    let place = &self.places[i];
                    let detail = if place.trash {
                        "What you moved to Trash, to restore or delete forever".to_owned()
                    } else {
                        place.path.display().to_string()
                    };
                    (place.label.to_owned(), detail)
                }
                SidebarRow::Volume(i) => {
                    let volume = &self.storage.volumes()[i];
                    let detail = if self.storage.is_releasing(&volume.id) {
                        "Removing safely…".to_owned()
                    } else if self.storage.is_mounting(&volume.id) {
                        "Mounting this drive…".to_owned()
                    } else {
                        let opens = volume.mount.as_ref().map_or_else(
                            || "A mounts and opens this drive".to_owned(),
                            |path| path.display().to_string(),
                        );
                        format!("{opens} · Start: Remove safely")
                    };
                    (volume.label.clone(), detail)
                }
                SidebarRow::Select if self.select_mode => (
                    self.select_label(),
                    "A ticks items in the grid, Start acts on them. A here or B turns it off"
                        .to_owned(),
                ),
                SidebarRow::Select => (
                    self.select_label(),
                    "Tick several items, then press Start to act on all of them".to_owned(),
                ),
                SidebarRow::Hidden => (
                    "Hidden files".to_owned(),
                    if self.settings.show_hidden {
                        "Shown, dimmed. A hides them".to_owned()
                    } else {
                        "Hidden. A shows them".to_owned()
                    },
                ),
                SidebarRow::Exit => ("Exit".to_owned(), "Close Filepad".to_owned()),
                SidebarRow::Zoom => (
                    format!("Zoom {}%", self.scale.percent()),
                    "Make everything smaller or larger on this display".to_owned(),
                ),
            },
        }
    }

    pub(super) fn status_lines(&self, ui: &mut Ui, detail: &str, fade: Color32) -> Option<usize> {
        let mut clicked = None;
        let status = self.jobs.status();
        let strong = ui.visuals().strong_text_color();
        let weak = ui.visuals().weak_text_color();
        if let Some(status) = &status {
            match status.fraction {
                Some(fraction) => {
                    ui.add(
                        egui::ProgressBar::new(fraction)
                            .desired_width(160.0)
                            .show_percentage(),
                    );
                }
                None => {
                    ui.add(egui::Spinner::new().size(14.0));
                }
            }
            ui.add_space(8.0);
            let focused = self.focus == Focus::Jobs;
            let mut controls = vec![(0, "Cancel")];
            if self.jobs.queued() > 0 {
                controls.push((1, "Cancel all"));
            }
            for (index, label) in controls {
                let highlighted = focused && self.job_sel == index;
                if widgets::bar_button(ui, (Icon::Clear, label), highlighted).clicked() {
                    clicked = Some(index);
                }
            }
            ui.add_space(8.0);
            ui.add(Marquee::new(&status.text, widgets::body(ui), strong, fade).salt("job"));
        }
        match &self.notice {
            Some(notice) => {
                let color = widgets::notice_color(ui, notice.is_error);
                ui.add(Marquee::new(&notice.text, widgets::body(ui), color, fade).salt("notice"));
            }
            None if status.is_none() => {
                ui.add(Marquee::new(detail, widgets::body(ui), weak, fade).salt("detail"));
            }
            None => {}
        }
        clicked
    }

    pub(super) fn sidebar_rows(&self) -> usize {
        self.places.len() + self.storage.volumes().len() + 4
    }

    pub(super) fn sidebar_row(&self, index: usize) -> SidebarRow {
        if index < self.places.len() {
            return SidebarRow::Place(index);
        }
        let index = index - self.places.len();
        match index.checked_sub(self.storage.volumes().len()) {
            None => SidebarRow::Volume(index),
            Some(0) => SidebarRow::Select,
            Some(1) => SidebarRow::Hidden,
            Some(2) => SidebarRow::Zoom,
            Some(_) => SidebarRow::Exit,
        }
    }

    fn sidebar_clicks(&mut self, clicked: Option<usize>, menu: Option<usize>, ctx: &egui::Context) {
        for (i, menu) in [(clicked, false), (menu, true)]
            .into_iter()
            .filter_map(|(row, menu)| Some((row?, menu)))
        {
            self.notice = None;
            self.focus = Focus::Sidebar;
            self.sidebar_sel = i;
            if menu {
                self.open_drive_popup(i);
            } else {
                self.run_sidebar(i, ctx);
            }
        }
    }

    fn grid_clicks(
        &mut self,
        [clicked, double_clicked, right_clicked]: [Option<usize>; 3],
        ctx: &egui::Context,
    ) {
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
                entry.kind == Kind::Parent || (entry.kind == Kind::Folder && self.trash.is_none())
            })
        {
            self.activate(i, ctx);
        }
        if right_clicked.is_some() {
            self.open_popup();
        }
    }

    fn volume_label(&self, volume: &crate::platform::storage::Volume) -> String {
        if self.storage.is_releasing(&volume.id) {
            format!("{} · Removing…", volume.label)
        } else if self.storage.is_mounting(&volume.id) {
            format!("{} · Mounting…", volume.label)
        } else {
            volume.label.clone()
        }
    }

    fn select_label(&self) -> String {
        if self.select_mode {
            format!("{} selected", self.selected.len())
        } else {
            "Select".to_owned()
        }
    }

    pub(super) fn run_sidebar(&mut self, index: usize, ctx: &egui::Context) {
        match self.sidebar_row(index) {
            SidebarRow::Place(i) if self.places[i].trash => self.open_trash(),
            SidebarRow::Place(i) => {
                let path = self.places[i].path.clone();
                self.open(path, None);
            }
            SidebarRow::Volume(i) => self.open_volume(i),
            SidebarRow::Select => self.toggle_select_mode(),
            SidebarRow::Hidden => self.toggle_hidden(),
            SidebarRow::Zoom => self.show_overlay(Overlay::Zoom(ZoomPopup::new())),
            SidebarRow::Exit => ctx.send_viewport_cmd(ViewportCommand::Close),
        }
    }

    pub(super) fn sidebar(&mut self, ui: &mut Ui) {
        let highlighted = |row: usize| self.focus == Focus::Sidebar && self.sidebar_sel == row;
        let first_toggle = self.places.len() + self.storage.volumes().len();
        let mut clicked = None;
        let mut menu = None;

        let selection = (
            self.focus,
            self.sidebar_sel,
            self.scale.percent(),
            ui.available_size(),
        );
        let id = egui::Id::unique("sidebar-selection");
        let scroll_selected = ui.ctx().data_mut(|data| {
            let previous = data.get_temp::<(Focus, usize, u16, egui::Vec2)>(id);
            data.insert_temp(id, selection);
            previous != Some(selection)
        });
        let mut row = |index: usize, response: egui::Response| {
            if scroll_selected && highlighted(index) {
                response.scroll_to_me(Some(Align::Center));
            }
            if response.clicked() {
                clicked = Some(index);
            }
        };

        egui::Panel::left("sidebar")
            .exact_size(SIDEBAR_WIDTH.min((ui.available_width() - TILE.x - GAP * 3.0).max(96.0)))
            .resizable(false)
            .frame(widgets::card(ui))
            .show_separator_line(false)
            .show(ui, |ui| {
                let height = ui.available_height();
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        let top = ui.cursor().top();
                        ui.add_space(8.0);
                        for (i, place) in self.places.iter().enumerate() {
                            row(i, widgets::sidebar_row(ui, place.label, highlighted(i)));
                        }
                        if !self.storage.volumes().is_empty() {
                            ui.separator();
                            for (i, volume) in self.storage.volumes().iter().enumerate() {
                                let index = self.places.len() + i;
                                let label = self.volume_label(volume);
                                let response =
                                    widgets::sidebar_menu_row(ui, &label, highlighted(index));
                                if response.secondary_clicked() {
                                    menu = Some(index);
                                }
                                row(index, response);
                            }
                        }
                        let footer = 4.0
                            * (widgets::SIDEBAR_ROW_HEIGHT + ui.spacing().item_spacing.y)
                            + ui.text_style_height(&egui::TextStyle::Body)
                            + 16.0;
                        ui.add_space((height - (ui.cursor().top() - top) - footer).max(8.0));
                        row(
                            first_toggle,
                            widgets::sidebar_toggle(
                                ui,
                                &self.select_label(),
                                self.select_mode,
                                highlighted(first_toggle),
                            ),
                        );
                        let hidden = first_toggle + 1;
                        row(
                            hidden,
                            widgets::sidebar_toggle(
                                ui,
                                "Hidden files",
                                self.settings.show_hidden,
                                highlighted(hidden),
                            ),
                        );
                        let zoom = first_toggle + 2;
                        row(
                            zoom,
                            widgets::sidebar_row(
                                ui,
                                &format!("Zoom {}%", self.scale.percent()),
                                highlighted(zoom),
                            ),
                        );
                        let exit = first_toggle + 3;
                        row(exit, widgets::sidebar_row(ui, "Exit", highlighted(exit)));
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.add_space(14.0);
                            ui.label(RichText::new(VERSION).small().weak());
                        });
                    });
            });

        self.sidebar_clicks(clicked, menu, ui.ctx());
    }

    pub(super) fn grid(&mut self, ui: &mut Ui) {
        egui::CentralPanel::default_margins()
            .frame(widgets::card(ui))
            .show(ui, |ui| {
                if self.loading().is_some() {
                    ui.centered_and_justified(|ui| ui.add(egui::Spinner::new().size(32.0)));
                    return;
                }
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
                                        widgets::tile(ui, entry, highlight, check)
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

                self.grid_clicks([clicked, double_clicked, right_clicked], ui.ctx());
            });
    }
}

impl Filepad {
    pub(super) fn detail(&self, entry: &Entry) -> String {
        let kind = match entry.kind {
            Kind::Parent => return entry.path.display().to_string(),
            Kind::Folder => "Folder".to_owned(),
            Kind::File => entries::format_size(entry.size),
        };
        let from = self
            .trash
            .iter()
            .flatten()
            .find(|item| trash::key(item) == entry.path);
        match from {
            Some(item) => format!("{kind} · from {}", item.original_parent.display()),
            None => kind,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SidebarRow {
    Place(usize),
    Volume(usize),
    Select,
    Hidden,
    Zoom,
    Exit,
}
