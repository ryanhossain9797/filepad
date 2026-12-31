mod icons;
mod marquee;
mod ring;

use egui::text::LayoutJob;
use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Rect, Sense, Stroke, StrokeKind, TextStyle, Ui,
    Vec2, pos2, vec2,
};

use self::icons::{
    paint_art, paint_back_arrow, paint_checkbox, paint_file, paint_folder, paint_icon,
    paint_play_badge,
};
use crate::files::entries::{Entry, Kind};
use crate::files::file_type::FileType;

pub use self::icons::Icon;
pub use self::marquee::{Marquee, body, measure};
pub use self::ring::{progress_ring, ring_accent};

pub const TILE: Vec2 = vec2(150.0, 170.0);
pub const TILE_MIN_WIDTH: f32 = 128.0;
pub const OPTION_TILE: Vec2 = vec2(104.0, 92.0);

const OPTION_ICON: f32 = 34.0;
const ICON_HEIGHT: f32 = 96.0;
const THUMBNAIL: Vec2 = vec2(134.0, 92.0);
pub const SIDEBAR_ROW_HEIGHT: f32 = 48.0;
pub const CORAL: Color32 = Color32::from_rgb(0xE5, 0x73, 0x73);
const HIDDEN_OPACITY: f32 = 0.45;
const CHECK_SIZE: f32 = 22.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ink {
    Plain,
    Warn,
    Danger,
}

pub const WARN: Color32 = Color32::from_rgb(0xFF, 0xD2, 0x00);
pub const ON_INK: Color32 = Color32::from_gray(16);
pub const DANGER_LABEL: Color32 = Color32::from_rgb(0xFF, 0x6E, 0x6E);

impl Ink {
    pub fn color(self, visuals: &egui::Visuals, plain: Color32) -> Color32 {
        match self {
            Ink::Plain => plain,
            Ink::Warn => WARN,
            Ink::Danger => visuals.error_fg_color,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Highlight {
    None,
    Focused,
    Remembered,
}

pub fn audio_art(ui: &Ui, rect: Rect) {
    paint_icon(
        ui.painter(),
        rect,
        Icon::Audio,
        Color32::WHITE,
        Color32::BLACK,
    );
}

pub fn tile(
    ui: &mut Ui,
    width: f32,
    entry: &Entry,
    highlight: Highlight,
    check: Option<bool>,
    thumbnail: Option<&egui::TextureHandle>,
    dot: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(width, TILE.y), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), &entry.name)
    });
    paint_highlight(ui, rect, highlight);
    let painter = ui.painter();
    let visuals = ui.visuals();

    let fade = |color: Color32| {
        if entry.hidden {
            color.lerp_to_gamma(card_fill(visuals), 1.0 - HIDDEN_OPACITY)
        } else {
            color
        }
    };

    let icon_rect = tile_icon_rect(rect);
    match (entry.kind, thumbnail) {
        (Kind::Parent, _) => paint_back_arrow(painter, icon_rect),
        (Kind::Folder, _) => paint_folder(painter, icon_rect, fade),
        (Kind::File, Some(texture)) => {
            let bounds = Rect::from_center_size(
                pos2(rect.center().x, rect.top() + 8.0 + ICON_HEIGHT / 2.0),
                vec2(THUMBNAIL.x.min(rect.width() - 16.0), THUMBNAIL.y),
            );
            let size = texture.size_vec2();
            let scale = (bounds.width() / size.x).min(bounds.height() / size.y);
            let shown = Rect::from_center_size(bounds.center(), size * scale);
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            painter.image(texture.id(), shown, uv, fade(Color32::WHITE));
            if entry.file_type == FileType::Video {
                paint_play_badge(painter, shown.center(), fade);
            }
        }
        (Kind::File, None) => paint_file(painter, icon_rect, entry.file_type, fade),
    }

    let text_color = fade(if highlight == Highlight::Focused {
        visuals.selection.stroke.color
    } else {
        visuals.text_color()
    });
    paint_tile_label(ui, rect, &entry.name, text_color);
    if dot {
        paint_tile_dot(ui, rect);
    }

    if let Some(ticked) = check {
        let corner = Rect::from_min_size(rect.min + vec2(8.0, 8.0), Vec2::splat(CHECK_SIZE));
        paint_checkbox(
            painter,
            corner,
            ticked,
            visuals.selection.stroke.color,
            visuals.text_color(),
        );
    }

    response
}

