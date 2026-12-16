use std::path::Path;

use egui::{Key, RichText, Ui, ViewportCommand};

use super::keyboard::hint;
use super::{Filepad, Overlay, Screen, Session, display_name};
use crate::embedded::editor::Editor;
use crate::embedded::mover::Mover;
use crate::embedded::mover::Phase;
use crate::embedded::terminal::{Stayed, Terminal};
use crate::embedded::{self, Control, EmbeddedApp, KeyboardPanel, NameApp, Purpose, Strip};
use crate::files::operation::Operation;
use crate::files::ops;
use crate::input::Input;
use crate::ui::keyboard::Meta;

impl Filepad {
    pub(super) fn open_terminal(&mut self, ctx: &egui::Context) {
        self.start_terminal(ctx);
    }

    pub(super) fn start_terminal(&mut self, ctx: &egui::Context) -> bool {
        self.leave_select_mode();
        if let Err(why) = self.terminal.open(ctx, self.browser.cwd()) {
            self.show_error(why);
            return false;
        }
        if let Err(stayed) = self.terminal.cd(self.browser.cwd()) {
            let dir = self.terminal.cwd().unwrap_or_default();
            let reason = match stayed {
                Stayed::Busy => "A program is running in the terminal",
                Stayed::OddName => "This folder's name has control characters",
                Stayed::NoShell => "The terminal isn't running",
            };
            self.show_info(format!(
                "{reason}, so the terminal stayed in {}",
                dir.display()
            ));
        }
        self.open_app(EmbeddedApp::Terminal);
        true
    }

    pub(super) fn open_app(&mut self, app: EmbeddedApp) {
        self.browser.forget_mount();
        self.keyboard.reset();
        self.keyboard.set_meta(match &app {
            EmbeddedApp::Terminal => Meta::TERMINAL,
            EmbeddedApp::Mover(_) => Meta::PASSWORD,
            _ => Meta::TEXT,
        });
        self.screen = Screen::App(Box::new(Session {
            app,
            control: 0,
            keys_focused: self.settings.keyboard_visible,
            pending_press: None,
            quit_after_close: false,
        }));
        self.egui_ctx.data_mut(|data| {
            for id in [name_field_id(), Editor::text_id()] {
                data.remove::<egui::text_edit::TextEditState>(id);
            }
        });
    }

    pub(super) fn close_app(&mut self) {
        let session = match std::mem::replace(&mut self.screen, Screen::Browser(Overlay::None)) {
            Screen::App(session) => session,
            browser @ Screen::Browser(_) => {
                self.screen = browser;
                return;
            }
        };
        match session.app {
            EmbeddedApp::Editor(editor) => {
                let notice = self.notice.take();
                self.open(self.browser.cwd().to_owned(), Some(&editor.path));
                self.notice = self.notice.take().or(notice);
            }
            EmbeddedApp::Terminal => {
                if let Some(dir) = self.terminal.moved_from(self.browser.cwd()) {
                    self.open(dir, None);
                }
            }
            EmbeddedApp::Player(mut player) => {
                player.finish_volume(&mut self.settings);
                self.egui_ctx
                    .send_viewport_cmd(ViewportCommand::Fullscreen(false));
                self.video.release();
                let notice = self.notice.take();
                self.open(self.browser.cwd().to_owned(), Some(&player.path));
                self.notice = self.notice.take().or(notice);
            }
            EmbeddedApp::Mover(_) => self.reload(),
            EmbeddedApp::Updater(_) => {}
            EmbeddedApp::Viewer(viewer) => {
                if let Some(path) = viewer.path() {
                    let notice = self.notice.take();
                    self.open(self.browser.cwd().to_owned(), Some(path));
                    self.notice = self.notice.take().or(notice);
                }
            }
            EmbeddedApp::Name(_) => {
                self.egui_ctx.data_mut(|data| {
                    data.remove::<egui::text_edit::TextEditState>(name_field_id());
                });
            }
        }
    }

    fn close_app_and_finish_quit(&mut self, ui: &Ui) {
        let quit = self
            .session()
            .is_some_and(|session| session.quit_after_close);
        self.close_app();
        if quit {
            ui.ctx().send_viewport_cmd(ViewportCommand::Close);
        }
    }

    pub(super) fn start(&mut self, operation: Operation) {
        self.leave_select_mode();
        let mover = Mover::start(operation, &self.egui_ctx);
        self.open_app(EmbeddedApp::Mover(mover));
    }

    fn mover_back(&mut self) {
        let Some(EmbeddedApp::Mover(mover)) = self.app_mut() else {
            return;
        };
        match &mover.phase {
            Phase::Running => mover.ask_to_cancel(),
            Phase::Confirming => mover.keep_going(),
            Phase::Asking(_) => mover.answer(true),
            Phase::Stopping => {}
            Phase::Ended(_) => self.close_app(),
        }
        if let Some(session) = self.session_mut() {
            session.control = 0;
        }
    }

