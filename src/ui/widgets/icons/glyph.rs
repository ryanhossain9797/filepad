use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Stroke, StrokeKind, pos2, vec2};

use super::{Icon, paint_art};

pub(in crate::ui::widgets) fn paint_icon(
    painter: &Painter,
    rect: Rect,
    icon: Icon,
    color: Color32,
    background: Color32,
) {
    match icon {
        Icon::NewFile
        | Icon::NewFolder
        | Icon::Terminal
        | Icon::EmptyTrash
        | Icon::Select(_)
        | Icon::Updates
        | Icon::Folder
        | Icon::Log => paint_art(painter, rect, icon, (color, background), |c| c),
        Icon::Cut => paint_scissors(painter, rect, color),
        Icon::Copy => paint_copy(painter, rect, color, background),
        Icon::Extract => paint_extract(painter, rect, color, false),
        Icon::ExtractOver => paint_extract(painter, rect, color, true),
        Icon::Rename => paint_pencil(painter, rect, color),
        Icon::Trash => paint_trash(painter, rect, color, Mark::Lines),
        Icon::Delete => paint_trash(painter, rect, color, Mark::Cross),
        Icon::Restore => paint_trash(painter, rect, color, Mark::Up),
        Icon::Back => paint_back(painter, rect, color),
        Icon::Clear => paint_cross(painter, rect, color),
        Icon::Paste => paint_clipboard(painter, rect, color, background, false),
        Icon::PasteOver => paint_clipboard(painter, rect, color, background, true),
        Icon::Check => paint_tick(painter, rect, color),
        Icon::Edit => paint_document(painter, rect, color),
        Icon::Save => paint_floppy(painter, rect, color),
        Icon::Compress => paint_compress(painter, rect, color),
        Icon::Play | Icon::Run | Icon::RunWarning => paint_play(painter, rect, color),
        Icon::ZoomOut => paint_zoom(painter, rect, color, -1),
        Icon::ZoomReset => paint_zoom(painter, rect, color, 0),
        Icon::ZoomIn => paint_zoom(painter, rect, color, 1),
        Icon::Keyboard => paint_keyboard(painter, rect, color),
        Icon::Library => paint_library(painter, rect, color),
        Icon::MakeExecutable => paint_prompt(painter, rect, color),
        Icon::Reveal => paint_eye(painter, rect, color, false),
        Icon::Conceal => paint_eye(painter, rect, color, true),
        Icon::Eject => paint_eject(painter, rect, color),
        Icon::View => paint_frame(painter, rect, color),
        Icon::Previous => paint_chevron(painter, rect, color, false),
        Icon::Next => paint_chevron(painter, rect, color, true),
        Icon::Rotate => paint_rotate(painter, rect, color),
        Icon::Bookmark => paint_bookmark(painter, rect, color),
        Icon::Move => paint_move(painter, rect, color),
        Icon::Unlock => paint_unlock(painter, rect, color),
        Icon::Pause
        | Icon::Volume
        | Icon::Audio
        | Icon::Tracks
        | Icon::Sync
        | Icon::Fullscreen
        | Icon::Hide => {
            super::player::paint_icon(painter, rect, icon);
        }
    }
}

fn paint_bookmark(painter: &Painter, rect: Rect, color: Color32) {
    let at = |x: f32, y: f32| rect.lerp_inside(vec2(x, y));
    painter.add(egui::Shape::convex_polygon(
        vec![at(0.24, 0.1), at(0.76, 0.1), at(0.76, 0.9), at(0.5, 0.66)],
        color,
        Stroke::NONE,
    ));
    painter.add(egui::Shape::convex_polygon(
        vec![at(0.24, 0.1), at(0.5, 0.66), at(0.24, 0.9)],
        color,
        Stroke::NONE,
    ));
}

fn paint_unlock(painter: &Painter, rect: Rect, color: Color32) {
    let at = |x: f32, y: f32| rect.lerp_inside(vec2(x, y));
    let body = Rect::from_min_max(at(0.18, 0.46), at(0.82, 0.92));
    painter.rect_filled(body, CornerRadius::same(3), color);
    let stroke = Stroke::new(rect.width() * 0.1, color);
    let radius = rect.width() * 0.2;
    let center = at(0.62, 0.3);
    let arc: Vec<Pos2> = (0..=12)
        .map(|i| {
            let angle = std::f32::consts::PI * (1.0 + i as f32 / 12.0);
            center + vec2(angle.cos(), angle.sin()) * radius
        })
        .collect();
    painter.line(arc, stroke);
    painter.line_segment([center + vec2(radius, 0.0), at(0.82, 0.46)], stroke);
    painter.circle_filled(
        at(0.5, 0.66),
        rect.width() * 0.07,
        Color32::from_black_alpha(140),
    );
}

