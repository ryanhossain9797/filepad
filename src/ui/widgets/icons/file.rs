use egui::{Color32, CornerRadius, Painter, Rect, Stroke, pos2, vec2};

use crate::files::file_type::FileType;

pub(in crate::ui::widgets) fn paint_file(
    painter: &Painter,
    rect: Rect,
    file_type: FileType,
    fade: impl Fn(Color32) -> Color32,
) {
    let (paper, ink) = file_colors(file_type);
    let (paper, ink) = (fade(paper), fade(ink));
    let page = paint_page(painter, rect, paper, ink);
    let fold = page.width() * 0.28;
    let area = Rect::from_min_max(
        pos2(
            page.left() + page.width() * 0.16,
            page.top() + fold + page.height() * 0.06,
        ),
        pos2(
            page.right() - page.width() * 0.16,
            page.bottom() - page.height() * 0.125,
        ),
    );
    let stroke = Stroke::new(page.width() * 0.07, ink);
    match file_type {
        FileType::Text => paint_lines(painter, area, &[1.0, 1.0, 1.0, 0.6], ink),
        FileType::Document => {
            painter.rect_filled(
                Rect::from_min_size(area.min, vec2(area.width(), area.height() * 0.22)),
                CornerRadius::same(1),
                ink,
            );
            let below = Rect::from_min_max(
                pos2(area.left(), area.top() + area.height() * 0.3),
                area.max,
            );
            paint_lines(painter, below, &[1.0, 1.0, 0.7], ink);
        }
        FileType::Code => paint_code(painter, area, stroke),
        FileType::Image => paint_picture(painter, area, ink),
        FileType::Video => {
            let c = area.center();
            let r = area.width().min(area.height()) * 0.42;
            painter.add(egui::Shape::convex_polygon(
                vec![
                    pos2(c.x - r * 0.6, c.y - r),
                    pos2(c.x + r, c.y),
                    pos2(c.x - r * 0.6, c.y + r),
                ],
                ink,
                Stroke::NONE,
            ));
        }
        FileType::Audio => paint_note(painter, area, ink),
        FileType::Archive => paint_zipper(painter, page, ink),
        FileType::Executable => paint_prompt(painter, area, stroke),
        FileType::Other => {}
    }
}

pub(in crate::ui::widgets) fn paint_page(
    painter: &Painter,
    rect: Rect,
    paper: Color32,
    ink: Color32,
) -> Rect {
    let page = Rect::from_center_size(rect.center(), vec2(rect.height() * 0.78, rect.height()));
    painter.rect_filled(page, CornerRadius::same(4), paper);
    let fold = page.width() * 0.28;
    painter.add(egui::Shape::convex_polygon(
        vec![
            pos2(page.right() - fold, page.top()),
            pos2(page.right(), page.top() + fold),
            pos2(page.right() - fold, page.top() + fold),
        ],
        ink.gamma_multiply(0.45),
        Stroke::NONE,
    ));
    page
}

fn file_colors(file_type: FileType) -> (Color32, Color32) {
    match file_type {
        FileType::Text => (
            Color32::from_rgb(0xD8, 0xD8, 0xD8),
            Color32::from_rgb(0x9A, 0x9A, 0x9A),
        ),
        FileType::Other => (
            Color32::from_rgb(0xBD, 0xBD, 0xBD),
            Color32::from_rgb(0x8A, 0x8A, 0x8A),
        ),
        FileType::Code => (
            Color32::from_rgb(0x7F, 0xB2, 0xF0),
            Color32::from_rgb(0x1F, 0x3A, 0x5C),
        ),
        FileType::Document => (
            Color32::from_rgb(0xF0, 0xA0, 0x60),
            Color32::from_rgb(0x5C, 0x35, 0x18),
        ),
        FileType::Image => (
            Color32::from_rgb(0x7B, 0xC6, 0x7B),
            Color32::from_rgb(0x1E, 0x4D, 0x24),
        ),
        FileType::Video => (
            Color32::from_rgb(0xE5, 0x73, 0x73),
            Color32::from_rgb(0x5A, 0x1E, 0x1E),
        ),
        FileType::Audio => (
            Color32::from_rgb(0xB4, 0x8E, 0xE0),
            Color32::from_rgb(0x3E, 0x2A, 0x5C),
        ),
        FileType::Archive => (
            Color32::from_rgb(0xC9, 0xA2, 0x7A),
            Color32::from_rgb(0x5A, 0x40, 0x27),
        ),
        FileType::Executable => (
            Color32::from_rgb(0x4F, 0xC1, 0xD1),
            Color32::from_rgb(0x14, 0x47, 0x4F),
        ),
    }
}

