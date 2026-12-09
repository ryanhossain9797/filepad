use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Stroke, pos2, vec2};

use super::{ActionIcon, Icon, paint_checkbox, paint_file, paint_folder, paint_icon, paint_page};
use crate::files::file_type::FileType;
use crate::ui::scale::ZoomAction;

pub(in crate::ui::widgets) fn paint_action(
    painter: &Painter,
    rect: Rect,
    icon: ActionIcon,
    fade: impl Fn(Color32) -> Color32,
) {
    match icon {
        ActionIcon::NewFile => {
            paint_file(painter, rect, FileType::Other, &fade);
            paint_plus_badge(painter, rect, &fade);
        }
        ActionIcon::NewFolder => {
            paint_folder(painter, rect, &fade);
            paint_plus_badge(painter, rect, &fade);
        }
        ActionIcon::Terminal => paint_terminal_window(painter, rect, &fade),
        ActionIcon::EmptyTrash => {
            paint_can(painter, rect, &fade);
            paint_badge(painter, rect, RED, &fade, |painter, c, r, white| {
                let stroke = Stroke::new(2.5, white);
                let arm = r * 0.4;
                painter.line_segment([c - vec2(arm, arm), c + vec2(arm, arm)], stroke);
                painter.line_segment([c + vec2(-arm, arm), c + vec2(arm, -arm)], stroke);
            });
        }
        ActionIcon::Paste => paint_clipboard_board(painter, rect, &fade),
        ActionIcon::Select(on) => paint_checklist(painter, rect, on, &fade),
        ActionIcon::Zoom(zoom) => {
            let (glyph, colors) = match zoom {
                ZoomAction::In => (Icon::ZoomIn, MINT),
                ZoomAction::Out => (Icon::ZoomOut, AMBER),
                ZoomAction::Reset => (Icon::ZoomReset, SKY),
            };
            paint_setting(painter, rect, glyph, colors, &fade);
        }
        ActionIcon::Hidden(shown) => {
            let glyph = if shown { Icon::Reveal } else { Icon::Conceal };
            paint_setting(painter, rect, glyph, PINK, &fade);
        }
        ActionIcon::Updates => paint_setting(painter, rect, Icon::Extract, LAVENDER, &fade),
        ActionIcon::Folder => paint_folder(painter, rect, &fade),
        ActionIcon::Log => paint_file(painter, rect, FileType::Text, &fade),
        ActionIcon::Eject => {
            paint_drive(painter, rect, &fade);
            paint_badge(painter, rect, GREEN, &fade, |painter, c, r, white| {
                painter.add(egui::Shape::convex_polygon(
                    vec![
                        pos2(c.x, c.y - r * 0.55),
                        pos2(c.x + r * 0.5, c.y + r * 0.05),
                        pos2(c.x - r * 0.5, c.y + r * 0.05),
                    ],
                    white,
                    Stroke::NONE,
                ));
                painter.line_segment(
                    [
                        pos2(c.x - r * 0.5, c.y + r * 0.4),
                        pos2(c.x + r * 0.5, c.y + r * 0.4),
                    ],
                    Stroke::new(2.5, white),
                );
            });
        }
        ActionIcon::Extract => {
            paint_file(painter, rect, FileType::Archive, &fade);
            paint_badge(painter, rect, GREEN, &fade, |painter, c, r, white| {
                let stroke = Stroke::new(2.5, white);
                painter.line_segment([pos2(c.x, c.y + r * 0.5), pos2(c.x, c.y - r * 0.5)], stroke);
                painter.line(
                    vec![
                        pos2(c.x - r * 0.45, c.y - r * 0.05),
                        pos2(c.x, c.y - r * 0.5),
                        pos2(c.x + r * 0.45, c.y - r * 0.05),
                    ],
                    stroke,
                );
            });
        }
    }
}

fn paint_drive(painter: &Painter, rect: Rect, fade: &impl Fn(Color32) -> Color32) {
    let body = Rect::from_center_size(
        rect.center() - vec2(0.0, rect.height() * 0.05),
        vec2(rect.width() * 0.5, rect.height() * 0.8),
    );
    painter.rect_filled(
        body,
        CornerRadius::same(5),
        fade(Color32::from_rgb(0x5A, 0x63, 0x70)),
    );
    let plug = Rect::from_center_size(
        pos2(body.center().x, body.top() + body.height() * 0.14),
        vec2(body.width() * 0.55, body.height() * 0.16),
    );
    painter.rect_filled(plug, CornerRadius::same(2), fade(Color32::from_gray(0xC8)));
    painter.circle_filled(
        pos2(body.center().x, body.bottom() - body.height() * 0.18),
        3.0,
        fade(Color32::from_rgb(0x7B, 0xE0, 0x8C)),
    );
}

