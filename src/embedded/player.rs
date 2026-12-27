pub mod controls;
pub mod engine;
mod mpv;
mod sync;
mod view;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use egui::{Color32, Rect, Ui, pos2};
use glow::HasContext;

use self::controls::{Action, Controls, Menu};
use self::engine::{Command, Engine, Event, State, Target, Track, TrackKind};
use self::mpv::Mpv;
use crate::platform::inhibit::{Hold, Inhibitor};
use crate::settings::Settings;

use self::mpv::GetProcAddress;

#[derive(Clone)]
struct Gl {
    context: Arc<glow::Context>,
    loader: GetProcAddress,
}

pub struct Video {
    gl: Option<Gl>,
    surface: Option<Surface>,
}

impl Video {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        Self {
            gl: cc
                .gl
                .clone()
                .zip(cc.get_proc_address.clone())
                .map(|(context, loader)| Gl { context, loader }),
            surface: None,
        }
    }

    pub fn open(
        &self,
        path: &Path,
        name: String,
        ctx: &egui::Context,
        volume: f64,
    ) -> Result<Player, Error> {
        let player = Player::open(path, name, self.gl.as_ref(), ctx, volume);
        if let Err(why) = &player {
            log::warn!("couldn't start playback: {why}");
        }
        player
    }

    pub fn show(&mut self, player: &mut Player, ui: &Ui, frame: &mut eframe::Frame) {
        player.show(ui, frame, &mut self.surface);
    }

    pub fn release(&mut self) {
        if let Some(surface) = &mut self.surface {
            surface.shrink();
        }
    }
}

fn software(gl: &glow::Context) -> bool {
    // SAFETY: GL_RENDERER is a plain string query, made on eframe's GL thread with its context current. ~keep
    let renderer = unsafe { gl.get_parameter_string(glow::RENDERER) }.to_lowercase();
    ["llvmpipe", "softpipe", "software"]
        .iter()
        .any(|name| renderer.contains(name))
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Media playback needs libmpv 2.x, but this one is {major}.{minor}")]
    Version { major: u64, minor: u64 },
    #[error("Media playback needs OpenGL, which isn't available here")]
    NoGl,
    #[error("mpv couldn't {action}: {message}")]
    Mpv {
        action: &'static str,
        message: String,
    },
}

pub struct Player {
    engine: Box<dyn Engine>,
    pub path: PathBuf,
    pub name: String,
    controls: Controls,
    audio: Vec<Track>,
    subtitles: Vec<Track>,
    broken: Option<String>,
    notice: Option<String>,
    inhibit: Option<Inhibitor>,
    volume_changed: Option<f64>,
    dragging_volume: bool,
    sync_resume: bool,
}

impl Player {
    fn open(
        path: &Path,
        name: String,
        gl: Option<&Gl>,
        ctx: &egui::Context,
        volume: f64,
    ) -> Result<Self, Error> {
        let gl = gl.ok_or(Error::NoGl)?;
        let engine = Mpv::open(
            path,
            gl.loader.clone(),
            ctx.clone(),
            software(&gl.context),
            volume,
        )?;
        let mut player = Self::with_engine(Box::new(engine), path, name);
        player.inhibit = Inhibitor::new(Hold::Playback);
        Ok(player)
    }

    pub(crate) fn with_engine(engine: Box<dyn Engine>, path: &Path, name: String) -> Self {
        Self {
            engine,
            path: path.to_owned(),
            name,
            controls: Controls::default(),
            audio: Vec::new(),
            subtitles: Vec::new(),
            broken: None,
            notice: None,
            inhibit: None,
            volume_changed: None,
            dragging_volume: false,
            sync_resume: false,
        }
    }

    pub fn hold(&mut self, held: std::time::Duration) {
        self.controls.held = held;
    }

    pub fn handle(&mut self, input: crate::input::Input, ctx: &egui::Context) -> bool {
        self.notice = None;
        let state = self.engine.state();
        let layout = self.track_layout(ctx);
        let syncing = self.controls.menu == Some(Menu::Sync);
        let action = self
            .controls
            .handle(input, ctx.input(|i| i.time), state, &layout);
        let close = self.perform(action, ctx);
        if syncing && self.controls.menu != Some(Menu::Sync) {
            self.close_sync();
        }
        close
    }

    fn run(&mut self, command: Command) {
        match self.engine.run(command) {
            Err(why) => self.notice = Some(why),
            Ok(()) => {
                if let Command::Volume(volume) = command {
                    self.volume_changed = Some(volume.clamp(0.0, 100.0));
                }
            }
        }
        self.update_inhibition();
    }

    pub fn finish_volume(&mut self, settings: &mut Settings) {
        self.dragging_volume = false;
        self.save_volume(settings);
    }

    pub fn save_volume(&mut self, settings: &mut Settings) {
        if self.dragging_volume {
            return;
        }
        if let Some(volume) = self.volume_changed.take()
            && volume != settings.player_volume()
            && let Err(why) = settings.set_player_volume(volume)
        {
            self.notice = Some(why.to_string());
        }
    }

