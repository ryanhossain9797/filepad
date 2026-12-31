use std::path::{Path, PathBuf};

use egui::{Ui, ViewportCommand};

use super::keyboard::hint;
use super::working::{self, AfterShell, Done};
use super::{Filepad, Overlay, Screen, Session, display_name};
use crate::embedded::editor::{self, Closing, Editor};
use crate::embedded::mover::{self, Mover, Phase};
use crate::embedded::name::{self, name_field, name_field_id};
use crate::embedded::terminal::{self, StartError, Started, Stayed, Terminal};
use crate::embedded::updater;
use crate::embedded::{self, EmbeddedApp, KeyboardPanel, Purpose, Strip};
use crate::files::operation::Operation;
use crate::files::ops;
use crate::input::Input;
use crate::ui::keyboard::Meta;
use crate::ui::widgets::Ink;
use crate::worker;

enum Handled {
    Name(name::Control),
    Terminal(terminal::Control),
    Editor(editor::Outcome),
    Mover(mover::Outcome),
    Updater(updater::Outcome),
}

impl Filepad {
    pub(super) fn open_terminal(&mut self) {
        self.start_terminal(AfterShell::Show);
    }

    pub(super) fn start_terminal(&mut self, then: AfterShell) {
        self.leave_select_mode();
        if self.terminal.running() {
            self.show_terminal_then(then);
            return;
        }
        let dir = self.browser.cwd().to_owned();
        let launch = self.terminal.launch(&self.egui_ctx, &dir);
        let crashed = "The shell couldn't start: starting it crashed".to_owned();
        self.work(
            dir,
            "Terminal",
            "Starting the terminal",
            working::error(crashed),
            move |_| Done::Shell {
                started: Box::new(launch.start()),
                then,
            },
        );
    }

    pub(super) fn shell_started(
        &mut self,
        started: Box<Result<Started, StartError>>,
        then: AfterShell,
    ) {
        match *started {
            Ok(started) => {
                self.terminal.install(started);
                self.show_terminal_then(then);
            }
            Err(why) => self.show_error(why),
        }
    }

    fn show_terminal_then(&mut self, then: AfterShell) {
        self.show_terminal();
        if let AfterShell::Run { script, name } = then {
            self.type_script(&script, &name);
        }
    }