const GREEN: Color32 = Color32::from_rgb(0x5B, 0xBF, 0x6A);
const RED: Color32 = Color32::from_rgb(0xE5, 0x5B, 0x5B);

fn paint_can(painter: &Painter, rect: Rect, fade: &impl Fn(Color32) -> Color32) {
    let grey = fade(Color32::from_rgb(0x5A, 0x63, 0x70));
    let light = fade(Color32::from_gray(0xC8));
    let lid = Rect::from_min_max(
        rect.lerp_inside(vec2(0.14, 0.1)),
        rect.lerp_inside(vec2(0.86, 0.2)),
    );
    let handle = Rect::from_min_max(
        rect.lerp_inside(vec2(0.38, 0.02)),
        rect.lerp_inside(vec2(0.62, 0.12)),
    );
    painter.rect_filled(handle, CornerRadius::same(2), light);
    painter.rect_filled(lid, CornerRadius::same(2), light);
    let body = Rect::from_min_max(
        rect.lerp_inside(vec2(0.2, 0.24)),
        rect.lerp_inside(vec2(0.8, 0.94)),
    );
    painter.rect_filled(body, CornerRadius::same(5), grey);
    let stroke = Stroke::new(3.0, fade(Color32::from_rgb(0x78, 0x82, 0x90)));
    for x in [0.36, 0.5, 0.64] {
        painter.line_segment(
            [
                rect.lerp_inside(vec2(x, 0.34)),
                rect.lerp_inside(vec2(x, 0.84)),
            ],
            stroke,
        );
    }
}

fn paint_badge(
    painter: &Painter,
    rect: Rect,
    color: Color32,
    fade: &impl Fn(Color32) -> Color32,
    glyph: impl FnOnce(&Painter, Pos2, f32, Color32),
) {
    let r = rect.height() * 0.2;
    let c = pos2(rect.right() - r * 0.9, rect.bottom() - r * 0.9);
    painter.circle_filled(c, r + 2.0, fade(Color32::from_rgb(0x1B, 0x1B, 0x1B)));
    painter.circle_filled(c, r, fade(color));
    glyph(painter, c, r, fade(Color32::WHITE));
}

fn paint_plus_badge(painter: &Painter, rect: Rect, fade: &impl Fn(Color32) -> Color32) {
    paint_badge(painter, rect, GREEN, fade, |painter, c, r, white| {
        let stroke = Stroke::new(2.5, white);
        let arm = r * 0.5;
        painter.line_segment([pos2(c.x - arm, c.y), pos2(c.x + arm, c.y)], stroke);
        painter.line_segment([pos2(c.x, c.y - arm), pos2(c.x, c.y + arm)], stroke);
    });
}

fn paint_terminal_window(painter: &Painter, rect: Rect, fade: &impl Fn(Color32) -> Color32) {
    let window = Rect::from_center_size(rect.center(), vec2(rect.width(), rect.height() * 0.84));
    painter.rect_filled(
        window,
        CornerRadius::same(6),
        fade(Color32::from_rgb(0x3A, 0x40, 0x48)),
    );
    let bar = Rect::from_min_size(window.min, vec2(window.width(), 12.0));
    painter.rect_filled(
        bar,
        CornerRadius {
            nw: 6,
            ne: 6,
            sw: 0,
            se: 0,
        },
        fade(Color32::from_rgb(0x55, 0x5D, 0x68)),
    );
    for (i, color) in [(0xE5, 0x73, 0x73), (0xF0, 0xC0, 0x60), (0x7B, 0xC6, 0x7B)]
        .into_iter()
        .enumerate()
    {
        let dot = pos2(bar.left() + 9.0 + i as f32 * 9.0, bar.center().y);
        painter.circle_filled(dot, 2.6, fade(Color32::from_rgb(color.0, color.1, color.2)));
    }
    let screen = Rect::from_min_max(
        pos2(window.left() + 10.0, bar.bottom() + 8.0),
        window.max - vec2(10.0, 10.0),
    );
    let green = Stroke::new(3.0, fade(Color32::from_rgb(0x7B, 0xE0, 0x8C)));
    let h = screen.height() * 0.28;
    let y = screen.top() + screen.height() * 0.4;
    painter.line(
        vec![
            pos2(screen.left(), y - h),
            pos2(screen.left() + 10.0, y),
            pos2(screen.left(), y + h),
        ],
        green,
    );
    painter.hline(
        (screen.left() + 15.0)..=(screen.left() + 29.0),
        y + h,
        green,
    );
}

