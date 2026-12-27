mod menu;

use egui::{FontId, RichText, Ui, vec2};

use self::menu::{Look, Menu, grid_width};
use crate::files::entries::{self, Entry};
use crate::input::Input;
use crate::ui::widgets::{self, Highlight, Icon, Marquee};

const WIDTH: f32 = 360.0;
const MESSAGE_WIDTH: f32 = 520.0;
const COLS: usize = 3;
const OPTION_GAP: f32 = 10.0;
const FADE_SECONDS: f32 = 0.12;
const BACKDROP: egui::Color32 = egui::Color32::from_black_alpha(190);
const ENABLE_ALL: Look = Look {
    option: (Icon::Unlock, "Enable all"),
    danger: false,
};

#[expect(clippy::disallowed_methods)]
pub fn dimmed(id: egui::Id) -> egui::Modal {
    egui::Modal::new(id).backdrop_color(BACKDROP)
}

pub enum Header<'a> {
    One(&'a Entry, String, Option<egui::TextureHandle>),
    Many(usize, String),
    Text(&'a str, &'a str),
    Message(&'a str, &'a str),
}

#[derive(Clone, Copy)]
pub enum Outcome<A> {
    Stay,
    Close,
    Run(A),
}

pub struct Confirm {
    pub prompt: String,
    pub yes: (Icon, &'static str),
}

pub struct Choice<A> {
    pub action: A,
    pub option: (Icon, &'static str),
    pub enabled: bool,
    pub danger: bool,
    pub confirm: Option<Confirm>,
}

impl<A> Choice<A> {
    pub fn new(action: A, option: (Icon, &'static str)) -> Self {
        Self {
            action,
            option,
            enabled: true,
            danger: false,
            confirm: None,
        }
    }

    fn look(&self) -> Look {
        Look {
            option: self.option,
            danger: self.danger,
        }
    }
}

struct Confirming {
    choice: usize,
    menu: Menu,
}

pub struct Popup<A> {
    name: &'static str,
    choices: Vec<Choice<A>>,
    enable_all: bool,
    menu: Menu,
    confirming: Option<Box<Confirming>>,
    only_confirm: bool,
    required: bool,
    fresh: bool,
}

impl<A: Copy> Popup<A> {
    pub fn new(name: &'static str, choices: Vec<Choice<A>>) -> Self {
        Self::build(name, choices, false)
    }

    pub fn with_enable_all(name: &'static str, choices: Vec<Choice<A>>) -> Self {
        Self::build(name, choices, true)
    }

    pub fn confirm(name: &'static str, choice: Choice<A>) -> Self {
        let mut popup = Self::new(name, vec![choice]);
        popup.only_confirm = true;
        popup.confirming = popup.confirmation(0);
        popup
    }

    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }

    fn build(name: &'static str, choices: Vec<Choice<A>>, enable_all: bool) -> Self {
        let mut looks: Vec<Look> = choices.iter().map(Choice::look).collect();
        let mut enabled: Vec<bool> = choices.iter().map(|c| c.enabled).collect();
        if enable_all {
            looks.push(ENABLE_ALL);
            enabled.push(enabled.contains(&false));
        }
        Self {
            name,
            choices,
            enable_all,
            menu: Menu::new(looks, enabled),
            confirming: None,
            only_confirm: false,
            required: false,
            fresh: true,
        }
    }

    #[cfg(test)]
    pub fn labels(&self) -> Vec<&'static str> {
        (0..self.menu.len())
            .map(|i| self.menu.look(i).option.1)
            .collect()
    }

    #[cfg(test)]
    pub fn enabled_labels(&self) -> Vec<&'static str> {
        (0..self.menu.len())
            .filter(|&i| self.menu.is_enabled(i))
            .map(|i| self.menu.look(i).option.1)
            .collect()
    }