    fn sync_index(&self) -> usize {
        self.audio.len() + 1 + self.subtitles.len()
    }

    fn track_count(&self) -> usize {
        self.sync_index() + 1
    }

    fn sync_ready(&self) -> bool {
        self.subtitles.iter().any(|t| t.selected)
    }

    fn track_command(&self, index: usize) -> Option<Command> {
        match index.cmp(&self.audio.len()) {
            std::cmp::Ordering::Less => Some(Command::Audio(self.audio[index].id)),
            std::cmp::Ordering::Equal => Some(Command::Subtitle(None)),
            std::cmp::Ordering::Greater => self
                .subtitles
                .get(index - self.audio.len() - 1)
                .map(|track| Command::Subtitle(Some(track.id))),
        }
    }

    fn track_label(&self, index: usize) -> &str {
        if index == self.sync_index() {
            return "Sync subtitles";
        }
        self.audio
            .get(index)
            .or_else(|| {
                index
                    .checked_sub(self.audio.len() + 1)
                    .and_then(|i| self.subtitles.get(i))
            })
            .map_or("Subtitles off", |track| track.label.as_str())
    }

    fn reload_tracks(&mut self, opening: bool) {
        let on_sync = self.controls.selected == self.sync_index();
        let focused = self.track_command(self.controls.selected);
        let audio = self.engine.tracks(TrackKind::Audio);
        let subtitles = self.engine.tracks(TrackKind::Subtitle);
        self.controls.follow |= self
            .audio
            .iter()
            .map(|t| t.id)
            .ne(audio.iter().map(|t| t.id))
            || self
                .subtitles
                .iter()
                .map(|t| t.id)
                .ne(subtitles.iter().map(|t| t.id));
        self.audio = audio;
        self.subtitles = subtitles;
        self.controls.selected = if opening {
            self.audio.iter().position(|t| t.selected).unwrap_or(0)
        } else if on_sync {
            self.sync_index()
        } else {
            (0..self.track_count())
                .find(|&i| self.track_command(i) == focused)
                .unwrap_or(0)
        };
    }

