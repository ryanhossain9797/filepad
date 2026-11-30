use super::Icon;
use crate::files::file_type::FileType;
use egui::{Color32, Painter, Rect, Stroke, StrokeKind, vec2};

pub(super) fn paint_icon(p: &Painter, r: Rect, icon: Icon) {
    let point = |x, y| r.lerp_inside(vec2(x, y));
    let gold = Color32::from_rgb(0xE8, 0xB3, 0x4B);
    let purple = Color32::from_rgb(0xB4, 0x8E, 0xE0);
    let blue = Color32::from_rgb(0x7F, 0xB2, 0xF0);
    let ink = Color32::from_rgb(0x3E, 0x2A, 0x5C);
    let size = r.width().min(r.height());
    let radius = (size * 0.065).round() as u8;
    match icon {
        Icon::Pause => {
            for x in [0.2, 0.6] {
                p.rect_filled(
                    Rect::from_min_max(point(x, 0.1), point(x + 0.2, 0.9)),
                    radius,
                    gold,
                );
            }
        }
        Icon::Volume => {
            p.rect_filled(
                Rect::from_min_max(point(0.04, 0.34), point(0.29, 0.66)),
                radius,
                Color32::from_rgb(0xF0, 0xA0, 0x60),
            );
            p.add(egui::Shape::convex_polygon(
                vec![
                    point(0.25, 0.34),
                    point(0.55, 0.08),
                    point(0.55, 0.92),
                    point(0.25, 0.66),
                ],
                gold,
                Stroke::NONE,
            ));
            let green = Color32::from_rgb(0x7B, 0xC6, 0x7B);
            for (x, top, width) in [(0.66, 0.33, 0.13), (0.79, 0.16, 0.18)] {
                p.add(egui::epaint::CubicBezierShape::from_points_stroke(
                    [
                        point(x, top),
                        point(x + width, top + 0.09),
                        point(x + width, 0.91 - top),
                        point(x, 1.0 - top),
                    ],
                    false,
                    Color32::TRANSPARENT,
                    Stroke::new(size * 0.08, green),
                ));
            }
        }
        Icon::Audio => {
            {
                let points = [(0.14, 0.63), (0.14, 0.02), (0.86, 0.02), (0.86, 0.63)];
                p.add(egui::epaint::CubicBezierShape::from_points_stroke(
                    points.map(|(x, y)| point(x, y)),
                    false,
                    Color32::TRANSPARENT,
                    Stroke::new(size * 0.12, purple),
                ));
            }
            for x in [0.05, 0.68] {
                let cup = Rect::from_min_max(point(x, 0.47), point(x + 0.27, 0.91));
                p.rect_filled(cup, radius, purple);
                p.rect_filled(
                    cup.shrink2(vec2(size * 0.065, size * 0.065)),
                    (size * 0.035) as u8,
                    ink,
                );
            }
        }
        Icon::Tracks => {
            super::paint_file(
                p,
                Rect::from_min_max(point(0.02, 0.02), point(0.65, 0.8)),
                FileType::Audio,
                |c| c,
            );
            super::paint_file(
                p,
                Rect::from_min_max(point(0.38, 0.24), point(1.0, 1.0)),
                FileType::Text,
                |c| c,
            );
        }
        Icon::Sync => paint_sync(p, r, gold, purple, blue, ink),
        Icon::Fullscreen => paint_fullscreen(p, r, blue, purple, ink),
        Icon::Hide => paint_hide(p, r, blue, ink),
        _ => {}
    }
}

fn paint_fullscreen(p: &Painter, r: Rect, blue: Color32, purple: Color32, ink: Color32) {
    let point = |x, y| r.lerp_inside(vec2(x, y));
    let size = r.width().min(r.height());
    let radius = (size * 0.065).round() as u8;

    let screen = Rect::from_min_max(point(0.21, 0.27), point(0.79, 0.73));
    p.rect_filled(screen, radius, blue);
    p.rect_stroke(
        screen,
        radius,
        Stroke::new(size * 0.05, ink),
        StrokeKind::Inside,
    );
    for (x, y, sx, sy) in [
        (0.08, 0.1, 1.0, 1.0),
        (0.92, 0.1, -1.0, 1.0),
        (0.08, 0.9, 1.0, -1.0),
        (0.92, 0.9, -1.0, -1.0),
    ] {
        let corner = point(x, y);
        p.add(egui::Shape::line(
            vec![
                corner + vec2(sx * r.width() * 0.2, 0.0),
                corner,
                corner + vec2(0.0, sy * r.height() * 0.2),
            ],
            Stroke::new(size * 0.08, purple),
        ));
    }
}

fn paint_hide(p: &Painter, r: Rect, blue: Color32, ink: Color32) {
    let point = |x, y| r.lerp_inside(vec2(x, y));
    let size = r.width().min(r.height());

    for y in [0.1, 0.9] {
        p.add(egui::epaint::CubicBezierShape::from_points_stroke(
            [
                point(0.06, 0.5),
                point(0.3, y),
                point(0.7, y),
                point(0.94, 0.5),
            ],
            true,
            Color32::from_rgb(0xE5, 0xEF, 0xFA),
            Stroke::NONE,
        ));
    }
    p.circle_filled(r.center(), size * 0.18, blue);
    p.circle_filled(r.center(), size * 0.08, ink);
    p.line_segment(
        [point(0.16, 0.1), point(0.84, 0.9)],
        Stroke::new(size * 0.1, Color32::from_rgb(0xE5, 0x73, 0x73)),
    );
}

fn paint_sync(p: &Painter, r: Rect, gold: Color32, purple: Color32, blue: Color32, ink: Color32) {
    let point = |x, y| r.lerp_inside(vec2(x, y));
    let size = r.width().min(r.height());
    let caption = Rect::from_min_max(point(0.0, 0.02), point(1.0, 0.42));
    p.rect_filled(caption, (size * 0.1).round() as u8, purple);
    for (from, to) in [(0.14, 0.38), (0.62, 0.86)] {
        p.line_segment(
            [point(from, 0.22), point(to, 0.22)],
            Stroke::new(size * 0.1, ink),
        );
    }
    let baseline = 0.98;
    for (i, height) in [0.22, 0.4, 0.3, 0.46, 0.2].iter().enumerate() {
        let x = 0.02 + i as f32 * 0.2;
        p.rect_filled(
            Rect::from_min_max(point(x, baseline - height), point(x + 0.15, baseline)),
            (size * 0.05).round() as u8,
            blue,
        );
    }
    p.line_segment(
        [point(0.5, 0.3), point(0.5, 1.0)],
        Stroke::new(size * 0.11, gold),
    );
    p.circle_filled(point(0.5, 0.3), size * 0.13, gold);
}
