//! The icons drawn on the format bar's buttons.

use egui::Color32;
use hiero_core::arrow_path::Routing;
use hiero_editor::formatting::{LayerOrder, TextAlign, VerticalAlign};

/// The prototype's 18px icons are drawn on a 20-unit grid.
pub(super) const ICON: f32 = 18.0;

/// Paints lines through `points` on the 20-unit grid, around `center`.
pub(super) fn lines(
    painter: &egui::Painter,
    center: egui::Pos2,
    color: Color32,
    paths: &[&[(f32, f32)]],
) {
    let scale = ICON / 20.0;
    let stroke = egui::Stroke::new(1.8 * scale, color);
    for path in paths {
        let points = path
            .iter()
            .map(|&(x, y)| center + egui::vec2(x - 10.0, y - 10.0) * scale)
            .collect();
        painter.add(egui::Shape::line(points, stroke));
    }
}

/// An ArchiMate kind's corner symbol, in the button's colour.
pub(super) fn symbol_icon(
    painter: &egui::Painter,
    center: egui::Pos2,
    color: Color32,
    icon: hiero_core::archimate::ArchimateIcon,
) {
    let [r, g, b, _] = color.to_srgba_unmultiplied();
    let stroke = format!("#{r:02x}{g:02x}{b:02x}");
    let nodes = hiero_core::archimate::palette_icon(
        hiero_core::archimate::ArchimateShape::Square,
        Some(icon),
        "none",
        &stroke,
    );
    let zoom = ICON / 16.0;
    hiero_editor::paint::paint_icon(painter, center - egui::vec2(8.0, 8.0) * zoom, zoom, &nodes);
}

/// Three lines, lined up on the left, the middle, or the right.
pub(super) fn align_icon(
    painter: &egui::Painter,
    center: egui::Pos2,
    color: Color32,
    align: TextAlign,
) {
    let rows: [(f32, f32); 3] = match align {
        TextAlign::Left => [(3.0, 17.0), (3.0, 12.0), (3.0, 15.0)],
        TextAlign::Center => [(3.0, 17.0), (5.5, 14.5), (4.0, 16.0)],
        TextAlign::Right => [(3.0, 17.0), (8.0, 17.0), (5.0, 17.0)],
    };
    let [a, b, c] = rows;
    lines(
        painter,
        center,
        color,
        &[
            &[(a.0, 5.0), (a.1, 5.0)],
            &[(b.0, 10.0), (b.1, 10.0)],
            &[(c.0, 15.0), (c.1, 15.0)],
        ],
    );
}

/// An arrow up to a line along the top, or down to one along the bottom.
pub(super) fn vertical_align_icon(
    painter: &egui::Painter,
    center: egui::Pos2,
    color: Color32,
    align: VerticalAlign,
) {
    let y = |y: f32| match align {
        VerticalAlign::Top => y,
        VerticalAlign::Bottom => 20.0 - y,
    };
    lines(
        painter,
        center,
        color,
        &[
            &[(3.0, y(4.0)), (17.0, y(4.0))],
            &[(10.0, y(16.0)), (10.0, y(7.0))],
            &[(6.5, y(10.5)), (10.0, y(7.0)), (13.5, y(10.5))],
        ],
    );
}

/// Two overlapping boxes, the one that's moved lightly filled: the one behind, or in front.
pub(super) fn order_icon(
    painter: &egui::Painter,
    center: egui::Pos2,
    color: Color32,
    order: LayerOrder,
) {
    let at = |v: f32| match order {
        LayerOrder::Backward => v,
        LayerOrder::Forward => 20.0 - v,
    };
    let scale = ICON / 20.0;
    let corner = |v: f32| center + egui::Vec2::splat(at(v) - 10.0) * scale;
    painter.rect(
        egui::Rect::from_two_pos(corner(3.0), corner(11.5)),
        1.2 * scale,
        color.gamma_multiply(0.2),
        egui::Stroke::new(1.6 * scale, color),
        egui::StrokeKind::Middle,
    );
    lines(
        painter,
        center,
        color,
        &[&[
            (at(11.5), at(8.5)),
            (at(17.0), at(8.5)),
            (at(17.0), at(17.0)),
            (at(8.5), at(17.0)),
            (at(8.5), at(11.5)),
        ]],
    );
}

/// A rounded box cut from corner to corner, its upper left half lightly filled.
pub(super) fn overlay_icon(painter: &egui::Painter, center: egui::Pos2, color: Color32) {
    let scale = ICON / 20.0;
    let at = |x: f32, y: f32| center + egui::vec2(x - 10.0, y - 10.0) * scale;
    let half = [
        (3.7, 16.3),
        (3.0, 14.5),
        (3.0, 5.5),
        (3.7, 3.7),
        (5.5, 3.0),
        (14.5, 3.0),
        (16.3, 3.7),
    ];
    painter.add(egui::Shape::convex_polygon(
        half.map(|(x, y)| at(x, y)).to_vec(),
        color.gamma_multiply(0.25),
        egui::Stroke::NONE,
    ));
    painter.rect_stroke(
        egui::Rect::from_two_pos(at(3.0, 3.0), at(17.0, 17.0)),
        2.5 * scale,
        egui::Stroke::new(1.6 * scale, color),
        egui::StrokeKind::Middle,
    );
    lines(painter, center, color, &[&[(3.7, 16.3), (16.3, 3.7)]]);
}

/// An arrow drawn straight, elbowed, or curved, up to the right.
pub(super) fn routing_icon(
    painter: &egui::Painter,
    center: egui::Pos2,
    color: Color32,
    routing: Routing,
) {
    let head: &[(f32, f32)] = &[(13.5, 2.0), (16.5, 4.5), (13.5, 7.0)];
    match routing {
        Routing::Straight => lines(
            painter,
            center,
            color,
            &[
                &[(3.5, 16.5), (16.0, 4.0)],
                &[(11.0, 4.0), (16.0, 4.0), (16.0, 9.0)],
            ],
        ),
        Routing::Elbow => lines(
            painter,
            center,
            color,
            &[
                &[
                    (3.5, 15.5),
                    (8.5, 15.5),
                    (9.56, 15.06),
                    (10.0, 14.0),
                    (10.0, 6.0),
                    (10.44, 4.94),
                    (11.5, 4.5),
                    (16.5, 4.5),
                ],
                head,
            ],
        ),
        Routing::Curved => {
            // The cubic curve from (3.5, 15.5) through (9.5, 15.5) and (10.5, 4.5) to (16.5, 4.5).
            let curve: Vec<(f32, f32)> = (0..=16)
                .map(|i| {
                    let t = i as f32 / 16.0;
                    let u = 1.0 - t;
                    let mix = |a: f32, b: f32, c: f32, d: f32| {
                        u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d
                    };
                    (mix(3.5, 9.5, 10.5, 16.5), mix(15.5, 15.5, 4.5, 4.5))
                })
                .collect();
            lines(painter, center, color, &[&curve, head]);
        }
    }
}
