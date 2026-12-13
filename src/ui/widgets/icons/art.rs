use egui::{Color32, Painter, Rect, Stroke, StrokeKind, pos2, vec2};

use super::action::{
    AMBER, LAVENDER, MINT, PEACH, PINK, SKY, paint_checklist, paint_clipboard_board, paint_eject,
    paint_empty_trash, paint_extract, paint_new_file, paint_new_folder, paint_setting,
    paint_terminal_window,
};
use super::{Icon, paint_file, paint_folder, paint_icon};
use crate::files::file_type::FileType;
use crate::ui::widgets::CORAL;

const BLUE: Color32 = Color32::from_rgb(0x7F, 0xB2, 0xF0);
const INK: Color32 = Color32::from_rgb(0x1F, 0x3A, 0x5C);
const GREEN: Color32 = Color32::from_rgb(0x5B, 0xBF, 0x6A);
const GOLD: Color32 = Color32::from_rgb(0xF2, 0xC1, 0x4E);
const PAPER: Color32 = Color32::from_rgb(0xE5, 0xEF, 0xFA);

pub(in crate::ui::widgets) fn paint_art(
    p: &Painter,
    r: Rect,
    icon: Icon,
    (color, background): (Color32, Color32),
    fade: impl Fn(Color32) -> Color32,
) {
    let glyph = |color: Color32| paint_icon(p, r, icon, fade(color), fade(background));
    match icon {
        Icon::NewFile => paint_new_file(p, r, &fade),
        Icon::NewFolder => paint_new_folder(p, r, &fade),
        Icon::Terminal => paint_terminal_window(p, r, &fade),
        Icon::EmptyTrash => paint_empty_trash(p, r, &fade),
        Icon::Select(on) => paint_checklist(p, r, on, &fade),
        Icon::Folder => paint_folder(p, r, &fade),
        Icon::Log => paint_file(p, r, FileType::Text, &fade),
        Icon::Eject => paint_eject(p, r, &fade),
        Icon::ZoomIn => paint_setting(p, r, icon, MINT, &fade),
        Icon::ZoomOut => paint_setting(p, r, icon, AMBER, &fade),
        Icon::ZoomReset => paint_setting(p, r, icon, SKY, &fade),
        Icon::Reveal | Icon::Conceal => paint_setting(p, r, icon, PINK, &fade),
        Icon::Updates => paint_setting(p, r, Icon::Extract, LAVENDER, &fade),
        Icon::RunWarning => paint_setting(p, r, Icon::Run, PEACH, &fade),
        Icon::Run => {
            paint_file(p, r, FileType::Executable, &fade);
            let center = r.lerp_inside(vec2(0.82, 0.8));
            let radius = r.width() * 0.2;
            p.circle_filled(center, radius, fade(GREEN));
            paint_icon(
                p,
                Rect::from_center_size(center, vec2(radius, radius)),
                Icon::Play,
                fade(Color32::from_rgb(0x14, 0x3D, 0x1C)),
                fade(GREEN),
            );
        }
        Icon::Cut => paint_scissors(p, r, &fade),
        Icon::Copy => {
            let size = r.size() * vec2(0.69, 0.78);
            paint_note(p, Rect::from_min_size(r.min, size), fade(BLUE), &fade);
            paint_note(
                p,
                Rect::from_min_size(r.max - size, size),
                fade(PAPER),
                &fade,
            );
        }
        Icon::Rename => paint_pencil(p, r, &fade),
        Icon::Edit => {
            paint_note(p, r.shrink2(vec2(r.width() * 0.1, 0.0)), fade(BLUE), &fade);
            paint_pencil(
                p,
                Rect::from_min_max(r.lerp_inside(vec2(0.35, 0.3)), r.max),
                &fade,
            );
        }
        Icon::Compress => paint_file(p, r, FileType::Archive, &fade),
        Icon::MakeExecutable => paint_file(p, r, FileType::Executable, &fade),
        Icon::Extract => paint_extract(p, r, GREEN, &fade),
        Icon::ExtractOver => paint_extract(p, r, CORAL, &fade),
        Icon::Trash | Icon::Delete => paint_bin(p, r, icon == Icon::Delete, &fade),
        Icon::Paste => paint_clipboard_board(p, r, &fade),
        Icon::PasteOver => {
            paint_clipboard_board(p, r, &fade);
            let center = r.lerp_inside(vec2(0.84, 0.8));
            let radius = r.width() * 0.18;
            p.circle_filled(center, radius, fade(CORAL));
            paint_icon(
                p,
                Rect::from_center_size(center, vec2(radius, radius)),
                Icon::Clear,
                fade(Color32::from_rgb(0x5A, 0x1E, 0x1E)),
                fade(CORAL),
            );
        }
        Icon::View => paint_file(p, r, FileType::Image, &fade),
        Icon::Play | Icon::Check => glyph(GREEN),
        Icon::Library | Icon::Move | Icon::Back => glyph(BLUE),
        Icon::Bookmark | Icon::Unlock => glyph(GOLD),
        Icon::Clear => glyph(CORAL),
        Icon::Restore
        | Icon::Save
        | Icon::Pause
        | Icon::Volume
        | Icon::Audio
        | Icon::Tracks
        | Icon::Sync
        | Icon::Fullscreen
        | Icon::Hide
        | Icon::Keyboard
        | Icon::Previous
        | Icon::Next
        | Icon::Rotate => glyph(color),
    }
}

