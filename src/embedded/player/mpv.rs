use std::ffi::{CStr, CString, c_void};
use std::io::Write;
use std::path::Path;
use std::sync::Arc;

use rsmpv::render::{OpenGlFbo, OwnedRenderContext};
use rsmpv::{EndFileReason, Event as MpvEvent, Format, Node, PropertyData};

use super::Error;
use super::engine::{Command, Engine, Event, State, Target, Track, TrackKind};

pub type GetProcAddress = Arc<dyn Fn(&CStr) -> *const c_void + Send + Sync>;

const OPTIONS: [(&str, &str); 8] = [
    ("vo", "libmpv"),
    ("hwdec", "auto-safe"),
    ("config", "no"),
    ("input-default-bindings", "no"),
    ("keep-open", "yes"),
    ("terminal", "no"),
    ("stop-screensaver", "no"),
    ("video-timing-offset", "0"),
];

const OBSERVED: [(&str, Format); 8] = [
    ("vid", Format::Int64),
    ("duration", Format::Double),
    ("pause", Format::Flag),
    ("seekable", Format::Flag),
    ("eof-reached", Format::Flag),
    ("volume", Format::Double),
    ("mute", Format::Flag),
    ("track-list", Format::Node),
];

pub struct Mpv {
    render: OwnedRenderContext,
    media: Media,
    diagnostics: bool,
}

#[derive(Default)]
struct Media {
    state: State,
    tracks: Node,
}

impl Media {
    fn apply(&mut self, event: MpvEvent) -> Option<Event> {
        let state = &mut self.state;
        match event {
            MpvEvent::FileLoaded => state.loaded = true,
            MpvEvent::EndFile { reason, error, .. } => {
                state.loaded = false;
                if reason == EndFileReason::Error {
                    return Some(Event::Failed(
                        error.map_or_else(|| "playback failed".to_owned(), |e| e.to_string()),
                    ));
                }
            }
            MpvEvent::PropertyChange { name, data, .. } => match (name.as_str(), data) {
                ("vid", data) => {
                    state.has_video = matches!(data, PropertyData::Int64(id) if id > 0);
                }
                ("duration", PropertyData::Double(value)) => state.duration = Some(value),
                ("duration", _) => state.duration = None,
                ("pause", data) => state.paused = data == PropertyData::Flag(true),
                ("seekable", data) => state.seekable = data == PropertyData::Flag(true),
                ("eof-reached", data) => state.ended = data == PropertyData::Flag(true),
                ("volume", PropertyData::Double(value)) => state.volume = value,
                ("mute", data) => state.muted = data == PropertyData::Flag(true),
                ("track-list", PropertyData::Node(node)) => self.tracks = node,
                ("track-list", _) => self.tracks = Node::default(),
                _ => {}
            },
            _ => {}
        }
        None
    }
}

fn observe(core: &rsmpv::Handle) -> Result<(), Error> {
    for (name, format) in OBSERVED {
        core.observe_property(0, name, format)
            .map_err(|err| error("watch its state", err))?;
    }
    Ok(())
}

fn error(action: &'static str, err: rsmpv::Error) -> Error {
    Error::Mpv {
        action,
        message: err.to_string(),
    }
}

fn load_file(core: &rsmpv::Mpv, path: &Path) -> Result<(), Error> {
    let path = CString::new(path.as_os_str().as_encoded_bytes()).map_err(|_| Error::Mpv {
        action: "open the file",
        message: "its path contains a NUL byte".to_owned(),
    })?;
    let mut args = [c"loadfile".as_ptr(), path.as_ptr(), std::ptr::null()];
    // SAFETY: rsmpv owns the live handle; the NUL-terminated strings and argument array outlive the call. The sys escape hatch preserves non-UTF-8 filenames, which the wrapper's str commands cannot represent. ~keep
    let code = unsafe { rsmpv::sys::mpv_command(core.as_raw(), args.as_mut_ptr()) };
    if code < 0 {
        return Err(error("open the file", rsmpv::Error::from_raw(code)));
    }
    Ok(())
}

fn builder(software_gl: bool, volume: f64) -> Result<rsmpv::Builder, Error> {
    let builder = rsmpv::Mpv::builder().map_err(|err| error("start", err))?;
    let options: &rsmpv::Handle = &builder;
    for (name, value) in OPTIONS {
        options
            .set_property(name, value)
            .map_err(|err| error("set its options", err))?;
    }
    for name in ["osc", "ytdl"] {
        match options.set_property(name, "no") {
            Ok(()) | Err(rsmpv::Error::PropertyNotFound) => {}
            Err(err) => return Err(error("set its options", err)),
        }
    }
    options
        .set_property("volume", volume.clamp(0.0, 100.0))
        .map_err(|err| error("set its volume", err))?;
    if software_gl {
        options
            .set_property("gpu-dumb-mode", "yes")
            .map_err(|err| error("set its options", err))?;
    }
    Ok(builder)
}

