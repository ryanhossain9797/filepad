use super::{ActionIcon, Icon, paint_action, paint_file, paint_folder, paint_icon};
use crate::files::file_type::FileType;
use egui::{Color32, Painter, Rect, Stroke, StrokeKind, pos2, vec2};

const BLUE: Color32 = Color32::from_rgb(0x7F, 0xB2, 0xF0);
const INK: Color32 = Color32::from_rgb(0x1F, 0x3A, 0x5C);
const GREEN: Color32 = Color32::from_rgb(0x5B, 0xBF, 0x6A);
const CORAL: Color32 = Color32::from_rgb(0xE5, 0x73, 0x73);
const GOLD: Color32 = Color32::from_rgb(0xF2, 0xC1, 0x4E);
const PAPER: Color32 = Color32::from_rgb(0xE5, 0xEF, 0xFA);

pub(in crate::ui::widgets) fn paint_menu_icon(
    p: &Painter,
    r: Rect,
    icon: Icon,
    color: Color32,
    background: Color32,
) {
    match icon {
        Icon::Cut => paint_scissors(p, r),
        Icon::Copy => {
            let size = r.size() * vec2(0.69, 0.78);
            paint_page(p, Rect::from_min_size(r.min, size), BLUE);
            paint_page(p, Rect::from_min_size(r.max - size, size), PAPER);
        }
        Icon::Rename => paint_pencil(p, r),
        Icon::Edit => {
            paint_page(p, r.shrink2(vec2(r.width() * 0.1, 0.0)), BLUE);
            paint_pencil(p, Rect::from_min_max(r.lerp_inside(vec2(0.35, 0.3)), r.max));
        }
        Icon::Compress => paint_file(p, r, FileType::Archive, |c| c),
        Icon::MakeExecutable => paint_file(p, r, FileType::Executable, |c| c),
        Icon::Extract | Icon::ExtractOver => paint_extract(p, r, matches!(icon, Icon::ExtractOver)),
        Icon::Trash | Icon::Delete => paint_bin(p, r, matches!(icon, Icon::Delete)),
        Icon::Paste | Icon::PasteOver => {
            paint_action(p, r, ActionIcon::Paste, |c| c);
            if matches!(icon, Icon::PasteOver) {
                let center = r.lerp_inside(vec2(0.84, 0.8));
                let radius = r.width() * 0.18;
                p.circle_filled(center, radius, CORAL);
                paint_icon(
                    p,
                    Rect::from_center_size(center, vec2(radius, radius)),
                    Icon::Clear,
                    Color32::from_rgb(0x5A, 0x1E, 0x1E),
                    CORAL,
                );
            }
        }
        Icon::Play => paint_icon(p, r, icon, GREEN, background),
        Icon::View => paint_file(p, r, FileType::Image, |c| c),
        Icon::Library | Icon::Move => paint_icon(p, r, icon, BLUE, background),
        Icon::Bookmark => paint_icon(p, r, icon, GOLD, background),
        Icon::Back => paint_icon(p, r, icon, BLUE, background),
        Icon::Clear => paint_icon(p, r, icon, CORAL, background),
        Icon::Check => paint_icon(p, r, icon, GREEN, background),
        _ => paint_icon(p, r, icon, color, background),
    }
}

fn paint_page(p: &Painter, r: Rect, fill: Color32) {
    p.rect_filled(r, 3.0, fill);
    p.rect_stroke(r, 3.0, Stroke::new(1.0, INK), StrokeKind::Inside);
    let fold = r.width() * 0.28;
    p.add(egui::Shape::convex_polygon(
        vec![
            pos2(r.right() - fold, r.top()),
            pos2(r.right(), r.top() + fold),
            pos2(r.right() - fold, r.top() + fold),
        ],
        INK.gamma_multiply(0.45),
        Stroke::NONE,
    ));
    for (y, end) in [(0.46, 0.78), (0.63, 0.78), (0.8, 0.6)] {
        p.line_segment(
            [r.lerp_inside(vec2(0.2, y)), r.lerp_inside(vec2(end, y))],
            Stroke::new(1.5, INK),
        );
    }
}

fn paint_pencil(p: &Painter, r: Rect) {
    let point = |x, y| r.lerp_inside(vec2(x, y));
    let neck = point(0.24, 0.76);
    let end = point(0.8, 0.2);
    let width = r.width() * 0.23;
    let side = (end - neck).normalized().rot90() * width * 0.5;
    p.add(egui::Shape::convex_polygon(
        vec![point(0.05, 0.95), neck + side, neck - side],
        Color32::from_rgb(0xF0, 0xD0, 0xA0),
        Stroke::NONE,
    ));
    p.line_segment(
        [neck, end],
        Stroke::new(width, Color32::from_rgb(0xE8, 0xB3, 0x4B)),
    );
    p.line_segment([end, point(0.9, 0.1)], Stroke::new(width, CORAL));
    p.line_segment(
        [point(0.05, 0.95), point(0.13, 0.87)],
        Stroke::new(2.0, INK),
    );
}

fn paint_scissors(p: &Painter, r: Rect) {
    let point = |x, y| r.lerp_inside(vec2(x, y));
    let steel = Color32::from_rgb(0xC8, 0xD8, 0xE8);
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
            Color32::from_rgb(0xB4, 0x8E, 0xE0),
        );
        p.circle_filled(point(x, 0.79), r.width() * 0.1, INK);
    }
    p.circle_filled(point(0.5, 0.35), r.width() * 0.055, INK);
}

fn paint_bin(p: &Painter, r: Rect, permanent: bool) {
    let point = |x, y| r.lerp_inside(vec2(x, y));
    let fill = if permanent {
        CORAL
    } else {
        Color32::from_rgb(0x4F, 0xC1, 0xD1)
    };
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
            Color32::from_rgb(0x5A, 0x1E, 0x1E),
            fill,
        );
    } else {
        for x in [0.36, 0.5, 0.64] {
            p.line_segment([point(x, 0.43), point(x, 0.8)], Stroke::new(1.7, INK));
        }
    }
}

fn paint_extract(p: &Painter, r: Rect, overwrite: bool) {
    let point = |x, y| r.lerp_inside(vec2(x, y));
    paint_folder(
        p,
        Rect::from_min_max(point(0.02, 0.35), point(0.98, 0.98)),
        |c| c,
    );
    let fill = if overwrite { CORAL } else { GREEN };
    p.rect_filled(
        Rect::from_min_max(point(0.4, 0.02), point(0.6, 0.55)),
        1.0,
        fill,
    );
    p.add(egui::Shape::convex_polygon(
        vec![point(0.8, 0.49), point(0.5, 0.79), point(0.2, 0.49)],
        fill,
        Stroke::NONE,
    ));
}
