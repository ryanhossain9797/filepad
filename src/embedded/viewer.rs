use std::collections::HashMap;
use std::path::PathBuf;

use egui::{Color32, ColorImage, Sense, TextureHandle, TextureOptions, Ui, Vec2, vec2};

use super::{Button, CLOSE};
use crate::files::entries::format_size;
use crate::files::picture;
use crate::files::render::Renderer;
use crate::input::Input;
use crate::ui::autohide::AutoHide;
use crate::ui::viewport::{Space, Viewport, ZOOM_STEP};
use crate::ui::widgets::Icon;

const PAN_STEP: f32 = 0.15;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Previous,
    Next,
    Fit,
    Actual,
    Rotate,
    Close,
}

impl Control {
    pub fn button(self) -> Button {
        match self {
            Control::Previous => Button::new(Icon::Previous, "Previous"),
            Control::Next => Button::new(Icon::Next, "Next"),
            Control::Fit => Button::new(Icon::ZoomOut, "Fit"),
            Control::Actual => Button::new(Icon::ZoomReset, "100%"),
            Control::Rotate => Button::new(Icon::Rotate, "Rotate"),
            Control::Close => CLOSE,
        }
    }
}

const AT_FIT: [Control; 5] = [
    Control::Previous,
    Control::Next,
    Control::Actual,
    Control::Rotate,
    Control::Close,
];
const ZOOMED: [Control; 5] = [
    Control::Previous,
    Control::Next,
    Control::Fit,
    Control::Rotate,
    Control::Close,
];

pub struct Image {
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
}

type Decoded = Result<(ColorImage, u32, u32), String>;

enum Slot {
    Ready {
        texture: TextureHandle,
        width: u32,
        height: u32,
    },
    Failed(String),
}

pub struct Viewer {
    images: Vec<Image>,
    index: usize,
    renderer: Renderer<PathBuf, Decoded>,
    slots: HashMap<PathBuf, Slot>,
    wanted: Vec<PathBuf>,
    pub viewport: Viewport,
    pub strip: AutoHide,
    pub control: usize,
    space: Option<Space>,
    pub edge: Option<&'static str>,
}

impl Viewer {
    pub fn open(images: Vec<Image>, index: usize, ctx: &egui::Context) -> Self {
        let max_side = ctx.input(|i| i.max_texture_side) as u32;
        let renderer = Renderer::spawn("image-decode", ctx.clone(), move |path: &PathBuf| {
            picture::decode(path, max_side)
                .map(|picture| {
                    let size = [
                        picture.image.width() as usize,
                        picture.image.height() as usize,
                    ];
                    let image = ColorImage::from_rgba_unmultiplied(size, picture.image.as_raw());
                    (image, picture.width, picture.height)
                })
                .map_err(|err| err.to_string())
        });
        Self {
            index: index.min(images.len().saturating_sub(1)),
            images,
            renderer,
            slots: HashMap::new(),
            wanted: Vec::new(),
            viewport: Viewport::default(),
            strip: AutoHide::default(),
            control: 1,
            space: None,
            edge: None,
        }
    }

    pub fn current(&self) -> Option<&Image> {
        self.images.get(self.index)
    }

    pub fn path(&self) -> Option<&PathBuf> {
        self.current().map(|image| &image.path)
    }