fn paint_move(painter: &Painter, rect: Rect, color: Color32) {
    let at = |x: f32, y: f32| rect.lerp_inside(vec2(x, y));
    painter.line_segment([at(0.5, 0.3), at(0.5, 0.7)], Stroke::new(3.0, color));
    for points in [
        [at(0.5, 0.06), at(0.8, 0.34), at(0.2, 0.34)],
        [at(0.5, 0.94), at(0.2, 0.66), at(0.8, 0.66)],
    ] {
        painter.add(egui::Shape::convex_polygon(
            points.to_vec(),
            color,
            Stroke::NONE,
        ));
    }
}

fn paint_frame(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(2.0, color);
    let at = |x: f32, y: f32| rect.lerp_inside(vec2(x, y));
    let frame = Rect::from_min_max(at(0.08, 0.18), at(0.92, 0.82));
    painter.rect_stroke(frame, CornerRadius::same(2), stroke, StrokeKind::Inside);
    painter.add(egui::Shape::convex_polygon(
        vec![at(0.18, 0.74), at(0.42, 0.42), at(0.62, 0.74)],
        color,
        Stroke::NONE,
    ));
    painter.circle_filled(at(0.7, 0.36), rect.width() * 0.07, color);
}

fn paint_chevron(painter: &Painter, rect: Rect, color: Color32, forward: bool) {
    let stroke = Stroke::new(3.0, color);
    let (tip, tail) = if forward { (0.68, 0.34) } else { (0.32, 0.66) };
    let at = |x: f32, y: f32| rect.lerp_inside(vec2(x, y));
    painter.line_segment([at(tail, 0.18), at(tip, 0.5)], stroke);
    painter.line_segment([at(tip, 0.5), at(tail, 0.82)], stroke);
}

fn paint_rotate(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(2.5, color);
    let center = rect.center();
    let radius = rect.width().min(rect.height()) * 0.34;
    let point = |turn: f32| {
        let angle = turn * std::f32::consts::TAU;
        center + vec2(angle.cos(), angle.sin()) * radius
    };
    let arc: Vec<Pos2> = (0..=20).map(|i| point(0.6 + i as f32 * 0.035)).collect();
    let end = *arc.last().unwrap_or(&center);
    painter.add(egui::Shape::line(arc, stroke));
    let head = radius * 0.5;
    painter.add(egui::Shape::convex_polygon(
        vec![
            end + vec2(-head, -head * 0.2),
            end + vec2(head * 0.6, -head * 0.2),
            end + vec2(-head * 0.2, head * 0.9),
        ],
        color,
        Stroke::NONE,
    ));
}

fn paint_eject(painter: &Painter, rect: Rect, color: Color32) {
    let at = |x: f32, y: f32| rect.lerp_inside(vec2(x, y));
    painter.add(egui::Shape::convex_polygon(
        vec![at(0.5, 0.18), at(0.86, 0.58), at(0.14, 0.58)],
        color,
        Stroke::NONE,
    ));
    painter.rect_filled(
        Rect::from_min_max(at(0.14, 0.7), at(0.86, 0.82)),
        CornerRadius::same(1),
        color,
    );
}

fn paint_eye(painter: &Painter, rect: Rect, color: Color32, struck: bool) {
    let stroke = Stroke::new(2.0, color);
    let at = |x: f32, y: f32| rect.lerp_inside(vec2(x, y));
    for y in [0.2, 0.8] {
        painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
            [at(0.08, 0.5), at(0.32, y), at(0.68, y), at(0.92, 0.5)],
            false,
            Color32::TRANSPARENT,
            stroke,
        ));
    }
    painter.circle_filled(rect.center(), rect.width().min(rect.height()) * 0.12, color);
    if struck {
        painter.line_segment([at(0.18, 0.15), at(0.82, 0.85)], stroke);
    }
}