fn paint_lines(painter: &Painter, area: Rect, widths: &[f32], ink: Color32) {
    let stroke = Stroke::new(area.width() * 0.06, ink);
    let gap = area.height() / widths.len() as f32;
    for (i, width) in widths.iter().enumerate() {
        let y = area.top() + gap * (i as f32 + 0.5);
        painter.hline(area.left()..=area.left() + area.width() * width, y, stroke);
    }
}

fn paint_code(painter: &Painter, area: Rect, stroke: Stroke) {
    let (c, w, h) = (area.center(), area.width() * 0.5, area.height() * 0.28);
    let chevron = |tip: f32, back: f32| {
        painter.line(
            vec![pos2(back, c.y - h), pos2(tip, c.y), pos2(back, c.y + h)],
            stroke,
        );
    };
    chevron(c.x - w, c.x - w * 0.45);
    chevron(c.x + w, c.x + w * 0.45);
    painter.line_segment(
        [
            pos2(c.x + w * 0.18, c.y - h * 1.1),
            pos2(c.x - w * 0.18, c.y + h * 1.1),
        ],
        stroke,
    );
}

fn paint_picture(painter: &Painter, area: Rect, ink: Color32) {
    let (l, r, b) = (area.left(), area.right(), area.bottom());
    let w = area.width();
    painter.circle_filled(pos2(r - w * 0.2, area.top() + w * 0.2), w * 0.14, ink);
    painter.add(egui::Shape::convex_polygon(
        vec![
            pos2(l, b),
            pos2(l + w * 0.38, b - area.height() * 0.55),
            pos2(l + w * 0.76, b),
        ],
        ink,
        Stroke::NONE,
    ));
    painter.add(egui::Shape::convex_polygon(
        vec![
            pos2(l + w * 0.45, b),
            pos2(l + w * 0.72, b - area.height() * 0.35),
            pos2(r, b),
        ],
        ink,
        Stroke::NONE,
    ));
}

fn paint_note(painter: &Painter, area: Rect, ink: Color32) {
    let w = area.width();
    let head = pos2(area.left() + w * 0.32, area.bottom() - w * 0.18);
    let radius = w * 0.17;
    painter.circle_filled(head, radius, ink);
    let stem_x = head.x + radius * 0.85;
    let top = area.top() + area.height() * 0.08;
    let stroke = Stroke::new(w * 0.09, ink);
    painter.line_segment([pos2(stem_x, head.y), pos2(stem_x, top)], stroke);
    painter.line(
        vec![
            pos2(stem_x, top),
            pos2(stem_x + w * 0.3, top + area.height() * 0.2),
            pos2(stem_x + w * 0.28, top + area.height() * 0.4),
        ],
        stroke,
    );
}

fn paint_zipper(painter: &Painter, page: Rect, ink: Color32) {
    let x = page.center().x - 4.0;
    let tooth = vec2(4.0, 3.5);
    let mut y = page.top() + 2.0;
    let mut left = true;
    while y < page.top() + page.height() * 0.62 {
        let min = pos2(if left { x } else { x + tooth.x }, y);
        painter.rect_filled(Rect::from_min_size(min, tooth), CornerRadius::ZERO, ink);
        y += tooth.y;
        left = !left;
    }
    let tab = Rect::from_min_size(pos2(x - 1.0, y + 1.0), vec2(10.0, page.height() * 0.2));
    painter.rect_filled(tab, CornerRadius::same(2), ink);
}

fn paint_prompt(painter: &Painter, area: Rect, stroke: Stroke) {
    let (l, c) = (area.left(), area.center());
    let h = area.height() * 0.22;
    painter.line(
        vec![
            pos2(l + 2.0, c.y - h),
            pos2(l + area.width() * 0.4, c.y),
            pos2(l + 2.0, c.y + h),
        ],
        stroke,
    );
    painter.hline((l + area.width() * 0.5)..=area.right(), c.y + h, stroke);
}
