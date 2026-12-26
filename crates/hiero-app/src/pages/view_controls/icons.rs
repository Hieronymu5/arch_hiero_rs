//! The icons of the toolbar's quiet controls, as the prototype draws them.

use egui::Color32;
use hiero_editor::editor::GridMode;

/// The size of the perspective button's cube.
pub(super) const CUBE: f32 = 18.0;

/// Paints the prototype's 18px cube, drawn on a 20-unit grid, with its right face filled.
pub(super) fn cube_icon(painter: &egui::Painter, center: egui::Pos2, color: Color32) {
    let scale = CUBE / 20.0;
    let at = |x: f32, y: f32| center + egui::vec2(x - 10.0, y - 10.0) * scale;
    painter.add(egui::Shape::convex_polygon(
        vec![
            at(10.0, 10.0),
            at(16.5, 6.25),
            at(16.5, 13.75),
            at(10.0, 17.5),
        ],
        color,
        egui::Stroke::NONE,
    ));
    let stroke = egui::Stroke::new(1.6 * scale, color);
    painter.add(egui::Shape::closed_line(
        vec![
            at(10.0, 2.5),
            at(16.5, 6.25),
            at(16.5, 13.75),
            at(10.0, 17.5),
            at(3.5, 13.75),
            at(3.5, 6.25),
        ],
        stroke,
    ));
    painter.line(vec![at(3.5, 6.25), at(10.0, 10.0), at(16.5, 6.25)], stroke);
    painter.line_segment([at(10.0, 10.0), at(10.0, 17.5)], stroke);
}

/// Paints the prototype's 18px magnifier, drawn on a 20-unit grid: with a plus to zoom in, or a
/// minus to zoom out.
pub(super) fn magnifier_icon(
    painter: &egui::Painter,
    center: egui::Pos2,
    color: Color32,
    plus: bool,
) {
    let scale = 18.0 / 20.0;
    let at = |x: f32, y: f32| center + egui::vec2(x - 10.0, y - 10.0) * scale;
    let stroke = egui::Stroke::new(1.8 * scale, color);
    painter.circle_stroke(at(8.5, 8.5), 5.75 * scale, stroke);
    let line = |from: (f32, f32), to: (f32, f32)| {
        painter.line_segment([at(from.0, from.1), at(to.0, to.1)], stroke);
    };
    line((13.0, 13.0), (17.5, 17.5));
    line((6.0, 8.5), (11.0, 8.5));
    if plus {
        line((8.5, 6.0), (8.5, 11.0));
    }
}

/// Paints the prototype's 18px help icon, drawn on a 20-unit grid: a question mark in a circle.
pub(super) fn help_icon(painter: &egui::Painter, center: egui::Pos2, color: Color32) {
    use std::f32::consts::PI;
    const STEPS: u8 = 16;
    let scale = 18.0 / 20.0;
    let at = |x: f32, y: f32| center + egui::vec2(x - 10.0, y - 10.0) * scale;
    let stroke = egui::Stroke::new(1.7 * scale, color);
    painter.circle_stroke(at(10.0, 10.0), 7.75 * scale, stroke);
    // The hook: over the top of a circle about (10, 7.75), from its left round to its lower
    // right, then a curve down into the stem.
    let end = 1.95_f32.atan2(1.15);
    let mut points: Vec<egui::Pos2> = (0..=STEPS)
        .map(|i| {
            let angle = PI + (PI + end) * f32::from(i) / f32::from(STEPS);
            at(10.0 + 2.25 * angle.cos(), 7.75 + 2.25 * angle.sin())
        })
        .collect();
    let (p0, c1, c2, p3) = ((11.15, 9.7), (10.45, 10.1), (10.0, 10.65), (10.0, 11.5));
    for i in 1..=STEPS / 2 {
        let t = f32::from(i) / f32::from(STEPS / 2);
        let u = 1.0 - t;
        let bez = |a: f32, b: f32, c: f32, d: f32| {
            u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d
        };
        points.push(at(bez(p0.0, c1.0, c2.0, p3.0), bez(p0.1, c1.1, c2.1, p3.1)));
    }
    points.push(at(10.0, 11.75));
    painter.add(egui::Shape::line(points, stroke));
    // The dot, as the prototype's round stroke draws it.
    painter.circle_filled(at(10.0, 14.25), (0.4 + 1.7 / 2.0) * scale, color);
}

/// Paints the prototype's 18px grid icon: three rows of three dots, on a 20-unit grid.
pub(super) fn grid_icon(
    painter: &egui::Painter,
    center: egui::Pos2,
    color: Color32,
    mode: GridMode,
) {
    let scale = 18.0 / 20.0;
    let at = |x: f32, y: f32| center + egui::vec2(x - 10.0, y - 10.0) * scale;
    // Lines for grid lines; dots otherwise, as for no grid, which the button shows unshaded.
    if mode == GridMode::Lines {
        let stroke = egui::Stroke::new(1.4 * scale, color);
        for v in [4.0, 10.0, 16.0] {
            painter.line_segment([at(v, 3.0), at(v, 17.0)], stroke);
            painter.line_segment([at(3.0, v), at(17.0, v)], stroke);
        }
        return;
    }
    for y in [4.0, 10.0, 16.0] {
        for x in [4.0, 10.0, 16.0] {
            let at = center + egui::vec2(x - 10.0, y - 10.0) * scale;
            painter.circle_filled(at, 1.4 * scale, color);
        }
    }
}

/// Paints the prototype's 18px Properties panel icon, on a 20-unit grid: a window with a panel
/// at each side when `docked`, or one tab-topped panel on its left.
pub(super) fn panels_icon(
    painter: &egui::Painter,
    center: egui::Pos2,
    color: Color32,
    docked: bool,
) {
    let scale = 18.0 / 20.0;
    let at = |x: f32, y: f32| center + egui::vec2(x - 10.0, y - 10.0) * scale;
    let stroke = egui::Stroke::new(1.5 * scale, color);
    painter.rect_stroke(
        egui::Rect::from_min_max(at(2.5, 3.5), at(17.5, 16.5)),
        2.0 * scale,
        stroke,
        egui::StrokeKind::Middle,
    );
    let line = |from: (f32, f32), to: (f32, f32)| {
        painter.line_segment([at(from.0, from.1), at(to.0, to.1)], stroke);
    };
    if docked {
        line((6.75, 3.5), (6.75, 16.5));
        line((13.25, 3.5), (13.25, 16.5));
        return;
    }
    line((8.5, 3.5), (8.5, 16.5));
    line((2.5, 7.5), (8.5, 7.5));
    line((5.5, 3.5), (5.5, 7.5));
}