fn paint_library(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(2.0, color);
    let case = Rect::from_center_size(
        rect.center(),
        vec2(rect.width() * 0.62, rect.height() * 0.82),
    );
    painter.rect_stroke(case, CornerRadius::same(3), stroke, StrokeKind::Middle);
    let (center, half) = (case.center(), case.width() * 0.24);
    painter.line_segment([center - vec2(half, 0.0), center + vec2(half, 0.0)], stroke);
    painter.line_segment([center - vec2(0.0, half), center + vec2(0.0, half)], stroke);
}

fn paint_prompt(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(2.5, color);
    let at = |x: f32, y: f32| rect.lerp_inside(vec2(x, y));
    painter.line_segment([at(0.18, 0.3), at(0.42, 0.5)], stroke);
    painter.line_segment([at(0.42, 0.5), at(0.18, 0.7)], stroke);
    painter.line_segment([at(0.5, 0.72), at(0.82, 0.72)], stroke);
}

fn paint_keyboard(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(2.0, color);
    let body = Rect::from_center_size(rect.center(), vec2(rect.width(), rect.height() * 0.66));
    painter.rect_stroke(body, CornerRadius::same(3), stroke, StrokeKind::Inside);
    let radius = rect.width() * 0.045;
    for row in 0..2 {
        let y = body.top() + body.height() * (0.3 + 0.22 * row as f32);
        for column in 0..5 {
            let x = body.left() + body.width() * (0.18 + 0.16 * column as f32);
            painter.circle_filled(pos2(x, y), radius, color);
        }
    }
    let y = body.top() + body.height() * 0.76;
    painter.line_segment(
        [
            pos2(body.left() + body.width() * 0.3, y),
            pos2(body.right() - body.width() * 0.3, y),
        ],
        stroke,
    );
}

fn paint_zoom(painter: &Painter, rect: Rect, color: Color32, step: i8) {
    let radius = rect.width().min(rect.height()) * 0.31;
    let center = rect.lerp_inside(vec2(0.4, 0.4));
    let stroke = Stroke::new(2.5, color);
    painter.circle_stroke(center, radius, stroke);
    let diagonal = vec2(1.0, 1.0).normalized();
    painter.line_segment(
        [center + diagonal * radius, rect.lerp_inside(vec2(0.9, 0.9))],
        stroke,
    );
    if step == 0 {
        painter.circle_filled(center, radius * 0.2, color);
    } else {
        let half = radius * 0.5;
        painter.line_segment([center - vec2(half, 0.0), center + vec2(half, 0.0)], stroke);
        if step > 0 {
            painter.line_segment([center - vec2(0.0, half), center + vec2(0.0, half)], stroke);
        }
    }
}

fn paint_play(painter: &Painter, rect: Rect, color: Color32) {
    let (cy, half) = (rect.center().y, rect.height() * 0.42);
    let left = rect.left() + rect.width() * 0.2;
    painter.add(egui::Shape::convex_polygon(
        vec![
            pos2(left, cy - half),
            pos2(rect.right() - rect.width() * 0.08, cy),
            pos2(left, cy + half),
        ],
        color,
        Stroke::NONE,
    ));
}

#[derive(Clone, Copy)]
enum Mark {
    Lines,
    Cross,
    Up,
}

fn paint_trash(painter: &Painter, rect: Rect, color: Color32, mark: Mark) {
    let stroke = Stroke::new(2.0, color);
    let lid_y = rect.top() + rect.height() * 0.2;
    painter.line_segment(
        [pos2(rect.left(), lid_y), pos2(rect.right(), lid_y)],
        stroke,
    );
    let handle = Rect::from_min_max(
        pos2(rect.center().x - rect.width() * 0.15, rect.top()),
        pos2(rect.center().x + rect.width() * 0.15, lid_y),
    );
    painter.rect_stroke(handle, CornerRadius::same(2), stroke, StrokeKind::Inside);
    let body = Rect::from_min_max(
        pos2(rect.left() + rect.width() * 0.12, lid_y),
        pos2(rect.right() - rect.width() * 0.12, rect.bottom()),
    );
    painter.rect_stroke(body, CornerRadius::same(3), stroke, StrokeKind::Inside);
    let inner = body.shrink2(vec2(body.width() * 0.28, body.height() * 0.22));
    match mark {
        Mark::Cross => {
            painter.line_segment([inner.left_top(), inner.right_bottom()], stroke);
            painter.line_segment([inner.right_top(), inner.left_bottom()], stroke);
        }
        Mark::Lines => {
            for x in [inner.left(), inner.center().x, inner.right()] {
                painter.line_segment([pos2(x, inner.top()), pos2(x, inner.bottom())], stroke);
            }
        }
        Mark::Up => {
            let (top, bottom) = (inner.center_top(), inner.center_bottom());
            painter.line_segment([top, bottom], stroke);
            painter.line(
                vec![
                    pos2(inner.left(), top.y + inner.width() * 0.5),
                    top,
                    pos2(inner.right(), top.y + inner.width() * 0.5),
                ],
                stroke,
            );
        }
    }
}