impl Mpv {
    pub fn open(
        path: &Path,
        loader: GetProcAddress,
        repaint: egui::Context,
        software_gl: bool,
        volume: f64,
    ) -> Result<Self, Error> {
        let (major, minor) = rsmpv::client_api_version();
        if major != 2 {
            return Err(Error::Version {
                major: u64::from(major),
                minor: u64::from(minor),
            });
        }
        let builder = builder(software_gl, volume)?;
        let core = Arc::new(builder.build().map_err(|err| error("start", err))?);
        // SAFETY: eframe's GL context is current here, on each render call, and when Player is closed or dropped in on_exit. rsmpv owns the loader and keeps the core alive until its renderer is freed. ~keep
        let mut render = unsafe {
            OwnedRenderContext::new_opengl(
                core.clone(),
                false,
                Box::new(move |name| {
                    CString::new(name).map_or(std::ptr::null_mut(), |name| loader(&name).cast_mut())
                }),
            )
        }
        .map_err(|err| error("draw video", err))?;
        let update = repaint.clone();
        render.set_update_callback(move || update.request_repaint());
        core.set_wakeup_callback(move || repaint.request_repaint());
        observe(&core)?;
        load_file(&core, path)?;
        Ok(Self {
            render,
            media: Media {
                state: State {
                    volume: volume.clamp(0.0, 100.0),
                    ..State::default()
                },
                tracks: Node::default(),
            },
            diagnostics: std::env::var_os("FILEPAD_MPV_DIAGNOSTICS").is_some(),
        })
    }
}

impl Engine for Mpv {
    fn run(&mut self, command: Command) -> Result<(), String> {
        let result = run_command(self.render.core(), command);
        if result.is_ok() && self.diagnostics {
            let line = format!("Filepad player command: {command:?}\n");
            let _ = std::io::stderr().write_all(line.as_bytes());
        }
        result
    }

    fn state(&self) -> State {
        self.media.state
    }

    fn tracks(&self, kind: TrackKind) -> Vec<Track> {
        parse_tracks(self.media.tracks.clone(), kind)
    }

    fn poll_event(&mut self) -> Option<Event> {
        while let Some(event) = self.render.core().poll_event() {
            if self.diagnostics {
                self.diagnose(&event);
            }
            if let Some(event) = self.media.apply(event) {
                return Some(event);
            }
        }
        self.media.state.time = self.render.core().get_property("time-pos").ok();
        None
    }

    fn render(&mut self, target: Target) -> Result<(), String> {
        if !self.render.update() && !target.fresh {
            return Ok(());
        }
        self.render
            .render_opengl(
                OpenGlFbo {
                    fbo: target.framebuffer as i32,
                    width: target.width,
                    height: target.height,
                    internal_format: 0,
                },
                false,
                false,
            )
            .map_err(|err| format!("mpv couldn't draw the video: {err}"))
    }
}

impl Mpv {
    fn diagnose(&self, event: &MpvEvent) {
        let core = self.render.core();
        let line = match event {
            MpvEvent::FileLoaded => {
                let video = core.get_property::<i64>("vid").is_ok_and(|id| id > 0);
                let kind = if video { "video" } else { "audio-only" };
                format!("Filepad media loaded: {kind}\n")
            }
            MpvEvent::VideoReconfig => {
                let decoder = core.get_property::<String>("hwdec-current");
                format!("Filepad hwdec-current: {}\n", decoder.unwrap_or_default())
            }
            _ => return,
        };
        let _ = std::io::stderr().write_all(line.as_bytes());
    }
}

fn run_command(core: &rsmpv::Handle, command: Command) -> Result<(), String> {
    match command {
        Command::TogglePause if core.get_property::<bool>("eof-reached") == Ok(true) => core
            .command(&["seek", "0", "absolute+exact"])
            .and_then(|()| core.set_property("pause", false)),
        Command::TogglePause => core.command(&["cycle", "pause"]),
        Command::Seek(seconds) => core.command(&["seek", &seconds.to_string(), "relative"]),
        Command::SeekTo(seconds) => {
            core.command(&["seek", &seconds.max(0.0).to_string(), "absolute+exact"])
        }
        Command::Volume(percent) => core.set_property("volume", percent.clamp(0.0, 100.0)),
        Command::Mute(muted) => core.set_property("mute", muted),
        Command::Audio(id) => core.set_property("aid", id),
        Command::Subtitle(Some(id)) => core.set_property("sid", id),
        Command::Subtitle(None) => core.set_property("sid", "no"),
    }
    .map_err(|err| err.to_string())
}

fn parse_tracks(node: Node, kind: TrackKind) -> Vec<Track> {
    let Node::Array(nodes) = node else {
        return Vec::new();
    };
    nodes
        .into_iter()
        .filter_map(|node| {
            let Node::Map(fields) = node else {
                return None;
            };
            let field = |key: &str| {
                fields
                    .iter()
                    .find(|(k, _)| k == key)
                    .map(|(_, value)| value)
            };
            let text = |key| match field(key) {
                Some(Node::String(value)) => value.trim(),
                _ => "",
            };
            if text("type")
                != match kind {
                    TrackKind::Audio => "audio",
                    TrackKind::Subtitle => "sub",
                }
            {
                return None;
            }
            let Some(Node::Int64(id)) = field("id") else {
                return None;
            };
            let lang = text("lang");
            let language = match lang {
                "en" | "eng" => "English",
                "ja" | "jpn" => "Japanese",
                "th" | "tha" => "Thai",
                "zh" | "zho" | "chi" => "Chinese",
                "es" | "spa" => "Spanish",
                "fr" | "fra" | "fre" => "French",
                "de" | "deu" | "ger" => "German",
                "ko" | "kor" => "Korean",
                "ar" | "ara" => "Arabic",
                "hi" | "hin" => "Hindi",
                "pt" | "por" => "Portuguese",
                "ru" | "rus" => "Russian",
                "it" | "ita" => "Italian",
                "und" => "",
                _ => lang,
            };
            let title = text("title");
            let title = if title.eq_ignore_ascii_case(language) {
                ""
            } else {
                title
            };
            let mut label = [language, title]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" · ");
            if label.is_empty() {
                label = format!("Track {id}");
            }
            if field("external") == Some(&Node::Flag(true)) {
                label.push_str(" · External");
            }
            Some(Track {
                id: *id,
                label,
                selected: field("selected") == Some(&Node::Flag(true)),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests;