pub fn track_tile(
    ui: &Ui,
    rect: Rect,
    id: egui::Id,
    label: &str,
    kind: crate::files::file_type::FileType,
    focused: bool,
    active: bool,
) -> egui::Response {
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::RadioButton, ui.is_enabled(), active, label)
    });
    paint_highlight(
        ui,
        rect,
        if focused {
            Highlight::Focused
        } else {
            Highlight::None
        },
    );
    let visuals = ui.visuals();
    let color = if focused {
        visuals.selection.stroke.color
    } else {
        visuals.text_color()
    };
    let icon_height = (rect.height() - 48.0).clamp(18.0, 64.0);
    let icon = Rect::from_center_size(
        pos2(rect.center().x, rect.top() + 6.0 + icon_height / 2.0),
        vec2(icon_height * 1.125, icon_height),
    );
    paint_file(ui.painter(), icon, kind, |color| color);
    let center = rect.min + vec2(12.0, 12.0);
    ui.painter()
        .circle_stroke(center, 7.0, Stroke::new(1.5, color));
    if active {
        ui.painter()
            .circle_filled(center, 3.5, visuals.selection.stroke.color);
    }
    let mut job = LayoutJob::simple(
        label.to_owned(),
        FontId::proportional(15.0),
        color,
        rect.width() - 8.0,
    );
    job.wrap.max_rows = 2;
    job.wrap.break_anywhere = true;
    job.halign = Align::Center;
    let galley = ui.painter().layout_job(job);
    ui.painter()
        .galley(pos2(rect.center().x, icon.bottom() + 6.0), galley, color);
    response.on_hover_text(label)
}

pub fn picker_tile(
    ui: &Ui,
    rect: Rect,
    id: egui::Id,
    (icon, label): (Icon, &str),
    focused: bool,
    enabled: bool,
) -> egui::Response {
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
    paint_highlight(
        ui,
        rect,
        if focused {
            Highlight::Focused
        } else {
            Highlight::None
        },
    );
    let visuals = ui.visuals();
    let mut painter = ui.painter().clone();
    if !enabled {
        painter.multiply_opacity(HIDDEN_OPACITY);
    }
    let color = if focused {
        visuals.selection.stroke.color
    } else {
        visuals.text_color()
    };
    let icon_height = (rect.height() - 48.0).clamp(18.0, 52.0);
    let icon_rect = Rect::from_center_size(
        pos2(rect.center().x, rect.top() + 12.0 + icon_height / 2.0),
        Vec2::splat(icon_height),
    );
    paint_icon(&painter, icon_rect, icon, color, Color32::TRANSPARENT);
    let mut job = LayoutJob::simple(
        label.to_owned(),
        FontId::proportional(15.0),
        color,
        rect.width() - 8.0,
    );
    job.wrap.max_rows = 2;
    job.halign = Align::Center;
    let galley = painter.layout_job(job);
    painter.galley(
        pos2(rect.center().x, icon_rect.bottom() + 6.0),
        galley,
        color,
    );
    response
}

pub fn action_tile(
    ui: &mut Ui,
    width: f32,
    (icon, label): (Icon, &str),
    highlight: Highlight,
    enabled: bool,
    dot: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(width, TILE.y), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    paint_highlight(ui, rect, highlight);
    let visuals = ui.visuals();
    let fade = |color: Color32| {
        if enabled {
            color
        } else {
            color.lerp_to_gamma(card_fill(visuals), 1.0 - HIDDEN_OPACITY)
        }
    };
    let text = if highlight == Highlight::Focused {
        visuals.selection.stroke.color
    } else {
        visuals.text_color()
    };
    paint_art(
        ui.painter(),
        tile_icon_rect(rect),
        icon,
        (text, card_fill(visuals)),
        fade,
    );
    let text_color = fade(text);
    paint_tile_label(ui, rect, label, text_color);
    if dot {
        paint_tile_dot(ui, rect);
    }
    response
}

fn paint_highlight(ui: &Ui, rect: Rect, highlight: Highlight) {
    let painter = ui.painter();
    let visuals = ui.visuals();
    match highlight {
        Highlight::Focused => {
            painter.rect_filled(rect, CornerRadius::same(8), visuals.selection.bg_fill);
            painter.rect_stroke(
                rect,
                CornerRadius::same(8),
                Stroke::new(2.0, visuals.selection.stroke.color),
                StrokeKind::Inside,
            );
        }
        Highlight::Remembered => {
            painter.rect_filled(
                rect,
                CornerRadius::same(8),
                visuals.widgets.inactive.weak_bg_fill,
            );
        }
        Highlight::None => {}
    }
}

const DOT: Color32 = Color32::from_rgb(0xFF, 0x8A, 0x3D);
const DOT_RADIUS: f32 = 6.0;

fn paint_dot(ui: &Ui, center: egui::Pos2) {
    ui.painter().circle_filled(center, DOT_RADIUS, DOT);
}