    #[cfg(test)]
    pub fn selected_label(&self) -> &'static str {
        self.menu.look(self.menu.selected()).option.1
    }

    fn confirmation(&self, choice: usize) -> Option<Box<Confirming>> {
        let picked = &self.choices[choice];
        let confirm = picked.confirm.as_ref()?;
        let looks = vec![
            Look {
                option: (Icon::Back, "Cancel"),
                danger: false,
            },
            Look {
                option: confirm.yes,
                danger: picked.danger,
            },
        ];
        Some(Box::new(Confirming {
            choice,
            menu: Menu::new(looks, vec![true, true]),
        }))
    }

    fn pick(&mut self, index: usize) -> Outcome<A> {
        if self.enable_all && index == self.choices.len() {
            self.menu.enable_all_but_selected();
            return Outcome::Stay;
        }
        match self.confirmation(index) {
            Some(confirming) => {
                self.confirming = Some(confirming);
                Outcome::Stay
            }
            None => Outcome::Run(self.choices[index].action),
        }
    }

    fn answer(&mut self, yes: bool) -> Outcome<A> {
        match (yes, &self.confirming) {
            (true, Some(confirming)) => Outcome::Run(self.choices[confirming.choice].action),
            _ if self.only_confirm => Outcome::Close,
            _ => {
                self.confirming = None;
                self.menu.refocus();
                Outcome::Stay
            }
        }
    }

    pub fn handle(&mut self, input: Input) -> Outcome<A> {
        match (&mut self.confirming, input) {
            (_, Input::Menu) | (None, Input::Back) if self.required => Outcome::Stay,
            (Some(_), Input::Back) if self.required && self.only_confirm => Outcome::Stay,
            (_, Input::Menu) | (None, Input::Back) => Outcome::Close,
            (Some(_), Input::Back) => self.answer(false),
            (Some(confirming), input) => match confirming.menu.handle(input) {
                Some(index) => self.answer(index == 1),
                None => Outcome::Stay,
            },
            (None, input) => match self.menu.handle(input) {
                Some(index) => self.pick(index),
                None => Outcome::Stay,
            },
        }
    }

    fn help(&self) -> String {
        let selected = self.menu.selected();
        if self.confirming.is_some() {
            return "A  Confirm    B  Back".to_owned();
        }
        let does = if self.menu.is_enabled(selected) {
            "A  Select"
        } else if self.enable_all && selected == self.choices.len() {
            "Everything is enabled"
        } else {
            "Greyed out here. Enable all to try it anyway"
        };
        if self.required {
            does.to_owned()
        } else {
            format!("{does}    B  Close")
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, header: &Header) -> Outcome<A> {
        let id = egui::Id::unique(self.name);
        let remembered = id.with(("cols", header_kind(header)));
        if std::mem::take(&mut self.fresh)
            && let Some(cols) = ctx.data(|data| data.get_temp::<usize>(remembered))
        {
            self.menu.cols = cols;
        }
        let fade =
            ctx.animate_bool_with_time(id.with("confirm"), self.confirming.is_some(), FADE_SECONDS);
        let help = self.help();
        let mut outcome = Outcome::Stay;
        let backdrop_clicked = modal(ctx, id, &help, self.menu.cols, header, |ui, room| {
            if let Some(confirming) = &mut self.confirming {
                ui.set_opacity(fade);
                let picked = &self.choices[confirming.choice];
                let color = if picked.danger {
                    ui.visuals().error_fg_color
                } else {
                    ui.visuals().warn_fg_color
                };
                let prompt = picked.confirm.as_ref().map_or("", |c| c.prompt.as_str());
                let top = ui.cursor().top();
                let prompt = ui.colored_label(color, prompt).rect;
                ui.add_space(6.0);
                let room = room - vec2(0.0, ui.cursor().top() - top);
                if let Some(index) = confirming.menu.show(ui, Some(prompt), room) {
                    outcome = self.answer(index == 1);
                }
            } else {
                ui.set_opacity(1.0 - fade);
                if let Some(index) = self.menu.show(ui, None, room) {
                    outcome = self.pick(index);
                }
            }
        });
        ctx.data_mut(|data| data.insert_temp(remembered, self.menu.cols));
        if backdrop_clicked && !self.required {
            outcome = Outcome::Close;
        }
        outcome
    }
}

