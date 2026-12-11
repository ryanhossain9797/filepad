use super::{
    Player, clock,
    controls::{Action, BUTTONS, Menu},
    engine::{Command, State},
};
use crate::files::file_type::FileType;
use crate::ui::layout::Layout;
use crate::ui::popup;
use crate::ui::widgets::{self, Icon, Marquee};
use egui::{Color32, FontId, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use std::time::Duration;

impl Player {
    pub(super) fn presentation(&mut self, ui: &Ui, screen: Rect, state: State) {
        self.overlay(ui, screen);
        if state.loaded && !state.has_video {
            self.audio_view(ui, screen, state);
            if !state.paused && !state.ended {
                ui.ctx().request_repaint_after(Duration::from_millis(250));
            }
        }
    }

    pub(super) fn audio_view(&self, ui: &Ui, screen: Rect, state: State) {
        let size = screen.height().min(screen.width()).min(300.0) * 0.32;
        egui::Area::new(egui::Id::unique("audio-now-playing"))
            .fixed_pos(pos2(
                screen.left() + 16.0,
                screen.top() + screen.height() * 0.32 - size * 0.5,
            ))
            .show(ui.ctx(), |ui| {
                ui.set_width((screen.width() - 32.0).max(1.0));
                ui.vertical_centered(|ui| {
                    let (art, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
                    widgets::audio_art(ui, art);
                    if !self.controls.bar.visible {
                        ui.add_space(size * 0.15);
                        ui.add(
                            Marquee::new(
                                &self.name,
                                FontId::proportional(14.0),
                                Color32::WHITE,
                                Color32::BLACK,
                            )
                            .center_when_it_fits()
                            .salt("audio-title"),
                        );
                        let status = if state.ended {
                            "Ended"
                        } else if state.paused {
                            "Paused"
                        } else {
                            "Playing"
                        };
                        ui.label(format!("{status} · {}", clock(&state)));
                    }
                });
            });
    }

    pub(super) fn overlay(&mut self, ui: &Ui, screen: Rect) {
        self.dragging_volume = false;
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        let pointer_active = ctx.input(|i| {
            screen.contains(i.pointer.hover_pos().unwrap_or_default())
                && (i.pointer.delta() != egui::Vec2::ZERO
                    || i.pointer.any_pressed()
                    || i.pointer.any_down()
                    || i.smooth_scroll_delta != egui::Vec2::ZERO)
        });
        if pointer_active {
            self.controls.reveal(now);
        }
        if let Some(remaining) = self.controls.tick(now) {
            ctx.request_repaint_after(Duration::from_secs_f64(remaining));
        }
        if !self.controls.bar.visible {
            ctx.set_cursor_icon(egui::CursorIcon::None);
            return;
        }
        if self.controls.menu == Some(Menu::Tracks) {
            self.reload_tracks(false);
        }
        if self.controls.menu == Some(Menu::Sync) {
            self.sync_panel(&ctx, screen);
            return;
        }
        let state = self.engine.state();
        egui::Area::new(egui::Id::unique("player-controls"))
            .anchor(egui::Align2::CENTER_BOTTOM, vec2(0.0, -8.0))
            .order(egui::Order::Foreground)
            .show(&ctx, |ui| {
                egui::Frame::NONE
                    .fill(Color32::from_black_alpha(220))
                    .corner_radius(10)
                    .inner_margin(10)
                    .show(ui, |ui| {
                        ui.set_width((screen.width() - 44.0).clamp(1.0, 960.0));
                        ui.add_enabled_ui(self.controls.menu.is_none(), |ui| self.bar(ui, state));
                    });
            });
        if let Some(menu) = self.controls.menu {
            self.menu(&ctx, menu);
        }
    }

    fn button(index: usize, state: State, fullscreen: bool) -> (Icon, &'static str) {
        match index {
            0 if state.ended => (Icon::Play, "Replay"),
            0 if state.paused => (Icon::Play, "Play"),
            0 => (Icon::Pause, "Pause"),
            1 => (Icon::Volume, "Volume"),
            2 => (Icon::Tracks, "Tracks"),
            3 => (
                Icon::Fullscreen,
                if fullscreen {
                    "Leave fullscreen"
                } else {
                    "Fullscreen"
                },
            ),
            _ => (Icon::Hide, "Hide"),
        }
    }

    fn bar(&mut self, ui: &mut Ui, state: State) {
        let fullscreen = ui.input(|i| i.viewport().fullscreen.unwrap_or(false));
        let compact = ui.available_width() < 500.0;
        let time = clock(&state);
        let font = FontId::proportional(14.0);
        let color = ui.visuals().strong_text_color();
        let time_width = widgets::measure(ui, &time, &font, color) + 12.0;
        ui.horizontal(|ui| {
            let title_width = (ui.available_width() - time_width - 8.0).max(1.0);
            ui.add(
                Marquee::new(&self.name, font, color, Color32::BLACK)
                    .width(title_width)
                    .salt("player-title"),
            );
            ui.label(RichText::new(time).small());
        });
        self.seekbar(ui, state);
        let width = ui.available_width();
        let gap = 6.0;
        let tile_width = ((width - gap * (BUTTONS - 1) as f32) / BUTTONS as f32).min(120.0);
        let height = if compact { 52.0 } else { 78.0 };
        let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        let left = rect.center().x
            - f32::midpoint(tile_width * BUTTONS as f32, gap * (BUTTONS - 1) as f32);
        for index in 0..BUTTONS {
            let tile = Rect::from_min_size(
                pos2(left + index as f32 * (tile_width + gap), rect.top()),
                vec2(tile_width, height),
            );
            let button = Self::button(index, state, fullscreen);
            let response = widgets::player_button(
                ui,
                tile,
                ui.scope_id().with(index),
                button,
                !self.controls.seek && self.controls.button == index,
                compact,
            );
            if response.clicked() {
                self.controls.seek = false;
                self.controls.button = index;
                self.controls.touch(ui.input(|i| i.time));
                let action = self.controls.activate();
                self.perform(action, ui.ctx());
            }
        }
        if compact {
            ui.label(
                RichText::new(if self.controls.seek {
                    "Seek"
                } else {
                    Self::button(self.controls.button, state, fullscreen).1
                })
                .small(),
            );
        }
        let hint = self.notice.as_deref().unwrap_or(if self.controls.seek {
            "Left/Right Seek · Hold Faster · A Play/Pause · B Hide"
        } else {
            "A Select · B Hide · Start Show/Hide"
        });
        ui.add(
            Marquee::new(
                hint,
                FontId::proportional(12.0),
                ui.visuals().weak_text_color(),
                Color32::BLACK,
            )
            .salt("player-hint"),
        );
    }

    fn seekbar(&mut self, ui: &mut Ui, state: State) {
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click_and_drag());
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::Role::Slider,
                ui.is_enabled() && state.seekable,
                "Playback position",
            )
        });
        let track = rect.shrink2(vec2(8.0, 11.0));
        let color = ui.visuals().selection.stroke.color;
        ui.painter().rect_filled(track, 3.0, Color32::from_gray(75));
        if let Some(duration) = state.duration.filter(|d| d.is_finite() && *d > 0.0) {
            let fraction = (state.time.unwrap_or(0.0) / duration).clamp(0.0, 1.0) as f32;
            let x = egui::lerp(track.x_range(), fraction);
            ui.painter().rect_filled(
                Rect::from_min_max(track.min, pos2(x, track.bottom())),
                3.0,
                color,
            );
            ui.painter().circle_filled(
                pos2(x, track.center().y),
                if self.controls.seek { 7.0 } else { 4.0 },
                color,
            );
            if state.seekable
                && (response.clicked() || response.dragged())
                && let Some(pointer) = response.interact_pointer_pos()
            {
                let fraction = ((pointer.x - track.left()) / track.width()).clamp(0.0, 1.0);
                self.run(Command::SeekTo(duration * f64::from(fraction)));
                self.controls.seek = true;
                self.controls.touch(ui.input(|i| i.time));
            }
        }
        if self.controls.seek {
            ui.painter()
                .rect_stroke(rect, 5.0, Stroke::new(2.0, color), StrokeKind::Inside);
        }
        if !state.seekable {
            response.on_hover_text("Seeking is unavailable");
        }
    }

    fn menu(&mut self, ctx: &egui::Context, menu: Menu) {
        let mut close = false;
        let response = popup::dimmed(egui::Id::unique("player-menu")).show(ctx, |ui| {
            ui.set_width(Self::menu_width(ctx, menu));
            match menu {
                Menu::Volume => self.volume_menu(ui),
                Menu::Tracks => self.track_menu(ui),
                Menu::Sync => {}
            }
            if let Some(notice) = &self.notice {
                ui.colored_label(ui.visuals().error_fg_color, notice);
            }
            if ui.add(egui::Button::new("Back").frame(false)).clicked() {
                close = true;
            }
        });
        if close || response.backdrop_response.clicked() {
            self.controls.menu = None;
        }
    }

    fn menu_width(ctx: &egui::Context, menu: Menu) -> f32 {
        (ctx.content_rect().width() - 48.0)
            .clamp(1.0, if menu == Menu::Tracks { 640.0 } else { 440.0 })
    }

    pub(super) fn track_layout(&self, ctx: &egui::Context) -> Layout {
        let cols =
            ((Self::menu_width(ctx, Menu::Tracks) + 10.0) / (widgets::TILE.x + 10.0)) as usize;
        Layout::new(cols.max(1), self.audio.len(), self.track_count())
    }

    fn track_menu(&mut self, ui: &mut Ui) {
        if ui.ctx().content_rect().height() >= 300.0 {
            ui.heading("Audio & subtitles");
        }
        let label = self.track_label(self.controls.selected);
        ui.add(
            Marquee::new(
                label,
                widgets::body(ui),
                ui.visuals().strong_text_color(),
                ui.visuals().window_fill,
            )
            .salt("focused-track"),
        )
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, ui.is_enabled(), label));
        let ctx = ui.ctx().clone();
        let layout = self.track_layout(&ctx);
        let width = ui.available_width();
        let cols = ((width + 10.0) / (widgets::TILE.x + 10.0)) as usize;
        let tile_width = ((width - 10.0 * cols.max(1).saturating_sub(1) as f32)
            / cols.max(1) as f32)
            .min(widgets::TILE.x);
        let height = (ctx.content_rect().height() - 140.0).clamp(66.0, 114.0);
        let requested = std::mem::take(&mut self.controls.follow);
        egui::ScrollArea::vertical()
            .id_salt("player-tracks")
            .max_height((ctx.content_rect().height() - 140.0).max(66.0))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                let viewport = ui.clip_rect();
                let clip_id = ui.scope_id().with("player-track-clip");
                let resized = ctx.data(|d| d.get_temp::<Rect>(clip_id)) != Some(viewport);
                ctx.data_mut(|d| d.insert_temp(clip_id, viewport));
                let follow = requested || resized;
                let mut chosen = None;
                for row in 0..layout.rows() {
                    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
                    for (col, index) in layout.items(row).enumerate() {
                        let tile = Rect::from_min_size(
                            rect.min + vec2(col as f32 * (tile_width + 10.0), 0.0),
                            vec2(tile_width, height),
                        );
                        if index == self.sync_index() {
                            if self.sync_tile(ui, tile, follow) {
                                chosen = Some(index);
                            }
                            continue;
                        }
                        let (kind, active, key) = match index.cmp(&self.audio.len()) {
                            std::cmp::Ordering::Less => {
                                let track = &self.audio[index];
                                (FileType::Audio, track.selected, ("audio", Some(track.id)))
                            }
                            std::cmp::Ordering::Equal => (
                                FileType::Text,
                                !self.subtitles.iter().any(|t| t.selected),
                                ("subtitle", None),
                            ),
                            std::cmp::Ordering::Greater => {
                                let track = &self.subtitles[index - self.audio.len() - 1];
                                (FileType::Text, track.selected, ("subtitle", Some(track.id)))
                            }
                        };
                        let response = widgets::track_tile(
                            ui,
                            tile,
                            ui.scope_id().with(key),
                            self.track_label(index),
                            kind,
                            index == self.controls.selected,
                            active,
                        );
                        if follow && index == self.controls.selected {
                            response.scroll_to_me_animation(
                                Some(egui::Align::Center),
                                egui::style::ScrollAnimation::none(),
                            );
                        }
                        if response.clicked() {
                            chosen = Some(index);
                        }
                    }
                    if row + 1 < layout.rows() {
                        ui.add_space(10.0);
                    }
                }
                if let Some(index) = chosen {
                    self.perform(Action::ChooseTrack(index), &ctx);
                }
            });
        ui.label(
            RichText::new("D-pad Choose · A Apply · B Hide")
                .small()
                .weak(),
        );
    }

    fn sync_tile(&self, ui: &Ui, tile: Rect, follow: bool) -> bool {
        let focused = self.controls.selected == self.sync_index();
        let response = widgets::picker_tile(
            ui,
            tile,
            ui.scope_id().with("sync"),
            (Icon::Sync, "Sync subtitles"),
            focused,
            self.sync_ready(),
        );
        if follow && focused {
            response.scroll_to_me_animation(
                Some(egui::Align::Center),
                egui::style::ScrollAnimation::none(),
            );
        }
        response.clicked()
    }

    fn volume_menu(&mut self, ui: &mut Ui) {
        ui.heading("Player volume");
        let state = self.engine.state();
        let mut percent = state.volume.clamp(0.0, 100.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().slider_width =
                (ui.ctx().content_rect().height() - 150.0).clamp(30.0, 160.0);
            let response = ui.add(
                egui::Slider::new(&mut percent, 0.0..=100.0)
                    .vertical()
                    .show_value(false)
                    .text("Volume"),
            );
            if response.changed() {
                self.run(Command::Volume(percent));
            }
            self.dragging_volume = response.dragged();
            ui.vertical(|ui| {
                ui.label(format!("{percent:.0}%"));
                if ui
                    .add(
                        egui::Button::new(if state.muted { "Unmute" } else { "Mute" }).frame(false),
                    )
                    .clicked()
                {
                    self.run(Command::Mute(!state.muted));
                }
            });
        });
        ui.label(
            RichText::new("Up/Down Volume · A Mute · B Hide")
                .small()
                .weak(),
        );
    }
}