    pub fn controls(&self) -> &'static [Control] {
        if self.viewport.zoomed() {
            &ZOOMED
        } else {
            &AT_FIT
        }
    }

    pub fn hint(&self) -> &'static str {
        if self.viewport.zoomed() {
            "A  Select    B  Fit    Right stick  Zoom    Start  Hide controls"
        } else {
            "A  Select    B  Close    Right stick  Zoom    Start  Hide controls"
        }
    }

    pub fn title(&self) -> String {
        let Some(image) = self.current() else {
            return "Viewer".to_owned();
        };
        let mut parts = vec![image.name.clone()];
        if let Some(Slot::Ready { width, height, .. }) = self.slots.get(&image.path) {
            parts.push(format!("{width}×{height}"));
        }
        parts.push(format_size(image.size));
        parts.push(format!("{}/{}", self.index + 1, self.images.len()));
        parts.join(" · ")
    }

    pub fn error(&self) -> Option<String> {
        let image = self.current()?;
        match self.slots.get(&image.path) {
            Some(Slot::Failed(why)) => Some(format!("Can't show {}: {why}", image.name)),
            _ => None,
        }
    }

    #[cfg(test)]
    pub fn loaded(&self) -> bool {
        self.path()
            .is_some_and(|path| matches!(self.slots.get(path), Some(Slot::Ready { .. })))
    }

    fn window(&self) -> Vec<PathBuf> {
        let next = self.index + 1;
        [Some(self.index), Some(next), self.index.checked_sub(1)]
            .into_iter()
            .flatten()
            .filter_map(|i| self.images.get(i))
            .map(|image| image.path.clone())
            .collect()
    }

    pub fn update(&mut self, ctx: &egui::Context) {
        let window = self.window();
        for (path, decoded) in self.renderer.poll() {
            if !window.contains(&path) {
                continue;
            }
            let slot = match decoded {
                Ok((image, width, height)) => Slot::Ready {
                    texture: ctx.load_texture(
                        path.to_string_lossy(),
                        image,
                        TextureOptions {
                            mipmap_mode: Some(egui::TextureFilter::Linear),
                            ..TextureOptions::LINEAR
                        },
                    ),
                    width,
                    height,
                },
                Err(why) => Slot::Failed(why),
            };
            self.slots.insert(path, slot);
        }
        self.slots.retain(|path, _| window.contains(path));
        let wanted: Vec<PathBuf> = window
            .into_iter()
            .filter(|path| !self.slots.contains_key(path))
            .collect();
        if wanted != self.wanted {
            self.renderer.want(wanted.clone());
            self.wanted = wanted;
        }
    }

    fn step(&mut self, forward: bool, now: f64) {
        let next = if forward {
            Some(self.index + 1).filter(|&i| i < self.images.len())
        } else {
            self.index.checked_sub(1)
        };
        if let Some(index) = next {
            self.index = index;
            self.viewport = Viewport::default();
            self.space = None;
            self.edge = None;
        } else {
            self.edge = Some(if forward { "Last image" } else { "First image" });
            self.strip.show(now);
        }
    }

    pub fn run(&mut self, control: Control, now: f64) -> bool {
        self.strip.touch(now);
        self.edge = None;
        match control {
            Control::Previous => self.step(false, now),
            Control::Next => self.step(true, now),
            Control::Fit => self.viewport.fit(),
            Control::Actual => {
                if let Some(space) = self.space {
                    self.viewport.actual_size(&space);
                }
            }
            Control::Rotate => {
                self.viewport.rotate();
            }
            Control::Close => return true,
        }
        self.control = self.control.min(self.controls().len() - 1);
        false
    }

    fn zoom(&mut self, factor: f32, around: Vec2) {
        if let Some(space) = self.space {
            self.viewport.zoom_by(factor, around, &space);
        }
    }

    pub fn handle(&mut self, input: Input, now: f64) -> bool {
        if input != Input::Back {
            self.edge = None;
        }
        match input {
            Input::Back if self.viewport.zoomed() => self.viewport.fit(),
            Input::Back => return true,
            Input::Menu if self.strip.visible => self.strip.hide(),
            Input::Menu => self.strip.show(now),
            Input::ScrollUp => self.zoom(ZOOM_STEP, Vec2::ZERO),
            Input::ScrollDown => self.zoom(1.0 / ZOOM_STEP, Vec2::ZERO),
            _ if self.strip.visible => {
                self.strip.touch(now);
                let last = self.controls().len() - 1;
                match input {
                    Input::Left => self.control = self.control.saturating_sub(1),
                    Input::Right => self.control = (self.control + 1).min(last),
                    Input::Confirm => return self.run(self.controls()[self.control], now),
                    _ => {}
                }
            }
            Input::Confirm => self.strip.show(now),
            Input::Left | Input::Right | Input::Up | Input::Down if self.viewport.zoomed() => {
                if let Some(space) = self.space {
                    let step = space.view * PAN_STEP;
                    let delta = match input {
                        Input::Left => vec2(step.x, 0.0),
                        Input::Right => vec2(-step.x, 0.0),
                        Input::Up => vec2(0.0, step.y),
                        _ => vec2(0.0, -step.y),
                    };
                    self.viewport.pan_by(delta, &space);
                }
            }
            Input::Left => self.step(false, now),
            Input::Right => self.step(true, now),
            _ => {}
        }
        self.control = self.control.min(self.controls().len() - 1);
        false
    }

    pub fn show(&mut self, ui: &mut Ui, now: f64) {
        let (view, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        ui.painter().rect_filled(view, 0.0, Color32::BLACK);
        let slot = self.path().and_then(|path| self.slots.get(path));
        match slot {
            Some(Slot::Ready {
                texture,
                width,
                height,
            }) => {
                let space = Space::new(*width, *height, view.size(), ui.ctx().pixels_per_point());
                let texture = texture.id();
                self.space = Some(space);
                self.viewport.fit_view(&space);
                if response.dragged() {
                    self.viewport.pan_by(response.drag_delta(), &space);
                }
                let scroll = ui.input(|i| i.smooth_scroll_delta.y);
                if response.hovered() && scroll != 0.0 {
                    let around = response
                        .hover_pos()
                        .map_or(Vec2::ZERO, |at| at - view.center());
                    self.viewport
                        .zoom_by(ZOOM_STEP.powf(scroll / 50.0), around, &space);
                }
                self.viewport.paint(ui.painter(), texture, view, &space);
            }
            Some(Slot::Failed(_)) => {
                let error = self.error().unwrap_or_default();
                ui.put(
                    view,
                    egui::Label::new(egui::RichText::new(error).color(ui.visuals().error_fg_color)),
                );
            }
            None => {
                ui.put(view, egui::Spinner::new().size(32.0));
            }
        }
        if response.hovered() && ui.input(|i| i.pointer.delta() != Vec2::ZERO) {
            self.strip.show(now);
        }
    }
}

#[cfg(test)]
mod tests;