    fn show_terminal(&mut self) {
        if let Err(stayed) = self
            .terminal
            .cd(self.browser.cwd(), self.browser.resolved())
        {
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
    }

    pub(super) fn open_app(&mut self, app: EmbeddedApp) {
        self.browser.forget_mount();
        self.keyboard.reset();
        self.keyboard.set_meta(app.keys());
        self.screen = Screen::App(Box::new(Session {
            app,
            control: 0,
            keys_focused: self.settings.keyboard_visible(),
            pending_press: None,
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
                if let Some(dir) = self.terminal.moved_from(self.browser.resolved()) {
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

    pub(super) fn start(&mut self, operation: Operation) {
        self.leave_select_mode();
        let mover = Mover::start(operation, &self.egui_ctx, self.wake.clone());
        self.open_app(EmbeddedApp::Mover(mover));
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
        let count = session.app.buttons().len();
        if !session.app.shown() || count == 0 {
            return;
        }
        let confirming = matches!(&session.app, EmbeddedApp::Editor(e) if !e.typing());
        let terminal = matches!(session.app, EmbeddedApp::Terminal);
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
                        (control + 1).min(count - 1)
                    };
                }
            }
            Input::Confirm => self.run_control(control, ui),
            Input::Back => self.back(ui),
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

    fn run_control(&mut self, index: usize, ui: &Ui) {
        let ctx = ui.ctx().clone();
        let handled = self.app_mut().and_then(|app| match app {
            EmbeddedApp::Name(name) => name.controls().get(index).copied().map(Handled::Name),
            EmbeddedApp::Terminal => terminal::CONTROLS
                .get(index)
                .copied()
                .map(Handled::Terminal),
            EmbeddedApp::Editor(editor) => {
                let control = *editor.controls().get(index)?;
                Some(Handled::Editor(editor.run(control)))
            }
            EmbeddedApp::Mover(mover) => {
                let control = *mover.controls().get(index)?;
                Some(Handled::Mover(mover.run(control)))
            }
            EmbeddedApp::Updater(updater) => {
                let control = *updater.controls().get(index)?;
                Some(Handled::Updater(updater.run(control, &ctx)))
            }
            EmbeddedApp::Player(_) | EmbeddedApp::Viewer(_) => None,
        });
        if let Some(handled) = handled {
            self.handle_app(handled, &ctx);
        }
    }

    fn back(&mut self, ui: &Ui) {
        let handled = self.app_mut().and_then(|app| match app {
            EmbeddedApp::Name(_) => Some(Handled::Name(name::BACK)),
            EmbeddedApp::Terminal => Some(Handled::Terminal(terminal::BACK)),
            EmbeddedApp::Editor(editor) => Some(Handled::Editor(editor.back())),
            EmbeddedApp::Mover(mover) => Some(Handled::Mover(mover.back())),
            EmbeddedApp::Updater(updater) => Some(Handled::Updater(updater.back())),
            EmbeddedApp::Player(_) | EmbeddedApp::Viewer(_) => None,
        });
        if let Some(handled) = handled {
            self.handle_app(handled, ui.ctx());
        }
    }

    pub(super) fn poll_jobs(&mut self, ctx: &egui::Context) {
        if self.poll_operations() {
            ctx.request_repaint();
        }
        if self.poll_working() {
            ctx.request_repaint();
            return;
        }
        let changed = match &mut self.screen {
            Screen::App(session) => match &mut session.app {
                EmbeddedApp::Name(name) => match name.poll() {
                    Some((wanted, result)) => {
                        self.submitted(&wanted, result);
                        true
                    }
                    None => false,
                },
                EmbeddedApp::Editor(editor) => match editor.poll() {
                    Some(outcome) => {
                        self.handle_app(Handled::Editor(outcome), ctx);
                        true
                    }
                    None => false,
                },
                _ => false,
            },
            Screen::Browser(_) => false,
        };
        if changed {
            ctx.request_repaint();
        }
    }

    fn handle_app(&mut self, handled: Handled, ctx: &egui::Context) {
        if let Handled::Name(control) = handled
            && control != name::Control::Keyboard
            && matches!(self.app(), Some(EmbeddedApp::Name(app)) if app.busy())
        {
            return;
        }
        match handled {
            Handled::Name(
                name::Control::Rename | name::Control::Create | name::Control::Compress,
            ) => {
                self.submit_name(ctx);
            }
            Handled::Name(name::Control::Cancel) | Handled::Terminal(terminal::Control::Hide) => {
                self.close_app();
            }
            Handled::Name(name::Control::Keyboard)
            | Handled::Terminal(terminal::Control::Keyboard)
            | Handled::Mover(mover::Outcome::Keyboard)
            | Handled::Editor(editor::Outcome::Keyboard) => {
                self.set_keyboard_visible(!self.settings.keyboard_visible());
            }
            Handled::Terminal(terminal::Control::Exit) => {
                self.close_app();
                self.terminal.exit();
            }
            Handled::Mover(mover::Outcome::Stay)
            | Handled::Updater(updater::Outcome::Stay)
            | Handled::Editor(editor::Outcome::Stay) => {}
            Handled::Mover(mover::Outcome::Focus)
            | Handled::Updater(updater::Outcome::Focus)
            | Handled::Editor(editor::Outcome::Asked) => {
                self.focus_first_control();
            }
            Handled::Mover(mover::Outcome::Close) | Handled::Updater(updater::Outcome::Close) => {
                self.close_app();
            }
            Handled::Updater(updater::Outcome::Skip(version)) => {
                self.focus_first_control();
                if let Err(why) = self.settings.set_ignore_until(version) {
                    self.show_error(why);
                }
            }
            Handled::Updater(updater::Outcome::Restart) => self.restart(ctx),
            Handled::Editor(editor::Outcome::Saved(saved)) => self.show_info(saved),
            Handled::Editor(editor::Outcome::Failed(why)) => self.show_error(why),
            Handled::Editor(editor::Outcome::Opened) => self.leave_select_mode(),
            Handled::Editor(editor::Outcome::Busy(why)) => self.show_info(why),
            Handled::Editor(editor::Outcome::Unopened(why)) => {
                self.screen = Screen::Browser(Overlay::None);
                self.show_error(why);
            }
            Handled::Editor(
                outcome @ (editor::Outcome::Resumed | editor::Outcome::Reloaded(_)),
            ) => {
                if let editor::Outcome::Reloaded(reloaded) = outcome {
                    self.show_info(reloaded);
                }
                self.focus_first_control();
                let visible = self.settings.keyboard_visible();
                if let Some(session) = self.session_mut() {
                    session.keys_focused = visible;
                }
            }
            Handled::Editor(editor::Outcome::Close { closing, saved }) => {
                if let Some(saved) = saved {
                    self.show_info(saved);
                }
                self.close_app();
                if closing == Closing::Quit {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
        }
    }

    fn focus_first_control(&mut self) {
        if let Some(session) = self.session_mut() {
            session.control = 0;
        }
    }

    pub(super) fn submit(&mut self, ui: &Ui) {
        if let Some(EmbeddedApp::Mover(mover)) = self.app_mut() {
            let outcome = mover.run(mover::Control::Extract);
            self.handle_app(Handled::Mover(outcome), ui.ctx());
        } else {
            self.submit_name(ui.ctx());
        }
    }

    pub(super) fn submit_name(&mut self, ctx: &egui::Context) {
        let Some(EmbeddedApp::Name(app)) = self.app_mut() else {
            return;
        };
        if app.busy() {
            return;
        }
        match &app.purpose {
            Purpose::Rename { name, .. } if app.text == *name => self.close_app(),
            Purpose::Label { .. } => {
                let (folder, text) = (app.dir.clone(), app.text.clone());
                self.close_app();
                self.label_folder(&folder, &text);
            }
            Purpose::Password { .. } => {}
            Purpose::Rename { .. }
            | Purpose::NewFile
            | Purpose::NewFolder
            | Purpose::Compress { .. } => {
                app.start(embedded::wake(ctx));
                ctx.request_repaint_after(worker::SHOW_AFTER);
            }
        }
    }

    fn submitted(&mut self, wanted: &str, result: Result<PathBuf, ops::NameError>) {
        let Some(EmbeddedApp::Name(app)) = self.app() else {
            return;
        };
        match (&app.purpose, result) {
            (Purpose::Compress { items, .. }, Ok(to)) => {
                let items = items.clone();
                self.close_app();
                self.start(Operation::Compress { items, to });
            }
            (Purpose::Rename { name, .. }, result) => {
                let text = format!("Renamed {name} to {wanted}");
                self.named(result.map(|to| (to, text)));
            }
            (_, result) => self.named(result.map(|path| {
                let created = display_name(&path);
                let text = if created == wanted {
                    format!("Created {created}")
                } else {
                    format!("Created {created} ({wanted} was taken)")
                };
                (path, text)
            })),
        }
    }

    fn named(&mut self, result: Result<(PathBuf, String), ops::NameError>) {
        match result {
            Ok((path, text)) => {
                self.close_app();
                self.leave_select_mode();
                self.open(self.browser.cwd().to_owned(), Some(&path));
                self.show_info(text);
            }
            Err(why) => {
                if let Some(EmbeddedApp::Name(app)) = self.app_mut() {
                    app.error = Some(why.to_string());
                }
            }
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
        let buttons: Vec<_> = controls.iter().map(|c| (c.button(), Ink::Plain)).collect();
        let title = viewer.title();
        let strip = Strip {
            controls: &buttons,
            selected: Some(viewer.control),
            hint: viewer.hint(),
            notice: self
                .notice
                .as_ref()
                .map(|n| (n.text.as_str(), n.ink()))
                .or(viewer.edge.map(|edge| (edge, Ink::Plain))),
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
        let buttons = app.buttons();
        let (title, hint, question) =
            chrome(app, &self.terminal, self.browser.cwd(), shown, keys_focused);
        let question_ink = match app {
            EmbeddedApp::Editor(editor) => editor.question_ink(),
            _ => Ink::Plain,
        };
        let strip = Strip {
            controls: &buttons,
            selected: (!keys_focused).then_some(session.control),
            hint,
            notice: self
                .notice
                .as_ref()
                .map(|n| (n.text.as_str(), n.ink()))
                .or(question.as_deref().map(|q| (q, question_ink))),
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
            self.notice = None;
            if let Some(session) = self.session_mut() {
                session.control = i;
                session.keys_focused = false;
            }
            self.run_control(i, ui);
        } else if cancelled {
            self.back(ui);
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
            name.note(),
        ),
        EmbeddedApp::Terminal => (
            format!(
                "Terminal · {}",
                terminal.cwd().as_deref().unwrap_or(cwd).display()
            ),
            hint("A  Select    B  Hide    Start  Keyboard    Right stick  Scroll"),
            None,
        ),
        EmbeddedApp::Editor(editor) if editor.opening() => {
            (editor.title(), "A  Close    B  Close", None)
        }
        EmbeddedApp::Editor(editor) if !editor.typing() => (
            editor.title(),
            "A  Select    B  Back to editing",
            editor.question(),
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
