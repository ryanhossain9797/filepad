use egui::{Color32, CornerRadius, Painter, Rect, Stroke, StrokeKind, pos2, vec2};

use crate::ui::scale::ZoomAction;

mod action;
mod file;
mod glyph;
mod menu;
mod player;

pub(super) use self::action::paint_action;
pub(super) use self::file::{paint_file, paint_page};
pub(super) use self::glyph::paint_icon;
pub(super) use self::menu::paint_menu_icon;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ActionIcon {
    NewFile,
    NewFolder,
    Terminal,
    Paste,
    Extract,
    Eject,
    EmptyTrash,
    Select(bool),
    Zoom(ZoomAction),
    Hidden(bool),
    Updates,
    Folder,
    Log,
}

#[derive(Clone, Copy)]
pub enum Icon {
    Cut,
    Copy,
    Extract,
    Rename,
    Trash,
    Delete,
    Restore,
    Back,
    Clear,
    Paste,
    PasteOver,
    ExtractOver,
    Check,
    Edit,
    Save,
    Compress,
    Play,
    ZoomOut,
    ZoomReset,
    ZoomIn,
    Pause,
    Volume,
    Audio,
    Tracks,
    Sync,
    Fullscreen,
    Hide,
    Keyboard,
    Library,
    MakeExecutable,
    Reveal,
    Conceal,
    Eject,
    View,
    Previous,
    Next,
    Rotate,
    Bookmark,
    Move,
}

pub(super) fn paint_checkbox(
    painter: &Painter,
    rect: Rect,
    ticked: bool,
    on: Color32,
    off: Color32,
) {
    if ticked {
        painter.rect_filled(rect, CornerRadius::same(4), on);
        let tick = Stroke::new(2.5, Color32::from_gray(0x20));
        let (l, b, r) = (
            rect.lerp_inside(vec2(0.22, 0.52)),
            rect.lerp_inside(vec2(0.42, 0.72)),
            rect.lerp_inside(vec2(0.78, 0.30)),
        );
        painter.line_segment([l, b], tick);
        painter.line_segment([b, r], tick);
    } else {
        painter.rect_stroke(
            rect,
            CornerRadius::same(4),
            Stroke::new(2.0, off),
            StrokeKind::Inside,
        );
    }
}

pub(super) fn paint_folder(painter: &Painter, rect: Rect, fade: impl Fn(Color32) -> Color32) {
    let color = fade(Color32::from_rgb(0xE8, 0xB3, 0x4B));
    let tab = Rect::from_min_size(rect.min, vec2(rect.width() * 0.4, rect.height() * 0.25));
    painter.rect_filled(
        tab,
        CornerRadius {
            nw: 4,
            ne: 4,
            sw: 0,
            se: 0,
        },
        color,
    );
    let body = Rect::from_min_max(
        pos2(rect.left(), rect.top() + rect.height() * 0.15),
        rect.max,
    );
    painter.rect_filled(
        body,
        CornerRadius {
            nw: 0,
            ne: 6,
            sw: 6,
            se: 6,
        },
        color,
    );
}

pub(super) fn paint_back_arrow(painter: &Painter, rect: Rect) {
    let color = Color32::from_gray(0xD8);
    let (cy, head_x) = (rect.center().y, rect.left() + rect.width() * 0.45);
    let half = rect.height() * 0.4;
    painter.add(egui::Shape::convex_polygon(
        vec![
            pos2(rect.left() + 6.0, cy),
            pos2(head_x, cy - half),
            pos2(head_x, cy + half),
        ],
        color,
        Stroke::NONE,
    ));
    let shaft = Rect::from_min_max(
        pos2(head_x - 2.0, cy - half * 0.4),
        pos2(rect.right() - 6.0, cy + half * 0.4),
    );
    painter.rect_filled(shaft, CornerRadius::same(3), color);
}

pub(super) fn paint_play_badge(
    painter: &Painter,
    center: egui::Pos2,
    fade: impl Fn(Color32) -> Color32,
) {
    let radius = 15.0;
    painter.circle_filled(center, radius, fade(Color32::from_black_alpha(160)));
    let r = radius * 0.5;
    painter.add(egui::Shape::convex_polygon(
        vec![
            pos2(center.x - r * 0.7, center.y - r),
            pos2(center.x + r, center.y),
            pos2(center.x - r * 0.7, center.y + r),
        ],
        fade(Color32::WHITE),
        Stroke::NONE,
    ));
}