    pub(super) fn request_close(&mut self) {
        if let Some(EmbeddedApp::Updater(updater)) = self.app_mut()
            && updater.updating()
        {
            updater.cancel();
            return;
        }
        if matches!(self.app(), Some(EmbeddedApp::Mover(_))) {
            self.mover_back();
            return;
        }
        if let Some(session) = self.session_mut()
            && let EmbeddedApp::Editor(editor) = &mut session.app
            && editor.is_dirty()
        {
            editor.confirming_close = true;
            session.control = 0;
        } else {
            self.close_app();
        }
    }

    pub(super) fn save_editor(&mut self) -> bool {
        let Some(EmbeddedApp::Editor(editor)) = self.app_mut() else {
            return false;
        };
        match editor.save().map(|()| format!("Saved {}", editor.name)) {
            Ok(saved) => {
                self.show_info(saved);
                true
            }
            Err(why) => {
                self.show_error(why);
                false
            }
        }
    }

    pub(super) fn app_input(&mut self, input: Input, ui: &Ui) {
        if let Some(EmbeddedApp::Player(player)) = self.app_mut() {
            let close = player.handle(input, ui.ctx());
            if close {
                self.close_app();
            }
            return;
        }
        if let Some(EmbeddedApp::Viewer(viewer)) = self.app_mut() {
            let close = viewer.handle(input, ui.input(|i| i.time));
            if close {
                self.close_app();
            }
            return;
        }
        let Some(session) = self.session() else {
            return;
        };
        if matches!(&session.app, EmbeddedApp::Mover(mover) if !mover.shown())
            || session.app.controls().is_empty()
        {
            return;
        }
        let confirming = matches!(&session.app, EmbeddedApp::Editor(e) if e.confirming_close);
        let terminal = matches!(session.app, EmbeddedApp::Terminal);
        let controls = session.app.controls();
        let control = session.control;
        self.notice = None;
        if self.keyboard_input(input, ui) {
            return;
        }
        match input {
            Input::Left | Input::Right => {
                if let Some(session) = self.session_mut() {
                    session.control = if input == Input::Left {
                        control.saturating_sub(1)
                    } else {
                        (control + 1).min(controls.len() - 1)
                    };
                }
            }
            Input::Confirm => self.run_control(controls[control], ui),
            Input::Back if confirming => self.run_control(Control::Cancel, ui),
            Input::Back => self.request_close(),
            Input::ScrollUp | Input::ScrollDown if !confirming => {
                let up = input == Input::ScrollUp;
                if terminal {
                    self.terminal.scroll(if up { 1 } else { -1 });
                } else if matches!(self.app(), Some(EmbeddedApp::Editor(_))) {
                    Editor::move_cursor(ui.ctx(), up);
                }
            }
            _ => {}
        }
    }

    pub(super) fn run_control(&mut self, control: Control, ui: &Ui) {
        match control {
            Control::Rename | Control::Create | Control::Compress | Control::Extract => {
                self.submit_name();
            }
            Control::Reveal | Control::Conceal => {
                if let Some(NameApp {
                    purpose: Purpose::Password { reveal, .. },
                    ..
                }) = self.name_app_mut()
                {
                    *reveal = control == Control::Reveal;
                }
            }
            Control::Stop => {
                if let Some(EmbeddedApp::Mover(mover)) = self.app_mut() {
                    mover.stop();
                }
            }
            Control::KeepGoing | Control::Skip => self.mover_back(),
            Control::Hide => self.close_app(),
            Control::Exit => {
                self.close_app();
                self.terminal.exit();
            }
            Control::Cancel if matches!(self.app(), Some(EmbeddedApp::Updater(_))) => {
                self.request_close();
            }
            Control::Cancel if matches!(self.app(), Some(EmbeddedApp::Mover(_))) => {
                self.mover_back();
            }
            Control::Cancel => {
                let visible = self.settings.keyboard_visible;
                if let Some(session) = self.session_mut()
                    && let EmbeddedApp::Editor(editor) = &mut session.app
                {
                    editor.confirming_close = false;
                    session.control = 0;
                    session.quit_after_close = false;
                    session.keys_focused = visible;
                } else {
                    self.close_app();
                }
            }
            Control::Close => self.request_close(),
            Control::Save => {
                let closing =
                    matches!(self.app(), Some(EmbeddedApp::Editor(e)) if e.confirming_close);
                if self.save_editor() && closing {
                    self.close_app_and_finish_quit(ui);
                }
            }
            Control::Discard => self.close_app_and_finish_quit(ui),
            Control::Keyboard => self.set_keyboard_visible(!self.settings.keyboard_visible),
            Control::Update => self.start_update(),
            Control::SkipVersion => self.set_skip(true),
            Control::Unskip => self.set_skip(false),
            Control::Restart => self.restart(ui.ctx()),
            Control::Later => self.close_app(),
            Control::Previous
            | Control::Next
            | Control::Fit
            | Control::Actual
            | Control::Rotate => {}
        }
    }

