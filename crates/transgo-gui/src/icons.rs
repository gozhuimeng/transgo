//! 线条图标：全部用 egui painter 绘制，不依赖图标字体与 emoji。

use std::f32::consts::PI;

use eframe::egui::{
    self, pos2, Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Compare,
    Clock,
    Settings,
    Close,
    ChevronDown,
    ChevronUp,
    ChevronRight,
    ArrowRight,
    ArrowLeft,
    Copy,
    Check,
    Clipboard,
    Trash,
    Search,
    Plus,
    Sparkles,
    Info,
    Alert,
    Refresh,
    Eye,
    EyeOff,
    Folder,
    Zap,
    Puzzle,
    Translate,
    Download,
    Sliders,
    Type,
    Database,
    Pencil,
    Keyboard,
    Globe,
}

fn pt(rect: Rect, x: f32, y: f32) -> Pos2 {
    pos2(
        rect.min.x + rect.width() * x / 24.0,
        rect.min.y + rect.height() * y / 24.0,
    )
}

fn scale(rect: Rect) -> f32 {
    rect.width() / 24.0
}

fn line(painter: &Painter, rect: Rect, pts: &[(f32, f32)], stroke: Stroke) {
    let points: Vec<Pos2> = pts.iter().map(|&(x, y)| pt(rect, x, y)).collect();
    painter.add(Shape::line(points, stroke));
}

fn seg(painter: &Painter, rect: Rect, a: (f32, f32), b: (f32, f32), stroke: Stroke) {
    painter.line_segment([pt(rect, a.0, a.1), pt(rect, b.0, b.1)], stroke);
}

fn circle(painter: &Painter, rect: Rect, cx: f32, cy: f32, r: f32, stroke: Stroke) {
    painter.circle_stroke(pt(rect, cx, cy), r * scale(rect), stroke);
}

#[allow(clippy::too_many_arguments)]
fn rrect(
    painter: &Painter,
    rect: Rect,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    radius: f32,
    stroke: Stroke,
) {
    let r = Rect::from_min_max(pt(rect, x0, y0), pt(rect, x1, y1));
    painter.rect_stroke(
        r,
        CornerRadius::same(radius.max(1.0) as u8),
        stroke,
        StrokeKind::Inside,
    );
}

#[allow(clippy::too_many_arguments)]
fn arc(
    painter: &Painter,
    rect: Rect,
    cx: f32,
    cy: f32,
    r: f32,
    start: f32,
    end: f32,
    stroke: Stroke,
) {
    let steps = 18;
    let pts: Vec<Pos2> = (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            let a = start + (end - start) * t;
            pt(rect, cx + a.cos() * r, cy + a.sin() * r)
        })
        .collect();
    painter.add(Shape::line(pts, stroke));
}