fn paint_pencil(painter: &Painter, rect: Rect, color: Color32) {
    let tip = rect.lerp_inside(vec2(0.08, 0.92));
    let neck = rect.lerp_inside(vec2(0.28, 0.72));
    let end = rect.lerp_inside(vec2(0.9, 0.1));
    painter.line_segment([neck, end], Stroke::new(rect.width() * 0.2, color));
    let side = (end - neck).normalized().rot90() * rect.width() * 0.1;
    painter.add(egui::Shape::convex_polygon(
        vec![tip, neck + side, neck - side],
        color,
        Stroke::NONE,
    ));
}

fn paint_document(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(2.0, color);
    let page = Rect::from_min_max(
        pos2(rect.left() + rect.width() * 0.15, rect.top()),
        pos2(rect.right() - rect.width() * 0.15, rect.bottom()),
    );
    painter.rect_stroke(page, CornerRadius::same(3), stroke, StrokeKind::Inside);
    for (t, len) in [(0.25, 0.7), (0.42, 0.55), (0.59, 0.7), (0.76, 0.4)] {
        let y = page.top() + page.height() * t;
        let x = page.left() + page.width() * 0.18;
        painter.line_segment(
            [pos2(x, y), pos2(x + page.width() * 0.64 * len / 0.7, y)],
            Stroke::new(1.5, color),
        );
    }
}

fn paint_compress(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(2.0, color);
    let box_rect = Rect::from_center_size(
        rect.center(),
        vec2(rect.width() * 0.7, rect.height() * 0.34),
    );
    painter.rect_stroke(box_rect, CornerRadius::same(2), stroke, StrokeKind::Inside);
    let x = rect.center().x;
    let head = rect.width() * 0.16;
    for (from, to) in [
        (rect.top(), box_rect.top() - 3.0),
        (rect.bottom(), box_rect.bottom() + 3.0),
    ] {
        painter.line_segment([pos2(x, from), pos2(x, to)], stroke);
        let dir = if to > from { -1.0 } else { 1.0 };
        painter.line_segment([pos2(x, to), pos2(x - head, to + dir * head)], stroke);
        painter.line_segment([pos2(x, to), pos2(x + head, to + dir * head)], stroke);
    }
}

fn paint_floppy(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(2.0, color);
    let body = rect.shrink(rect.width() * 0.06);
    painter.rect_stroke(body, CornerRadius::same(3), stroke, StrokeKind::Inside);
    let shutter = Rect::from_min_max(
        pos2(body.left() + body.width() * 0.25, body.top()),
        pos2(
            body.right() - body.width() * 0.2,
            body.top() + body.height() * 0.32,
        ),
    );
    painter.rect_stroke(shutter, CornerRadius::same(1), stroke, StrokeKind::Inside);
    let label = Rect::from_min_max(
        pos2(
            body.left() + body.width() * 0.2,
            body.top() + body.height() * 0.55,
        ),
        pos2(body.right() - body.width() * 0.2, body.bottom()),
    );
    painter.rect_stroke(label, CornerRadius::same(1), stroke, StrokeKind::Inside);
}

fn paint_back(painter: &Painter, rect: Rect, color: Color32) {
    let (cy, head_x) = (rect.center().y, rect.left() + rect.width() * 0.45);
    let half = rect.height() * 0.38;
    painter.add(egui::Shape::convex_polygon(
        vec![
            pos2(rect.left(), cy),
            pos2(head_x, cy - half),
            pos2(head_x, cy + half),
        ],
        color,
        Stroke::NONE,
    ));
    let shaft = Rect::from_min_max(
        pos2(head_x - 1.0, cy - half * 0.38),
        pos2(rect.right(), cy + half * 0.38),
    );
    painter.rect_filled(shaft, CornerRadius::same(2), color);
}