pub fn waiting(ctx: &egui::Context, name: &'static str, header: &Header, help: &str) -> bool {
    let id = egui::Id::unique(name);
    let remembered = id.with(("cols", header_kind(header)));
    let cols = ctx
        .data(|data| data.get_temp::<usize>(remembered))
        .unwrap_or(COLS);
    modal(ctx, id, help, cols, header, |ui, _| {
        ui.add(egui::Spinner::new().size(32.0));
    })
}

fn header_kind(header: &Header) -> u8 {
    match header {
        Header::One(..) => 0,
        Header::Many(..) => 1,
        Header::Text(..) => 2,
        Header::Message(..) => 3,
    }
}

fn modal(
    ctx: &egui::Context,
    id: egui::Id,
    help: &str,
    cols: usize,
    header: &Header,
    body: impl FnOnce(&mut Ui, egui::Vec2),
) -> bool {
    let frame = egui::Frame::popup(&ctx.global_style());
    let available = ctx.content_rect().size() - frame.total_margin().sum() - vec2(16.0, 16.0);
    let response = dimmed(id).frame(frame).show(ctx, |ui| {
        let least = if matches!(header, Header::Message(..)) {
            MESSAGE_WIDTH
        } else {
            WIDTH
        };
        ui.set_width(grid_width(cols).max(least).min(available.x).max(1.0));
        let footer = ui.text_style_height(&egui::TextStyle::Small)
            + 12.0
            + ui.spacing().item_spacing.y * 2.0;
        let height = (available.y - footer).max(1.0);
        egui::ScrollArea::vertical()
            .id_salt(id.with("contents"))
            .max_height(height)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    let top = ui.cursor().top();
                    draw_header(ui, header);
                    let used = ui.cursor().top() - top;
                    body(ui, vec2(available.x, height - used));
                });
            });
        ui.vertical_centered(|ui| hint(ui, help));
    });
    response.backdrop_response.clicked()
}

fn draw_header(ui: &mut Ui, header: &Header) {
    let (title, detail) = match header {
        Header::One(entry, detail, thumbnail) => {
            widgets::tile(
                ui,
                widgets::TILE.x,
                entry,
                Highlight::None,
                None,
                thumbnail.as_ref(),
                false,
            );
            (entry.name.clone(), detail)
        }
        Header::Many(count, detail) => {
            widgets::stack(ui);
            (entries::items(*count), detail)
        }
        Header::Text(label, detail) => {
            ui.heading(*label);
            ui.label(*detail);
            ui.add_space(14.0);
            return;
        }
        Header::Message(heading, body) => {
            let strong = ui.visuals().strong_text_color();
            let weak = ui.visuals().weak_text_color();
            ui.label(
                RichText::new(*heading)
                    .font(FontId::proportional(20.0))
                    .color(strong),
            );
            ui.add_space(6.0);
            egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(12, 0))
                .show(ui, |ui| {
                    ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.label(RichText::new(*body).font(widgets::body(ui)).color(weak));
                    });
                });
            ui.add_space(14.0);
            return;
        }
    };
    let fade = ui.visuals().window_fill;
    let strong = ui.visuals().strong_text_color();
    let weak = ui.visuals().weak_text_color();
    ui.add(
        Marquee::new(&title, FontId::proportional(20.0), strong, fade)
            .center_when_it_fits()
            .salt("title"),
    );
    ui.add(
        Marquee::new(detail.as_str(), widgets::body(ui), weak, fade)
            .center_when_it_fits()
            .salt("detail"),
    );
    ui.add_space(14.0);
}

fn hint(ui: &mut Ui, text: &str) {
    ui.add_space(12.0);
    ui.label(RichText::new(text).small().weak());
}

#[cfg(test)]
mod tests;
