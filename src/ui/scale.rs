use std::time::Duration;

use egui::{Vec2, ViewportCommand, vec2};

use crate::platform::display::{Display, Displays};
use crate::settings::{self, Settings, Zoom};

const LAYOUT: Vec2 = vec2(1280.0, 800.0);
const MIN_WINDOW: Vec2 = vec2(640.0, 400.0);
const MONITOR_WAIT: f64 = 1.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Monitor {
    pub name: Option<String>,
    pub pixels: Vec2,
}

#[derive(Clone)]
pub enum Sighting {
    Headless,
    Window {
        monitor: Option<Monitor>,
        pixels: Vec2,
    },
}

impl Sighting {
    pub fn of(window: Option<&winit::window::Window>) -> Self {
        let Some(window) = window else {
            return Self::Headless;
        };
        let monitor = window
            .current_monitor()
            .filter(|m| m.size().width > 1 && m.size().height > 1)
            .map(|m| Monitor {
                name: m.name(),
                pixels: vec2(m.size().width as f32, m.size().height as f32),
            });
        let size = window.inner_size();
        Self::Window {
            monitor,
            pixels: vec2(size.width as f32, size.height as f32),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ZoomAction {
    Out,
    Reset,
    In,
}

pub struct Scale {
    fit: bool,
    displays: Displays,
    active: Option<Display>,
    pending: Option<(Display, f64)>,
    zoom: Zoom,
    initial_size_pending: bool,
    monitor: Option<Monitor>,
    waiting_since: Option<f64>,
}

impl Scale {
    pub fn new(fit: bool) -> Self {
        Self {
            fit,
            displays: Displays::default(),
            active: None,
            pending: None,
            zoom: Zoom::DEFAULT,
            initial_size_pending: true,
            monitor: None,
            waiting_since: None,
        }
    }

    pub fn percent(&self) -> u16 {
        self.zoom.percent()
    }

    pub fn ready(&self) -> bool {
        self.active.is_some()
    }

    pub fn display_name(&self) -> &str {
        self.active
            .as_ref()
            .map_or("Current display", |d| d.name.as_str())
    }

    fn zoomed(&self, action: ZoomAction) -> Zoom {
        match action {
            ZoomAction::Out => self.zoom.stepped(-1),
            ZoomAction::Reset => Zoom::DEFAULT,
            ZoomAction::In => self.zoom.stepped(1),
        }
    }

    pub fn would_change(&self, action: ZoomAction) -> bool {
        self.zoomed(action) != self.zoom
    }

    pub fn change(
        &mut self,
        action: ZoomAction,
        settings: &mut Settings,
    ) -> Result<(), settings::Error> {
        let zoom = self.zoomed(action);
        if zoom == self.zoom {
            return Ok(());
        }
        self.zoom = zoom;
        log::info!("zoom {}%", self.percent());
        match &self.active {
            Some(display) if self.pending.is_none() => settings.set_zoom(&display.key, zoom),
            _ => Ok(()),
        }
    }

    pub fn apply(
        &mut self,
        ctx: &egui::Context,
        settings: &Settings,
        window: Option<&winit::window::Window>,
    ) {
        self.settle(ctx, settings, Sighting::of(window));
    }

    fn settle(&mut self, ctx: &egui::Context, settings: &Settings, sighting: Sighting) {
        let now = ctx.input(|i| i.time);
        let monitor = match sighting {
            Sighting::Headless => Monitor {
                name: None,
                pixels: LAYOUT,
            },
            Sighting::Window {
                monitor: Some(monitor),
                ..
            } => monitor,
            Sighting::Window {
                monitor: None,
                pixels,
            } => {
                if let Some(last) = &self.monitor {
                    last.clone()
                } else if now - *self.waiting_since.get_or_insert(now) < MONITOR_WAIT {
                    ctx.request_repaint_after(Duration::from_millis(50));
                    return;
                } else {
                    Monitor { name: None, pixels }
                }
            }
        };
        let native = ctx.native_pixels_per_point().unwrap_or(1.0);
        let pixels = monitor.pixels;
        let display = self.displays.current(
            ctx,
            monitor.name.as_deref(),
            [pixels.x as u32, pixels.y as u32],
            self.fit,
        );
        self.monitor = Some(monitor);
        let base = base_scale(self.fit, native, pixels);
        let before = self.active.clone();
        self.update_display(display, now, settings);
        if self.active != before
            && let Some(active) = &self.active
        {
            log::info!(
                "display: {}, {}x{} pixels, native scale {native}, layout fitted: {}, zoom {}%",
                active.name,
                pixels.x,
                pixels.y,
                self.fit,
                self.percent()
            );
        }

        let target = base * f32::from(self.percent()) / 100.0;
        let zoom_factor = target / native;
        if (ctx.zoom_factor() - zoom_factor).abs() > 0.0001 {
            ctx.set_zoom_factor(zoom_factor);
        } else if self.initial_size_pending {
            let window_scale = if self.fit { base } else { native };
            let ratio = window_scale / ctx.pixels_per_point();
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(pixels / ctx.pixels_per_point()));
            ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(MIN_WINDOW * ratio));
            ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
            self.initial_size_pending = false;
        }
        if self.pending.is_some() || self.initial_size_pending {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
    }

    fn update_display(&mut self, display: Display, now: f64, settings: &Settings) {
        if self.active.as_ref() == Some(&display) {
            self.pending = None;
            return;
        }
        let stable = match &self.pending {
            Some((candidate, since)) if *candidate == display => now - since >= 0.5,
            _ => {
                self.pending = Some((display.clone(), now));
                false
            }
        };
        if self.active.is_none() || stable {
            self.zoom = settings.zoom(&display.key);
            self.active = Some(display);
            self.pending = None;
        }
    }
}

fn base_scale(fit: bool, native: f32, pixels: Vec2) -> f32 {
    if fit {
        (pixels / LAYOUT).min_elem()
    } else {
        native
    }
}

#[cfg(test)]
mod tests;