fn tile_icon_rect(rect: Rect) -> Rect {
    Rect::from_center_size(
        pos2(rect.center().x, rect.top() + ICON_HEIGHT / 2.0 + 8.0),
        vec2(72.0, 64.0),
    )
}

fn paint_tile_dot(ui: &Ui, rect: Rect) {
    let icon = tile_icon_rect(rect);
    let center = pos2(
        icon.center().x + icon.height() * 0.39 - 2.0,
        icon.top() + 2.0,
    );
    ui.painter()
        .circle_filled(center, DOT_RADIUS + 2.0, card_fill(ui.visuals()));
    paint_dot(ui, center);
}

fn paint_tile_label(ui: &Ui, rect: Rect, label: &str, color: Color32) {
    let mut job = LayoutJob::simple(
        label.to_owned(),
        FontId::proportional(15.0),
        color,
        rect.width() - 12.0,
    );
    job.wrap.max_rows = 2;
    job.wrap.break_anywhere = true;
    job.halign = Align::Center;
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(
        pos2(rect.center().x, rect.top() + ICON_HEIGHT + 16.0),
        galley,
        color,
    );
}

pub fn stack(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(TILE.x, ICON_HEIGHT + 16.0), Sense::hover());
    let page = vec2(50.0, 62.0);
    let center = pos2(rect.center().x, rect.top() + ICON_HEIGHT / 2.0 + 8.0);
    for (i, gray) in [(2.0, 0x8A), (1.0, 0xB0), (0.0, 0xD8)] {
        let offset = vec2(i * 9.0, -i * 7.0);
        let r = Rect::from_center_size(center + offset - vec2(9.0, -7.0), page);
        ui.painter()
            .rect_filled(r, CornerRadius::same(4), Color32::from_gray(gray));
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    None,
    Menu,
    Moving,
}

pub fn sidebar_row(ui: &mut Ui, label: &str, highlighted: bool, dot: bool) -> egui::Response {
    sidebar_marked_row(ui, label, highlighted, Mark::None, dot)
}

pub fn sidebar_marked_row(
    ui: &mut Ui,
    label: &str,
    highlighted: bool,
    mark: Mark,
    dot: bool,
) -> egui::Response {
    const MENU: f32 = 14.0;
    let (rect, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), SIDEBAR_ROW_HEIGHT),
        Sense::click(),
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    let visuals = ui.visuals();
    let text_color = if highlighted {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(6), visuals.selection.bg_fill);
        visuals.selection.stroke.color
    } else {
        visuals.text_color()
    };
    let mut text_clip = rect;
    let right = rect.right() - 12.0;
    let mut end = right;
    if mark != Mark::None {
        end = right - MENU - 6.0;
        text_clip.max.x = end;
    }
    if dot {
        paint_dot(ui, pos2(end - DOT_RADIUS, rect.center().y));
        text_clip.max.x = end - 2.0 * DOT_RADIUS - 6.0;
    }
    match mark {
        Mark::None => {}
        Mark::Menu => {
            let stroke = Stroke::new(2.0, text_color.gamma_multiply(0.7));
            for dy in [-5.0, 0.0, 5.0] {
                let y = rect.center().y + dy;
                ui.painter()
                    .line_segment([pos2(right - MENU, y), pos2(right, y)], stroke);
            }
        }
        Mark::Moving => {
            ui.painter().rect_stroke(
                rect,
                CornerRadius::same(6),
                Stroke::new(2.0, text_color),
                StrokeKind::Inside,
            );
            let (mid, y, half) = (right - MENU / 2.0, rect.center().y, MENU / 2.0);
            for points in [
                [
                    pos2(mid, y - 11.0),
                    pos2(mid + half, y - 3.0),
                    pos2(mid - half, y - 3.0),
                ],
                [
                    pos2(mid, y + 11.0),
                    pos2(mid - half, y + 3.0),
                    pos2(mid + half, y + 3.0),
                ],
            ] {
                ui.painter().add(egui::Shape::convex_polygon(
                    points.to_vec(),
                    text_color,
                    Stroke::NONE,
                ));
            }
        }
    }
    ui.painter().with_clip_rect(text_clip).text(
        pos2(rect.left() + 14.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        TextStyle::Body.resolve(ui.style()),
        text_color,
    );
    response
}

pub fn card_fill(visuals: &egui::Visuals) -> Color32 {
    visuals.panel_fill.lerp_to_gamma(visuals.text_color(), 0.06)
}

pub fn card(ui: &Ui) -> egui::Frame {
    egui::Frame::new()
        .fill(card_fill(ui.visuals()))
        .corner_radius(14)
        .inner_margin(egui::Margin::symmetric(12, 8))
        .outer_margin(6)
}

