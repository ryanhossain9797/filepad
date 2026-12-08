pub mod editor;
pub mod mover;
pub mod player;
pub mod terminal;
pub mod typing;
pub mod updater;
pub mod viewer;

use std::path::PathBuf;

use egui::{FontId, Ui};

use self::editor::Editor;
use self::mover::Mover;
use self::player::Player;
use self::updater::Updater;
use self::viewer::Viewer;
use crate::files::ops;
use crate::ui::keyboard::{self, Keyboard, Meta, Press};
use crate::ui::widgets::{self, Icon, Marquee};

pub enum EmbeddedApp {
    Name(NameApp),
    Terminal,
    Editor(Editor),
    Player(Player),
    Mover(Mover),
    Viewer(Viewer),
    Updater(Updater),
}

impl EmbeddedApp {
    pub fn controls(&self) -> &'static [Control] {
        match self {
            EmbeddedApp::Name(app) => match app.purpose {
                Purpose::Rename { .. } | Purpose::Label { .. } => {
                    &[Control::Rename, Control::Cancel, Control::Keyboard]
                }
                Purpose::NewFile | Purpose::NewFolder => {
                    &[Control::Create, Control::Cancel, Control::Keyboard]
                }
                Purpose::Compress { .. } => {
                    &[Control::Compress, Control::Cancel, Control::Keyboard]
                }
                Purpose::Password { .. } => &[Control::Cancel],
            },
            EmbeddedApp::Terminal => &[Control::Hide, Control::Exit, Control::Keyboard],
            EmbeddedApp::Editor(editor) if editor.confirming_close => {
                &[Control::Save, Control::Discard, Control::Cancel]
            }
            EmbeddedApp::Editor(_) => &[Control::Save, Control::Close, Control::Keyboard],
            EmbeddedApp::Player(_) => &[],
            EmbeddedApp::Mover(mover) => mover.controls(),
            EmbeddedApp::Viewer(viewer) => viewer.controls(),
            EmbeddedApp::Updater(updater) => updater.controls(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Rename,
    Create,
    Compress,
    Extract,
    Reveal,
    Conceal,
    Cancel,
    Hide,
    Exit,
    Close,
    Save,
    Discard,
    Keyboard,
    Stop,
    KeepGoing,
    Skip,
    Previous,
    Next,
    Fit,
    Actual,
    Rotate,
    Update,
    SkipVersion,
    Unskip,
    Restart,
    Later,
}

impl Control {
    fn option(self) -> (Icon, &'static str) {
        match self {
            Control::Rename => (Icon::Check, "Rename"),
            Control::Create => (Icon::Check, "Create"),
            Control::Compress => (Icon::Compress, "Compress"),
            Control::Extract => (Icon::Extract, "Extract"),
            Control::Reveal => (Icon::Reveal, "Show"),
            Control::Conceal => (Icon::Conceal, "Hide"),
            Control::Cancel => (Icon::Back, "Cancel"),
            Control::Hide => (Icon::Back, "Hide"),
            Control::Exit => (Icon::Clear, "Exit"),
            Control::Close => (Icon::Back, "Close"),
            Control::Save => (Icon::Save, "Save"),
            Control::Discard => (Icon::Clear, "Discard"),
            Control::Keyboard => (Icon::Keyboard, "Keyboard"),
            Control::Stop => (Icon::Clear, "Stop"),
            Control::KeepGoing => (Icon::Check, "Keep going"),
            Control::Skip => (Icon::Back, "Skip"),
            Control::Previous => (Icon::Previous, "Previous"),
            Control::Next => (Icon::Next, "Next"),
            Control::Fit => (Icon::ZoomOut, "Fit"),
            Control::Actual => (Icon::ZoomReset, "100%"),
            Control::Rotate => (Icon::Rotate, "Rotate"),
            Control::Update => (Icon::Extract, "Update"),
            Control::SkipVersion => (Icon::Clear, "Skip this version"),
            Control::Unskip => (Icon::Check, "Stop skipping"),
            Control::Restart => (Icon::Rotate, "Restart"),
            Control::Later => (Icon::Back, "Later"),
        }
    }
}

pub enum Purpose {
    Rename { from: PathBuf, name: String },
    Label { label: String },
    NewFile,
    NewFolder,
    Compress { items: Vec<PathBuf>, title: String },
    Password { archive: PathBuf, reveal: bool },
}

pub struct NameApp {
    pub purpose: Purpose,
    pub dir: PathBuf,
    pub text: String,
    pub select_chars: Option<usize>,
    pub error: Option<String>,
}

impl NameApp {
    pub fn rename(from: PathBuf, name: String, is_file: bool) -> Self {
        let selected = match name.rsplit_once('.') {
            Some((stem, _)) if is_file && !stem.is_empty() => stem,
            _ => &name,
        };
        Self {
            select_chars: Some(selected.chars().count()),
            text: name.clone(),
            dir: from.parent().map_or_default(PathBuf::from),
            purpose: Purpose::Rename { from, name },
            error: None,
        }
    }

    pub fn label(folder: PathBuf, label: String) -> Self {
        Self {
            select_chars: Some(label.chars().count()),
            text: label.clone(),
            dir: folder,
            purpose: Purpose::Label { label },
            error: None,
        }
    }

    pub fn create(dir: PathBuf, folder: bool) -> Self {
        let (purpose, suggested) = if folder {
            (Purpose::NewFolder, "New folder")
        } else {
            (Purpose::NewFile, "New file.txt")
        };
        let text = ops::free_name(&dir.join(suggested))
            .file_name()
            .map_or_else(
                || suggested.to_owned(),
                |n| n.to_string_lossy().into_owned(),
            );
        let selected = match text.rsplit_once('.') {
            Some((stem, _)) if !folder => stem,
            _ => text.as_str(),
        };
        Self {
            select_chars: Some(selected.chars().count()),
            purpose,
            dir,
            text,
            error: None,
        }
    }

    pub fn compress(dir: PathBuf, items: Vec<PathBuf>, title: String, single_file: bool) -> Self {
        let base = match items.as_slice() {
            [one] => {
                let name = one
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                match name.rsplit_once('.') {
                    Some((stem, _)) if single_file && !stem.is_empty() => stem.to_owned(),
                    _ => name,
                }
            }
            _ => dir.file_name().map_or_else(
                || "Archive".to_owned(),
                |n| n.to_string_lossy().into_owned(),
            ),
        };
        Self {
            select_chars: Some(base.chars().count()),
            text: format!("{base}.zip"),
            purpose: Purpose::Compress { items, title },
            dir,
            error: None,
        }
    }

    pub fn password(archive: PathBuf, wrong: bool) -> Self {
        Self {
            select_chars: None,
            text: String::new(),
            dir: archive.parent().map_or_default(PathBuf::from),
            error: wrong.then(|| "Wrong password, try again".to_owned()),
            purpose: Purpose::Password {
                archive,
                reveal: false,
            },
        }
    }

    pub fn revealed(&self) -> bool {
        matches!(self.purpose, Purpose::Password { reveal: true, .. })
    }

    pub fn title(&self) -> String {
        match &self.purpose {
            Purpose::Rename { name, .. } => format!("Rename · {name}"),
            Purpose::Label { label, .. } => format!("Sidebar name · {label}"),
            Purpose::NewFile => format!("New file · {}", self.dir.display()),
            Purpose::NewFolder => format!("New folder · {}", self.dir.display()),
            Purpose::Compress { title, .. } => format!("Compress · {title}"),
            Purpose::Password { archive, .. } => format!(
                "Password · {}",
                archive.file_name().unwrap_or_default().display()
            ),
        }
    }
}

pub struct KeyboardPanel<'a> {
    pub keyboard: &'a mut Keyboard,
    pub focused: bool,
    pub available: &'a dyn Fn(Meta) -> bool,
}

#[derive(Clone, Copy)]
pub struct Strip<'a> {
    pub controls: &'a [Control],
    pub selected: Option<usize>,
    pub hint: &'a str,
    pub notice: Option<(&'a str, bool)>,
}

#[derive(Default)]
pub struct FrameOutput {
    pub control: Option<usize>,
    pub press: Option<Press>,
}

pub fn frame(
    ui: &mut Ui,
    title: &str,
    strip: Strip<'_>,
    keyboard: Option<KeyboardPanel<'_>>,
    content: impl FnOnce(&mut Ui),
) -> FrameOutput {
    let Strip {
        controls,
        selected,
        hint,
        notice,
    } = strip;
    egui::Panel::top("app-title")
        .frame(widgets::card(ui))
        .show_separator_line(false)
        .show(ui, |ui| {
            let fade = widgets::card_fill(ui.visuals());
            let strong = ui.visuals().strong_text_color();
            ui.add_space(8.0);
            ui.add(Marquee::new(title, FontId::proportional(20.0), strong, fade).salt("title"));
            ui.add_space(8.0);
        });

    let mut output = FrameOutput::default();
    if let Some(panel) = keyboard {
        let screen = ui.ctx().content_rect();
        let height = keyboard::height(screen.width(), screen.height());
        egui::Panel::bottom("keyboard")
            .exact_size(height)
            .resizable(false)
            .show(ui, |ui| {
                output.press =
                    panel
                        .keyboard
                        .show(ui, screen.height(), panel.focused, panel.available);
            });
    }

    egui::Panel::bottom("app-controls")
        .frame(widgets::card(ui))
        .show_separator_line(false)
        .show(ui, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for (i, control) in controls.iter().enumerate() {
                    if widgets::bar_button(ui, control.option(), selected == Some(i)).clicked() {
                        output.control = Some(i);
                    }
                }
                ui.add_space(12.0);
                let fade = widgets::card_fill(ui.visuals());
                let weak = ui.visuals().weak_text_color();
                match notice {
                    Some((text, is_error)) => {
                        let color = widgets::notice_color(ui, is_error);
                        ui.add(Marquee::new(text, widgets::body(ui), color, fade).salt("notice"));
                    }
                    None => {
                        ui.add(Marquee::new(hint, widgets::body(ui), weak, fade).salt("hint"));
                    }
                }
            });
            ui.add_space(6.0);
        });

    egui::CentralPanel::default().show(ui, content);
    output
}
