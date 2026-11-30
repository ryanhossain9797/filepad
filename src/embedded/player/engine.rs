#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackKind {
    Audio,
    Subtitle,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Track {
    pub id: i64,
    pub label: String,
    pub selected: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    TogglePause,
    Seek(f64),
    SeekTo(f64),
    Volume(f64),
    Mute(bool),
    Audio(i64),
    Subtitle(Option<i64>),
    SubtitleDelay(f64),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct State {
    pub loaded: bool,
    pub has_video: bool,
    pub time: Option<f64>,
    pub duration: Option<f64>,
    pub paused: bool,
    pub seekable: bool,
    pub ended: bool,
    pub volume: f64,
    pub muted: bool,
    pub sub_delay: f64,
}

#[derive(Debug, PartialEq)]
pub enum Event {
    Failed(String),
}

#[derive(Clone, Copy, Debug)]
pub struct Target {
    pub framebuffer: u32,
    pub width: i32,
    pub height: i32,
    pub fresh: bool,
}

pub trait Engine {
    fn run(&mut self, command: Command) -> Result<(), String>;
    fn state(&self) -> State;
    fn tracks(&self, kind: TrackKind) -> Vec<Track>;
    fn poll_event(&mut self) -> Option<Event>;
    fn render(&mut self, target: Target) -> Result<(), String>;
}