fn paint_clipboard_board(painter: &Painter, rect: Rect, fade: &impl Fn(Color32) -> Color32) {
    let board = Rect::from_center_size(
        rect.center() + vec2(0.0, 2.0),
        vec2(rect.height() * 0.78, rect.height() - 4.0),
    );
    painter.rect_filled(
        board,
        CornerRadius::same(5),
        fade(Color32::from_rgb(0xB0, 0x83, 0x5A)),
    );
    let paper = board.shrink2(vec2(6.0, 8.0)).translate(vec2(0.0, 3.0));
    painter.rect_filled(
        paper,
        CornerRadius::same(2),
        fade(Color32::from_rgb(0xEE, 0xEE, 0xEE)),
    );
    let line = Stroke::new(2.0, fade(Color32::from_gray(0xA8)));
    for i in 0..3 {
        let y = paper.top() + paper.height() * (0.35 + 0.2 * i as f32);
        painter.hline((paper.left() + 5.0)..=(paper.right() - 5.0), y, line);
    }
    let clip = Rect::from_center_size(
        pos2(board.center().x, board.top() + 1.0),
        vec2(board.width() * 0.45, 9.0),
    );
    painter.rect_filled(clip, CornerRadius::same(3), fade(Color32::from_gray(0x9A)));
}

const MINT: (Color32, Color32) = (
    Color32::from_rgb(0x6F, 0xD3, 0xA8),
    Color32::from_rgb(0x17, 0x4A, 0x36),
);
const AMBER: (Color32, Color32) = (
    Color32::from_rgb(0xF2, 0xC3, 0x5B),
    Color32::from_rgb(0x5C, 0x45, 0x12),
);
const SKY: (Color32, Color32) = (
    Color32::from_rgb(0x8E, 0xC8, 0xF5),
    Color32::from_rgb(0x1F, 0x3F, 0x5C),
);
const PINK: (Color32, Color32) = (
    Color32::from_rgb(0xE8, 0x8F, 0xC7),
    Color32::from_rgb(0x5C, 0x1E, 0x45),
);
const LAVENDER: (Color32, Color32) = (
    Color32::from_rgb(0xB4, 0x9C, 0xF0),
    Color32::from_rgb(0x34, 0x24, 0x5C),
);

fn paint_setting(
    painter: &Painter,
    rect: Rect,
    icon: Icon,
    (paper, ink): (Color32, Color32),
    fade: &impl Fn(Color32) -> Color32,
) {
    paint_page(painter, rect, fade(paper), fade(ink));
    let glyph = Rect::from_center_size(
        rect.center() + vec2(0.0, rect.height() * 0.1),
        vec2(rect.height() * 0.5, rect.height() * 0.5),
    );
    paint_icon(painter, glyph, icon, fade(ink), fade(paper));
}

fn paint_checklist(painter: &Painter, rect: Rect, on: bool, fade: &impl Fn(Color32) -> Color32) {
    let shift = rect.height() * 0.05;
    let sheet = Rect::from_center_size(rect.center(), rect.size() * 0.94);
    paint_page(
        painter,
        sheet.translate(vec2(shift, -shift)),
        fade(Color32::from_rgb(0x8E, 0x95, 0x9E)),
        fade(Color32::from_rgb(0x5A, 0x63, 0x70)),
    );
    let ink = fade(Color32::from_rgb(0x8A, 0x8A, 0x8A));
    let page = paint_page(
        painter,
        sheet.translate(vec2(-shift, shift)),
        fade(Color32::from_rgb(0xE4, 0xE4, 0xE4)),
        ink,
    );
    let size = page.width() * 0.3;
    let left = page.left() + page.width() * 0.16;
    let line = Stroke::new(page.width() * 0.07, ink);
    for row in [0.45, 0.75] {
        let y = page.top() + page.height() * row;
        let check = Rect::from_min_size(pos2(left, y - size * 0.5), vec2(size, size));
        paint_checkbox(painter, check, on, fade(GREEN), ink);
        painter.hline(
            (check.right() + page.width() * 0.1)..=(page.right() - page.width() * 0.16),
            y,
            line,
        );
    }
    if on {
        paint_badge(painter, rect, GREEN, fade, |painter, c, r, white| {
            painter.line(
                vec![
                    pos2(c.x - r * 0.45, c.y + r * 0.02),
                    pos2(c.x - r * 0.12, c.y + r * 0.35),
                    pos2(c.x + r * 0.48, c.y - r * 0.32),
                ],
                Stroke::new(2.5, white),
            );
        });
    }
}