/// 在给定矩形内绘制一个居中线条图标。
pub fn paint_icon(painter: &Painter, rect: Rect, icon: Icon, color: Color32, width: f32) {
    let side = rect.width().min(rect.height());
    let icon_rect = Rect::from_center_size(rect.center(), egui::vec2(side, side));
    let stroke = Stroke::new(width, color);
    match icon {
        Icon::Compare => {
            rrect(painter, icon_rect, 3.0, 4.0, 21.0, 20.0, 2.0, stroke);
            seg(painter, icon_rect, (12.0, 4.0), (12.0, 20.0), stroke);
        }
        Icon::Clock => {
            circle(painter, icon_rect, 12.0, 12.0, 9.0, stroke);
            line(
                painter,
                icon_rect,
                &[(12.0, 7.0), (12.0, 12.0), (15.0, 14.0)],
                stroke,
            );
        }
        Icon::Settings => {
            circle(painter, icon_rect, 12.0, 12.0, 3.2, stroke);
            for i in 0..8 {
                let a = i as f32 * PI / 4.0 + PI / 8.0;
                let (s, c) = a.sin_cos();
                seg(
                    painter,
                    icon_rect,
                    (12.0 + c * 5.4, 12.0 + s * 5.4),
                    (12.0 + c * 7.6, 12.0 + s * 7.6),
                    stroke,
                );
            }
        }
        Icon::Close => {
            seg(painter, icon_rect, (6.0, 6.0), (18.0, 18.0), stroke);
            seg(painter, icon_rect, (18.0, 6.0), (6.0, 18.0), stroke);
        }
        Icon::ChevronDown => {
            line(
                painter,
                icon_rect,
                &[(6.0, 9.0), (12.0, 15.0), (18.0, 9.0)],
                stroke,
            );
        }
        Icon::ChevronUp => {
            line(
                painter,
                icon_rect,
                &[(6.0, 15.0), (12.0, 9.0), (18.0, 15.0)],
                stroke,
            );
        }
        Icon::ChevronRight => {
            line(
                painter,
                icon_rect,
                &[(9.0, 6.0), (15.0, 12.0), (9.0, 18.0)],
                stroke,
            );
        }
        Icon::ArrowRight => {
            seg(painter, icon_rect, (5.0, 12.0), (19.0, 12.0), stroke);
            line(
                painter,
                icon_rect,
                &[(13.0, 6.0), (19.0, 12.0), (13.0, 18.0)],
                stroke,
            );
        }
        Icon::ArrowLeft => {
            seg(painter, icon_rect, (19.0, 12.0), (5.0, 12.0), stroke);
            line(
                painter,
                icon_rect,
                &[(11.0, 6.0), (5.0, 12.0), (11.0, 18.0)],
                stroke,
            );
        }
        Icon::Copy => {
            rrect(painter, icon_rect, 9.0, 9.0, 20.0, 20.0, 2.0, stroke);
            line(
                painter,
                icon_rect,
                &[(5.0, 15.0), (5.0, 5.0), (15.0, 5.0)],
                stroke,
            );
        }
        Icon::Check => {
            line(
                painter,
                icon_rect,
                &[(5.0, 12.0), (10.0, 17.0), (19.0, 7.0)],
                stroke,
            );
        }
        Icon::Clipboard => {
            rrect(painter, icon_rect, 5.0, 4.0, 19.0, 21.0, 2.0, stroke);
            rrect(painter, icon_rect, 9.0, 2.0, 15.0, 6.0, 1.0, stroke);
        }
        Icon::Trash => {
            seg(painter, icon_rect, (4.0, 7.0), (20.0, 7.0), stroke);
            seg(painter, icon_rect, (10.0, 11.0), (10.0, 17.0), stroke);
            seg(painter, icon_rect, (14.0, 11.0), (14.0, 17.0), stroke);
            line(
                painter,
                icon_rect,
                &[(6.0, 7.0), (7.0, 20.0), (17.0, 20.0), (18.0, 7.0)],
                stroke,
            );
            line(
                painter,
                icon_rect,
                &[(9.0, 7.0), (9.0, 4.0), (15.0, 4.0), (15.0, 7.0)],
                stroke,
            );
        }
        Icon::Search => {
            circle(painter, icon_rect, 11.0, 11.0, 7.0, stroke);
            seg(painter, icon_rect, (16.0, 16.0), (20.0, 20.0), stroke);
        }
        Icon::Plus => {
            seg(painter, icon_rect, (12.0, 5.0), (12.0, 19.0), stroke);
            seg(painter, icon_rect, (5.0, 12.0), (19.0, 12.0), stroke);
        }
        Icon::Sparkles => {
            line(
                painter,
                icon_rect,
                &[
                    (10.0, 3.0),
                    (11.8, 7.7),
                    (16.5, 9.5),
                    (11.8, 11.3),
                    (10.0, 16.0),
                    (8.2, 11.3),
                    (3.5, 9.5),
                    (8.2, 7.7),
                    (10.0, 3.0),
                ],
                stroke,
            );
            line(
                painter,
                icon_rect,
                &[
                    (18.0, 14.5),
                    (18.8, 16.7),
                    (21.0, 17.5),
                    (18.8, 18.3),
                    (18.0, 20.5),
                    (17.2, 18.3),
                    (15.0, 17.5),
                    (17.2, 16.7),
                    (18.0, 14.5),
                ],
                stroke,
            );
        }
        Icon::Info => {
            circle(painter, icon_rect, 12.0, 12.0, 9.0, stroke);
            seg(painter, icon_rect, (12.0, 11.0), (12.0, 16.0), stroke);
            painter.circle_filled(pt(icon_rect, 12.0, 7.8), scale(icon_rect) * 0.7, color);
        }
        Icon::Alert => {
            circle(painter, icon_rect, 12.0, 12.0, 9.0, stroke);
            seg(painter, icon_rect, (12.0, 7.5), (12.0, 13.0), stroke);
            painter.circle_filled(pt(icon_rect, 12.0, 16.3), scale(icon_rect) * 0.7, color);
        }
        Icon::Refresh => {
            arc(
                painter,
                icon_rect,
                12.0,
                12.0,
                8.0,
                -PI * 0.35,
                PI * 1.45,
                stroke,
            );
            line(
                painter,
                icon_rect,
                &[(16.3, 4.7), (18.4, 8.0), (14.6, 8.3)],
                stroke,
            );
        }
        Icon::Eye => {
            line(
                painter,
                icon_rect,
                &[
                    (2.0, 12.0),
                    (6.0, 8.0),
                    (12.0, 6.0),
                    (18.0, 8.0),
                    (22.0, 12.0),
                    (18.0, 16.0),
                    (12.0, 18.0),
                    (6.0, 16.0),
                    (2.0, 12.0),
                ],
                stroke,
            );
            circle(painter, icon_rect, 12.0, 12.0, 2.5, stroke);
        }
        Icon::EyeOff => {
            line(
                painter,
                icon_rect,
                &[
                    (2.0, 12.0),
                    (6.0, 8.0),
                    (12.0, 6.0),
                    (18.0, 8.0),
                    (22.0, 12.0),
                    (18.0, 16.0),
                    (12.0, 18.0),
                    (6.0, 16.0),
                    (2.0, 12.0),
                ],
                stroke,
            );
            circle(painter, icon_rect, 12.0, 12.0, 2.5, stroke);
            seg(painter, icon_rect, (4.0, 4.0), (20.0, 20.0), stroke);
        }
        Icon::Folder => {
            line(
                painter,
                icon_rect,
                &[
                    (3.0, 7.0),
                    (3.0, 19.0),
                    (21.0, 19.0),
                    (21.0, 9.0),
                    (11.0, 9.0),
                    (9.0, 7.0),
                    (3.0, 7.0),
                ],
                stroke,
            );
        }
        Icon::Zap => {
            line(
                painter,
                icon_rect,
                &[
                    (13.0, 2.0),
                    (4.0, 14.0),
                    (11.0, 14.0),
                    (10.0, 22.0),
                    (20.0, 10.0),
                    (13.0, 10.0),
                    (13.0, 2.0),
                ],
                stroke,
            );
        }
        Icon::Puzzle => {
            line(
                painter,
                icon_rect,
                &[
                    (10.0, 4.0),
                    (14.0, 4.0),
                    (14.0, 7.0),
                    (19.0, 7.0),
                    (19.0, 13.0),
                    (16.0, 13.0),
                    (16.0, 17.0),
                    (10.0, 17.0),
                    (10.0, 20.0),
                    (6.0, 20.0),
                    (6.0, 14.0),
                    (9.0, 14.0),
                    (9.0, 10.0),
                    (6.0, 10.0),
                    (6.0, 7.0),
                    (10.0, 7.0),
                    (10.0, 4.0),
                ],
                stroke,
            );
        }
        Icon::Translate => {
            rrect(painter, icon_rect, 3.0, 4.0, 15.0, 14.0, 2.0, stroke);
            line(
                painter,
                icon_rect,
                &[(6.0, 14.0), (6.5, 17.5), (9.0, 14.0)],
                stroke,
            );
            rrect(painter, icon_rect, 9.0, 10.0, 21.0, 20.0, 2.0, stroke);
            line(
                painter,
                icon_rect,
                &[(18.0, 20.0), (17.5, 23.0), (15.0, 20.0)],
                stroke,
            );
        }
        Icon::Download => {
            seg(painter, icon_rect, (12.0, 3.0), (12.0, 15.0), stroke);
            line(
                painter,
                icon_rect,
                &[(7.0, 10.0), (12.0, 15.0), (17.0, 10.0)],
                stroke,
            );
            seg(painter, icon_rect, (5.0, 20.0), (19.0, 20.0), stroke);
        }
        Icon::Sliders => {
            seg(painter, icon_rect, (4.0, 7.0), (8.0, 7.0), stroke);
            seg(painter, icon_rect, (12.0, 7.0), (20.0, 7.0), stroke);
            circle(painter, icon_rect, 10.0, 7.0, 2.0, stroke);
            seg(painter, icon_rect, (4.0, 12.0), (14.0, 12.0), stroke);
            seg(painter, icon_rect, (18.0, 12.0), (20.0, 12.0), stroke);
            circle(painter, icon_rect, 16.0, 12.0, 2.0, stroke);
            seg(painter, icon_rect, (4.0, 17.0), (6.0, 17.0), stroke);
            seg(painter, icon_rect, (10.0, 17.0), (20.0, 17.0), stroke);
            circle(painter, icon_rect, 8.0, 17.0, 2.0, stroke);
        }
        Icon::Type => {
            line(
                painter,
                icon_rect,
                &[(4.0, 7.0), (4.0, 5.0), (20.0, 5.0), (20.0, 7.0)],
                stroke,
            );
            seg(painter, icon_rect, (12.0, 5.0), (12.0, 19.0), stroke);
            seg(painter, icon_rect, (9.0, 19.0), (15.0, 19.0), stroke);
        }
        Icon::Database => {
            let top: Vec<Pos2> = (0..=24)
                .map(|i| {
                    let a = i as f32 / 24.0 * std::f32::consts::TAU;
                    pt(icon_rect, 12.0 + a.cos() * 8.0, 6.0 + a.sin() * 3.0)
                })
                .collect();
            painter.add(Shape::line(top, stroke));
            seg(painter, icon_rect, (4.0, 6.0), (4.0, 18.0), stroke);
            seg(painter, icon_rect, (20.0, 6.0), (20.0, 18.0), stroke);
            arc(painter, icon_rect, 12.0, 18.0, 8.0, 0.0, PI, stroke);
            arc(painter, icon_rect, 12.0, 12.0, 8.0, 0.0, PI, stroke);
        }
        Icon::Pencil => {
            line(
                painter,
                icon_rect,
                &[
                    (4.0, 20.0),
                    (4.0, 16.0),
                    (15.0, 5.0),
                    (19.0, 9.0),
                    (8.0, 20.0),
                    (4.0, 20.0),
                ],
                stroke,
            );
            seg(painter, icon_rect, (13.0, 7.0), (17.0, 11.0), stroke);
        }
        Icon::Keyboard => {
            rrect(painter, icon_rect, 3.0, 6.0, 21.0, 18.0, 2.0, stroke);
            for (x, y) in [
                (7.0, 10.0),
                (11.0, 10.0),
                (15.0, 10.0),
                (7.0, 14.0),
                (17.0, 10.0),
            ] {
                painter.circle_filled(pt(icon_rect, x, y), scale(icon_rect) * 0.55, color);
            }
            seg(painter, icon_rect, (10.5, 14.0), (15.0, 14.0), stroke);
        }
        Icon::Globe => {
            circle(painter, icon_rect, 12.0, 12.0, 9.0, stroke);
            seg(painter, icon_rect, (3.0, 12.0), (21.0, 12.0), stroke);
            line(
                painter,
                icon_rect,
                &[
                    (12.0, 3.0),
                    (9.0, 7.0),
                    (8.0, 12.0),
                    (9.0, 17.0),
                    (12.0, 21.0),
                    (15.0, 17.0),
                    (16.0, 12.0),
                    (15.0, 7.0),
                    (12.0, 3.0),
                ],
                stroke,
            );
        }
    }
}