fn paint_note(p: &Painter, r: Rect, fill: Color32, fade: &impl Fn(Color32) -> Color32) {
    let ink = fade(INK);
    p.rect_filled(r, 3.0, fill);
    p.rect_stroke(r, 3.0, Stroke::new(1.0, ink), StrokeKind::Inside);
    let fold = r.width() * 0.28;
    p.add(egui::Shape::convex_polygon(
        vec![
            pos2(r.right() - fold, r.top()),
            pos2(r.right(), r.top() + fold),
            pos2(r.right() - fold, r.top() + fold),
        ],
        ink.gamma_multiply(0.45),
        Stroke::NONE,
    ));
    for (y, end) in [(0.46, 0.78), (0.63, 0.78), (0.8, 0.6)] {
        p.line_segment(
            [r.lerp_inside(vec2(0.2, y)), r.lerp_inside(vec2(end, y))],
            Stroke::new(1.5, ink),
        );
    }
}

fn paint_pencil(p: &Painter, r: Rect, fade: &impl Fn(Color32) -> Color32) {
    let point = |x, y| r.lerp_inside(vec2(x, y));
    let neck = point(0.24, 0.76);
    let end = point(0.8, 0.2);
    let width = r.width() * 0.23;
    let side = (end - neck).normalized().rot90() * width * 0.5;
    p.add(egui::Shape::convex_polygon(
        vec![point(0.05, 0.95), neck + side, neck - side],
        fade(Color32::from_rgb(0xF0, 0xD0, 0xA0)),
        Stroke::NONE,
    ));
    p.line_segment(
        [neck, end],
        Stroke::new(width, fade(Color32::from_rgb(0xE8, 0xB3, 0x4B))),
    );
    p.line_segment([end, point(0.9, 0.1)], Stroke::new(width, fade(CORAL)));
    p.line_segment(
        [point(0.05, 0.95), point(0.13, 0.87)],
        Stroke::new(2.0, fade(INK)),
    );
}

fn paint_scissors(p: &Painter, r: Rect, fade: &impl Fn(Color32) -> Color32) {
    let point = |x, y| r.lerp_inside(vec2(x, y));
    let steel = fade(Color32::from_rgb(0xC8, 0xD8, 0xE8));
    for (a, b) in [
        (point(0.24, 0.74), point(0.7, 0.04)),
        (point(0.76, 0.74), point(0.3, 0.04)),
    ] {
        p.line_segment([a, b], Stroke::new(r.width() * 0.13, steel));
    }
    for x in [0.2, 0.8] {
        p.circle_filled(
            point(x, 0.79),
            r.width() * 0.2,
            fade(Color32::from_rgb(0xB4, 0x8E, 0xE0)),
        );
        p.circle_filled(point(x, 0.79), r.width() * 0.1, fade(INK));
    }
    p.circle_filled(point(0.5, 0.35), r.width() * 0.055, fade(INK));
}

fn paint_bin(p: &Painter, r: Rect, permanent: bool, fade: &impl Fn(Color32) -> Color32) {
    let point = |x, y| r.lerp_inside(vec2(x, y));
    let fill = fade(if permanent {
        CORAL
    } else {
        Color32::from_rgb(0x4F, 0xC1, 0xD1)
    });
    p.rect_filled(
        Rect::from_min_max(point(0.18, 0.27), point(0.82, 0.97)),
        3.0,
        fill,
    );
    p.rect_filled(
        Rect::from_min_max(point(0.34, 0.02), point(0.66, 0.16)),
        2.0,
        fill,
    );
    p.rect_filled(
        Rect::from_min_max(point(0.08, 0.16), point(0.92, 0.26)),
        2.0,
        fill,
    );
    let inside = Rect::from_min_max(point(0.33, 0.43), point(0.67, 0.8));
    if permanent {
        paint_icon(
            p,
            inside,
            Icon::Clear,
            fade(Color32::from_rgb(0x5A, 0x1E, 0x1E)),
            fill,
        );
    } else {
        for x in [0.36, 0.5, 0.64] {
            p.line_segment([point(x, 0.43), point(x, 0.8)], Stroke::new(1.7, fade(INK)));
        }
    }
}
