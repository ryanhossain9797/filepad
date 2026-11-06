use egui::epaint::Vertex;
use egui::{Color32, Mesh, Painter, Pos2, Rect, TextureId, Vec2, pos2, vec2};

pub const MAX_ZOOM: f32 = 8.0;
pub const ZOOM_STEP: f32 = 1.25;
const SNAP: f32 = 1.001;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Space {
    pub image: Vec2,
    pub view: Vec2,
    pub actual: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Viewport {
    zoom: Option<f32>,
    pan: Vec2,
    turns: u8,
}

impl Space {
    pub fn new(width: u32, height: u32, view: Vec2, pixels_per_point: f32) -> Self {
        Self {
            image: vec2(width.max(1) as f32, height.max(1) as f32),
            view: view.max(Vec2::splat(1.0)),
            actual: 1.0 / pixels_per_point,
        }
    }
}

impl Viewport {
    pub fn zoomed(&self) -> bool {
        self.zoom.is_some()
    }

    #[cfg(test)]
    pub fn turns(&self) -> u8 {
        self.turns
    }

    #[cfg(test)]
    pub fn pan(&self) -> Vec2 {
        self.pan
    }

    pub fn fit(&mut self) {
        self.zoom = None;
        self.pan = Vec2::ZERO;
    }

    pub fn rotate(&mut self) {
        self.turns = (self.turns + 1) % 4;
        self.fit();
    }

    fn turned(&self, image: Vec2) -> Vec2 {
        if self.turns % 2 == 1 {
            vec2(image.y, image.x)
        } else {
            image
        }
    }

    pub fn fit_scale(&self, space: &Space) -> f32 {
        let image = self.turned(space.image);
        (space.view.x / image.x)
            .min(space.view.y / image.y)
            .min(space.actual)
    }

    pub fn scale(&self, space: &Space) -> f32 {
        self.zoom.unwrap_or_else(|| self.fit_scale(space))
    }

    pub fn set_scale(&mut self, scale: f32, space: &Space) {
        let fit = self.fit_scale(space);
        let scale = scale.min(space.actual * MAX_ZOOM);
        if scale <= fit * SNAP {
            self.fit();
        } else {
            self.zoom = Some(scale);
            self.clamp(space);
        }
    }

    pub fn actual_size(&mut self, space: &Space) {
        self.pan = Vec2::ZERO;
        self.set_scale(space.actual, space);
    }

    pub fn zoom_by(&mut self, factor: f32, around: Vec2, space: &Space) {
        let before = self.scale(space);
        self.set_scale(before * factor, space);
        if self.zoomed() {
            let after = self.scale(space);
            self.pan = around - (around - self.pan) * (after / before);
            self.clamp(space);
        }
    }

    pub fn pan_by(&mut self, delta: Vec2, space: &Space) {
        if self.zoomed() {
            self.pan += delta;
            self.clamp(space);
        }
    }

    fn clamp(&mut self, space: &Space) {
        let content = self.turned(space.image) * self.scale(space);
        let room = ((content - space.view) / 2.0).max(Vec2::ZERO);
        self.pan = self.pan.clamp(-room, room);
    }

    pub fn rect(&self, view: Rect, space: &Space) -> Rect {
        let size = self.turned(space.image) * self.scale(space);
        Rect::from_center_size(view.center() + self.pan, size)
    }

    pub fn fit_view(&mut self, space: &Space) {
        if self.zoomed() {
            self.clamp(space);
        }
    }

    pub fn paint(&self, painter: &Painter, texture: TextureId, view: Rect, space: &Space) {
        let rect = self.rect(view, space);
        let corners = [
            rect.left_top(),
            rect.right_top(),
            rect.right_bottom(),
            rect.left_bottom(),
        ];
        let uvs: [Pos2; 4] = [
            pos2(0.0, 0.0),
            pos2(1.0, 0.0),
            pos2(1.0, 1.0),
            pos2(0.0, 1.0),
        ];
        let mut mesh = Mesh::with_texture(texture);
        for (i, corner) in corners.into_iter().enumerate() {
            mesh.vertices.push(Vertex {
                pos: corner,
                uv: uvs[(i + 4 - usize::from(self.turns)) % 4],
                color: Color32::WHITE,
            });
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        painter.with_clip_rect(view).add(mesh);
    }
}

#[cfg(test)]
mod tests;