    fn perform(&mut self, action: Action, ctx: &egui::Context) -> bool {
        if action != Action::Ignore {
            self.notice = None;
        }
        match action {
            Action::Ignore => {}
            Action::Close => return true,
            Action::Run(command) => self.run(command),
            Action::Fullscreen => {
                let fullscreen = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!fullscreen));
            }
            Action::Open(menu) => {
                self.controls.menu = Some(menu);
                self.controls.follow = true;
                if menu == Menu::Tracks {
                    self.reload_tracks(true);
                }
            }
            Action::ChooseTrack(index) if index == self.sync_index() => {
                self.controls.selected = index;
                if self.sync_ready() {
                    self.open_sync();
                } else {
                    self.notice = Some("Choose a subtitle track first".to_owned());
                }
            }
            Action::ChooseTrack(index) => {
                if self.controls.menu == Some(Menu::Tracks)
                    && let Some(command) = self.track_command(index)
                {
                    self.controls.selected = index;
                    self.run(command);
                    self.reload_tracks(false);
                }
            }
            Action::Volume(step) => {
                let volume = self.engine.state().volume;
                self.run(Command::Volume(
                    (volume + f64::from(step)).clamp(0.0, 100.0),
                ));
            }
            Action::Mute => self.run(Command::Mute(!self.engine.state().muted)),
            Action::Delay(step) => {
                let delay = ((self.engine.state().sub_delay + step) * 10.0).round() / 10.0;
                self.run(Command::SubtitleDelay(delay));
            }
            Action::ResetDelay => self.run(Command::SubtitleDelay(0.0)),
        }
        false
    }

    pub fn poll(&mut self) -> Option<Event> {
        let event = self
            .broken
            .take()
            .map(Event::Failed)
            .or_else(|| self.engine.poll_event());
        if let Some(Event::Failed(why)) = &event {
            log::warn!("playback failed: {why}");
        }
        if event.is_some() {
            if let Some(inhibit) = &mut self.inhibit {
                inhibit.set_active(false);
            }
        } else {
            self.update_inhibition();
        }
        event
    }

    fn update_inhibition(&mut self) {
        if let Some(inhibit) = &mut self.inhibit {
            let state = self.engine.state();
            inhibit.set_active(state.loaded && !state.paused && !state.ended);
        }
    }

    fn show(&mut self, ui: &Ui, frame: &mut eframe::Frame, surface: &mut Option<Surface>) {
        let screen = ui.max_rect();
        ui.painter().rect_filled(screen, 0.0, Color32::BLACK);
        let state = self.engine.state();
        if state.has_video {
            let ppp = ui.ctx().pixels_per_point();
            let size = [
                (screen.width() * ppp).round() as i32,
                (screen.height() * ppp).round() as i32,
            ];
            if let Err(why) = self.draw(frame, surface, size) {
                self.broken = Some(why);
                ui.ctx().request_repaint();
            } else if let Some(surface) = surface {
                ui.painter().image(
                    surface.id,
                    screen,
                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
        }
        self.presentation(ui, screen, state);
    }
}

impl Player {
    fn draw(
        &mut self,
        frame: &mut eframe::Frame,
        surface: &mut Option<Surface>,
        size: [i32; 2],
    ) -> Result<(), String> {
        if self.broken.is_some() {
            return Ok(());
        }
        let surface = if let Some(surface) = surface {
            surface
        } else {
            let Some(gl) = frame.gl().cloned() else {
                return Ok(());
            };
            surface.insert(Surface::new(gl, frame)?)
        };
        let fresh = surface.resize(size)?;
        surface.reset_state();
        let result = self.engine.render(Target {
            framebuffer: surface.framebuffer.0.get(),
            width: size[0],
            height: size[1],
            fresh,
        });
        surface.unbind();
        result
    }
}

fn clock(state: &State) -> String {
    let time = format_time(state.time.unwrap_or(0.0));
    match state.duration {
        Some(duration) => format!("{time} / {}", format_time(duration)),
        None => time,
    }
}

fn format_time(seconds: f64) -> String {
    let total = seconds.max(0.0) as u64;
    let (hours, minutes, seconds) = (total / 3600, total / 60 % 60, total % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

struct Surface {
    gl: Arc<glow::Context>,
    texture: glow::Texture,
    framebuffer: glow::Framebuffer,
    size: [i32; 2],
    id: egui::TextureId,
}

impl Surface {
    fn new(gl: Arc<glow::Context>, frame: &mut eframe::Frame) -> Result<Self, String> {
        let failed = |what: &str| format!("couldn't create the video {what}");
        // SAFETY: this runs on eframe's GL thread with its context current; on failure the objects made so far are deleted before egui ever sees them. ~keep
        let (texture, framebuffer) = unsafe {
            let texture = gl.create_texture().map_err(|_| failed("texture"))?;
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MIN_FILTER,
                glow::LINEAR as i32,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MAG_FILTER,
                glow::LINEAR as i32,
            );
            gl.bind_texture(glow::TEXTURE_2D, None);
            let Ok(framebuffer) = gl.create_framebuffer() else {
                gl.delete_texture(texture);
                return Err(failed("framebuffer"));
            };
            (texture, framebuffer)
        };
        let mut surface = Self {
            gl,
            texture,
            framebuffer,
            size: [0, 0],
            id: egui::TextureId::default(),
        };
        if let Err(why) = surface.allocate([1, 1]) {
            // SAFETY: neither object has been registered with egui yet, so they're still ours to delete. ~keep
            unsafe {
                surface.gl.delete_framebuffer(framebuffer);
                surface.gl.delete_texture(texture);
            }
            return Err(why);
        }
        surface.size = [1, 1];
        surface.id = frame.register_native_glow_texture(texture);
        Ok(surface)
    }

    fn resize(&mut self, size: [i32; 2]) -> Result<bool, String> {
        if size == self.size {
            return Ok(false);
        }
        self.size = size;
        self.allocate(size)?;
        Ok(true)
    }

    fn shrink(&mut self) {
        let _ = self.resize([1, 1]);
    }

    fn allocate(&self, size: [i32; 2]) -> Result<(), String> {
        let gl = &self.gl;
        // SAFETY: the texture and framebuffer belong to this context and this is its thread; redefining the storage of a texture egui owns is allowed, only deleting it isn't. ~keep
        unsafe {
            gl.bind_texture(glow::TEXTURE_2D, Some(self.texture));
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA8 as i32,
                size[0].max(1),
                size[1].max(1),
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(None),
            );
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.framebuffer));
            gl.framebuffer_texture_2d(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(self.texture),
                0,
            );
            let complete =
                gl.check_framebuffer_status(glow::FRAMEBUFFER) == glow::FRAMEBUFFER_COMPLETE;
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            if complete {
                Ok(())
            } else {
                Err(format!(
                    "couldn't make a {}×{} video surface",
                    size[0], size[1]
                ))
            }
        }
    }

    fn reset_state(&self) {
        let gl = &self.gl;
        // SAFETY: these only set GL state back to OpenGL's defaults, on eframe's GL thread; mpv assumes defaults, and egui sets its own again before it paints. ~keep
        unsafe {
            gl.disable(glow::SCISSOR_TEST);
            gl.disable(glow::BLEND);
            gl.disable(glow::FRAMEBUFFER_SRGB);
            gl.color_mask(true, true, true, true);
            gl.use_program(None);
            gl.bind_vertex_array(None);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, None);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 4);
            gl.pixel_store_i32(glow::UNPACK_ROW_LENGTH, 0);
            gl.pixel_store_i32(glow::PACK_ALIGNMENT, 4);
        }
    }

    fn unbind(&self) {
        // SAFETY: binding framebuffer 0 is always valid on the GL thread, and restores what egui expects to draw into. ~keep
        unsafe { self.gl.bind_framebuffer(glow::FRAMEBUFFER, None) };
    }
}

#[cfg(test)]
mod tests;