fn paint_cross(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(3.0, color);
    let r = rect.shrink(rect.width() * 0.15);
    painter.line_segment([r.left_top(), r.right_bottom()], stroke);
    painter.line_segment([r.right_top(), r.left_bottom()], stroke);
}

fn paint_tick(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(3.0, color);
    let (l, b, r) = (
        rect.lerp_inside(vec2(0.1, 0.55)),
        rect.lerp_inside(vec2(0.38, 0.82)),
        rect.lerp_inside(vec2(0.9, 0.2)),
    );
    painter.line_segment([l, b], stroke);
    painter.line_segment([b, r], stroke);
}

fn paint_clipboard(
    painter: &Painter,
    rect: Rect,
    color: Color32,
    background: Color32,
    filled: bool,
) {
    let stroke = Stroke::new(2.0, color);
    let board = Rect::from_min_max(
        pos2(
            rect.left() + rect.width() * 0.12,
            rect.top() + rect.height() * 0.1,
        ),
        pos2(rect.right() - rect.width() * 0.12, rect.bottom()),
    );
    painter.rect_stroke(board, CornerRadius::same(3), stroke, StrokeKind::Inside);
    if filled {
        painter.rect_filled(board, CornerRadius::same(3), color);
    }
    let lines = if filled { background } else { color };
    let clip = Rect::from_center_size(
        pos2(rect.center().x, board.top()),
        vec2(rect.width() * 0.4, rect.height() * 0.18),
    );
    painter.rect_filled(clip, CornerRadius::same(2), background);
    painter.rect_stroke(clip, CornerRadius::same(2), stroke, StrokeKind::Inside);
    for t in [0.45, 0.65, 0.85] {
        let y = board.top() + board.height() * t;
        painter.line_segment(
            [pos2(board.left() + 6.0, y), pos2(board.right() - 6.0, y)],
            Stroke::new(1.5, lines),
        );
    }
}

fn paint_scissors(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(2.0, color);
    let ring = rect.width() * 0.18;
    let left = pos2(rect.left() + ring, rect.bottom() - ring);
    let right = pos2(rect.right() - ring, rect.bottom() - ring);
    painter.circle_stroke(left, ring, stroke);
    painter.circle_stroke(right, ring, stroke);
    let toward = |from: Pos2, to: Pos2| from + (to - from).normalized() * ring;
    let top_left = pos2(rect.left() + rect.width() * 0.3, rect.top());
    let top_right = pos2(rect.right() - rect.width() * 0.3, rect.top());
    painter.line_segment([toward(left, top_right), top_right], stroke);
    painter.line_segment([toward(right, top_left), top_left], stroke);
}

fn paint_extract(painter: &Painter, rect: Rect, color: Color32, filled: bool) {
    let stroke = Stroke::new(2.0, color);
    let top = rect.top() + rect.height() * 0.45;
    let (l, r, b) = (rect.left(), rect.right(), rect.bottom());
    painter.line_segment([pos2(l, top), pos2(l, b)], stroke);
    painter.line_segment([pos2(l, b), pos2(r, b)], stroke);
    painter.line_segment([pos2(r, b), pos2(r, top)], stroke);
    if filled {
        let fill = Rect::from_min_max(pos2(l, b - rect.height() * 0.14), pos2(r, b));
        painter.rect_filled(fill, CornerRadius::ZERO, color);
    }
    let x = rect.center().x;
    let tip = pos2(x, b - rect.height() * 0.2);
    painter.line_segment([pos2(x, rect.top()), tip], stroke);
    let head = rect.width() * 0.22;
    painter.line_segment([tip, tip + vec2(-head, -head)], stroke);
    painter.line_segment([tip, tip + vec2(head, -head)], stroke);
}

fn paint_copy(painter: &Painter, rect: Rect, color: Color32, background: Color32) {
    let stroke = Stroke::new(2.0, color);
    let size = vec2(rect.width() * 0.68, rect.height() * 0.78);
    let back = Rect::from_min_size(rect.min, size);
    let front = Rect::from_min_size(rect.max - size, size);
    painter.rect_stroke(back, CornerRadius::same(2), stroke, StrokeKind::Inside);
    painter.rect_filled(front, CornerRadius::same(2), background);
    painter.rect_stroke(front, CornerRadius::same(2), stroke, StrokeKind::Inside);
}