pub fn bar_button(
    ui: &mut Ui,
    (icon, label): (Icon, &str),
    highlighted: bool,
    ink: Ink,
) -> egui::Response {
    const HEIGHT: f32 = 36.0;
    const ICON: f32 = 20.0;
    const PAD: f32 = 12.0;
    let visuals = ui.visuals().clone();
    let frame = visuals.selection.stroke.color;
    let (fill, color) = match (highlighted, ink) {
        (true, Ink::Plain) => (visuals.selection.bg_fill, frame),
        (true, _) => (ink.color(&visuals, frame), ON_INK),
        (false, Ink::Danger) => (visuals.widgets.inactive.weak_bg_fill, DANGER_LABEL),
        (false, _) => (
            visuals.widgets.inactive.weak_bg_fill,
            ink.color(&visuals, visuals.text_color()),
        ),
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), FontId::proportional(16.0), color);
    let width = PAD + ICON + 8.0 + galley.size().x + PAD;
    let (rect, response) = ui.allocate_exact_size(vec2(width, HEIGHT), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(18), fill);
    if highlighted {
        painter.rect_stroke(
            rect,
            CornerRadius::same(18),
            Stroke::new(2.0, frame),
            StrokeKind::Inside,
        );
    }
    let icon_rect = Rect::from_center_size(
        pos2(rect.left() + PAD + ICON / 2.0, rect.center().y),
        Vec2::splat(ICON),
    );
    paint_icon(painter, icon_rect, icon, color, fill);
    painter.galley(
        pos2(
            icon_rect.right() + 8.0,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        color,
    );
    response
}

pub fn option_tile(
    ui: &Ui,
    rect: Rect,
    id: egui::Id,
    (icon, label): (Icon, &str),
    highlighted: bool,
    danger: bool,
    enabled: bool,
) -> egui::Response {
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
    let visuals = ui.visuals();
    let painter = ui.painter();
    let background = if highlighted {
        painter.rect_filled(rect, CornerRadius::same(8), visuals.selection.bg_fill);
        painter.rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(2.0, visuals.selection.stroke.color),
            StrokeKind::Inside,
        );
        visuals.selection.bg_fill
    } else {
        visuals.window_fill
    };
    let fade = |color: Color32| {
        if enabled {
            color
        } else {
            color.lerp_to_gamma(background, 1.0 - HIDDEN_OPACITY)
        }
    };
    let ink = match (danger, highlighted) {
        (true, _) => visuals.error_fg_color,
        (false, true) => visuals.selection.stroke.color,
        (false, false) => visuals.text_color(),
    };
    let color = fade(ink);
    let icon_rect = Rect::from_center_size(
        pos2(rect.center().x, rect.top() + 12.0 + OPTION_ICON / 2.0),
        Vec2::splat(OPTION_ICON),
    );
    paint_art(painter, icon_rect, icon, (ink, background), fade);

    let mut job = LayoutJob::simple(
        label.to_owned(),
        FontId::proportional(15.0),
        color,
        rect.width() - 8.0,
    );
    job.wrap.max_rows = 2;
    job.halign = Align::Center;
    let galley = painter.layout_job(job);
    painter.galley(
        pos2(rect.center().x, icon_rect.bottom() + 10.0),
        galley,
        color,
    );
    response
}

pub fn player_button(
    ui: &Ui,
    rect: Rect,
    id: egui::Id,
    (icon, label): (Icon, &str),
    selected: bool,
    compact: bool,
) -> egui::Response {
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    let visuals = ui.visuals();
    let painter = ui.painter();
    let color = if selected {
        visuals.selection.stroke.color
    } else {
        visuals.text_color()
    };
    let fill = if selected {
        visuals.selection.bg_fill
    } else if response.hovered() {
        visuals.widgets.hovered.bg_fill
    } else {
        Color32::TRANSPARENT
    };
    painter.rect_filled(rect, CornerRadius::same(8), fill);
    if selected {
        painter.rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(2.0, color),
            StrokeKind::Inside,
        );
    }
    let center = if compact {
        rect.center()
    } else {
        pos2(rect.center().x, rect.top() + 23.0)
    };
    paint_icon(
        painter,
        Rect::from_center_size(center, Vec2::splat(30.0)),
        icon,
        if matches!(icon, Icon::Play) {
            Color32::from_rgb(0x5B, 0xBF, 0x6A)
        } else {
            color
        },
        fill,
    );
    if !compact {
        let mut job = LayoutJob::simple(
            label.to_owned(),
            FontId::proportional(14.0),
            color,
            rect.width() - 8.0,
        );
        job.wrap.max_rows = 2;
        job.halign = Align::Center;
        let galley = painter.layout_job(job);
        painter.galley(pos2(rect.center().x, rect.top() + 44.0), galley, color);
    }
    response.on_hover_text(label)
}

#[cfg(test)]
mod tests;