    pub(super) fn submit_name(&mut self) {
        if let Some(EmbeddedApp::Mover(mover)) = self.app_mut() {
            mover.answer(false);
            return;
        }
        let Some(EmbeddedApp::Name(app)) = self.app_mut() else {
            return;
        };
        let result = match &app.purpose {
            Purpose::Rename { name, .. } if app.text == *name => {
                self.close_app();
                return;
            }
            Purpose::Rename { from, name } => ops::rename(from, &app.text)
                .map(|to| (to, format!("Renamed {name} to {}", app.text))),
            Purpose::Label { .. } => {
                let (folder, text) = (app.dir.clone(), app.text.clone());
                self.close_app();
                self.label_folder(&folder, &text);
                return;
            }
            Purpose::NewFile | Purpose::NewFolder => {
                let folder = matches!(app.purpose, Purpose::NewFolder);
                ops::create(&app.dir, &app.text, folder).map(|path| {
                    let created = display_name(&path);
                    let text = if created == app.text {
                        format!("Created {created}")
                    } else {
                        format!("Created {created} ({} was taken)", app.text)
                    };
                    (path, text)
                })
            }
            Purpose::Password { .. } => return,
            Purpose::Compress { items, .. } => match ops::available(&app.dir, &app.text) {
                Ok(to) => {
                    let items = items.clone();
                    self.close_app();
                    self.start(Operation::Compress { items, to });
                    return;
                }
                Err(why) => Err(why),
            },
        };
        match result {
            Ok((path, text)) => {
                self.close_app();
                self.leave_select_mode();
                self.open(self.browser.cwd().to_owned(), Some(&path));
                self.show_info(text);
            }
            Err(why) => app.error = Some(why.to_string()),
        }
    }

    fn player_view(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) -> bool {
        let Screen::App(session) = &mut self.screen else {
            return false;
        };
        let EmbeddedApp::Player(player) = &mut session.app else {
            return false;
        };
        let video = &mut self.video;
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| video.show(player, ui, frame));
        player.save_volume(&mut self.settings);
        true
    }

    fn viewer_view(&mut self, ui: &mut Ui) -> bool {
        let Screen::App(session) = &mut self.screen else {
            return false;
        };
        let EmbeddedApp::Viewer(viewer) = &mut session.app else {
            return false;
        };
        let now = ui.input(|i| i.time);
        viewer.update(ui.ctx());
        if let Some(remaining) = viewer.strip.tick(now) {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(remaining));
        }
        if !viewer.strip.visible {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| viewer.show(ui, now));
            return true;
        }
        let controls = viewer.controls();
        let title = viewer.title();
        let strip = Strip {
            controls,
            selected: Some(viewer.control),
            hint: viewer.hint(),
            notice: self
                .notice
                .as_ref()
                .map(|n| (n.text.as_str(), n.is_error))
                .or(viewer.edge.map(|edge| (edge, false))),
        };
        let output = embedded::frame(ui, &title, strip, None, |ui| viewer.show(ui, now));
        if let Some(i) = output.control {
            viewer.control = i;
            if viewer.run(controls[i], now) {
                self.close_app();
            }
        }
        true
    }

    pub(super) fn app_view(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        if self.player_view(ui, frame) || self.viewer_view(ui) {
            return;
        }
        if let Some(press) = self.session_mut().and_then(|s| s.pending_press.take()) {
            self.run_press(press, ui);
        }
        let shown = self.keyboard_shown();
        let selection = self.has_text_selection(ui.ctx());
        let available = move |meta: Meta| !meta.needs_selection() || selection;
        let Screen::App(session) = &mut self.screen else {
            return;
        };
        let keys_focused = shown && session.keys_focused;
        let app = &mut session.app;
        let controls = app.controls();
        let (title, hint, question) =
            chrome(app, &self.terminal, self.browser.cwd(), shown, keys_focused);
        let strip = Strip {
            controls,
            selected: (!keys_focused).then_some(session.control),
            hint,
            notice: self
                .notice
                .as_ref()
                .map(|n| (n.text.as_str(), n.is_error))
                .or(question.as_deref().map(|q| (q, false))),
        };
        let panel = shown.then_some(KeyboardPanel {
            keyboard: &mut self.keyboard,
            focused: keys_focused,
            available: &available,
        });
        let terminal = &mut self.terminal;
        let mut cancelled = false;
        let output = embedded::frame(ui, &title, strip, panel, |ui| match app {
            EmbeddedApp::Name(name) => cancelled = name_field(ui, name),
            EmbeddedApp::Terminal => terminal.show(ui, true),
            EmbeddedApp::Editor(editor) => editor.show(ui),
            EmbeddedApp::Mover(mover) => match mover.asking() {
                Some(name) => cancelled = name_field(ui, name),
                None => mover.show(ui),
            },
            EmbeddedApp::Updater(updater) => updater.show(ui),
            EmbeddedApp::Player(_) | EmbeddedApp::Viewer(_) => {}
        });
        if let Some(press) = output.press {
            if let Some(session) = self.session_mut() {
                session.keys_focused = true;
                session.pending_press = Some(press);
            }
            ui.ctx().request_repaint();
        }
        if let Some(i) = output.control {
            if let Some(session) = self.session_mut() {
                session.control = i;
                session.keys_focused = false;
            }
            self.run_control(controls[i], ui);
        } else if cancelled && matches!(self.app(), Some(EmbeddedApp::Mover(_))) {
            self.mover_back();
        } else if cancelled {
            self.close_app();
        }
    }
}

fn chrome(
    app: &EmbeddedApp,
    terminal: &Terminal,
    cwd: &Path,
    shown: bool,
    keys_focused: bool,
) -> (String, &'static str, Option<String>) {
    let hint = |hidden| hint(shown, keys_focused, hidden);
    match app {
        EmbeddedApp::Name(name) => (
            name.title(),
            hint("A  Select    B  Cancel    Start  Keyboard"),
            None,
        ),
        EmbeddedApp::Terminal => (
            format!(
                "Terminal · {}",
                terminal.cwd().as_deref().unwrap_or(cwd).display()
            ),
            hint("A  Select    B  Hide    Start  Keyboard    Right stick  Scroll"),
            None,
        ),
        EmbeddedApp::Editor(editor) if editor.confirming_close => (
            editor.title(),
            "A  Select    B  Back to editing",
            Some(format!("Save the changes to {}?", editor.name)),
        ),
        EmbeddedApp::Editor(editor) => (
            editor.title(),
            hint("A  Select    B  Close    Start  Keyboard    Right stick  Move the cursor"),
            None,
        ),
        EmbeddedApp::Player(player) => (player.name.clone(), "", None),
        EmbeddedApp::Updater(updater) => (updater.title(), updater.hint(), None),
        EmbeddedApp::Viewer(viewer) => (viewer.title(), viewer.hint(), None),
        EmbeddedApp::Mover(mover) => {
            let hint = match &mover.phase {
                Phase::Running => "A  Select    B  Cancel",
                Phase::Confirming => "A  Select    B  Keep going",
                Phase::Asking(_) => hint("A  Select    B  Skip    Start  Keyboard"),
                Phase::Stopping => "",
                Phase::Ended(_) => "A  Close    B  Close",
            };
            (mover.title.clone(), hint, mover.question())
        }
    }
}

pub(super) fn name_field_id() -> egui::Id {
    egui::Id::unique("name-field")
}

pub(super) fn name_field(ui: &mut Ui, rename: &mut NameApp) -> bool {
    let id = name_field_id();
    let mut cancelled = false;
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() * 0.25);
        let hidden = matches!(rename.purpose, Purpose::Password { reveal: false, .. });
        let response = ui.add(
            egui::TextEdit::singleline(&mut rename.text)
                .id(id)
                .password(hidden)
                .desired_width(ui.available_width().min(800.0))
                .font(egui::FontId::proportional(28.0)),
        );
        response.request_focus();
        if let Some(chars) = rename.select_chars.take()
            && let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), id)
        {
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::new(egui::text::CharIndex(0)),
                    egui::text::CCursor::new(egui::text::CharIndex(chars)),
                )));
            state.store(ui.ctx(), id);
        }
        if response.changed() {
            rename.error = None;
        }
        cancelled = ui.input(|i| i.key_pressed(Key::Escape));
        ui.add_space(12.0);
        match &rename.purpose {
            Purpose::Rename { name, .. } => {
                ui.label(RichText::new(format!("Currently {name}")).weak());
            }
            Purpose::Label { .. } => {
                let hint = format!(
                    "The sidebar's name for {}. Leave it empty to use the folder's own name",
                    rename.dir.display()
                );
                ui.label(RichText::new(hint).weak());
            }
            Purpose::Password { archive, .. } => {
                let name = archive.file_name().unwrap_or_default().display();
                ui.label(RichText::new(format!("{name} is password-protected")).weak());
            }
            _ => {}
        }
        if let Some(error) = &rename.error {
            ui.add_space(6.0);
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
    });
    cancelled
}
