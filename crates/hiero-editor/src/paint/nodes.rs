//! Painting each kind of node in a scene.

use egui::epaint::tessellator::path::rounded_rectangle;
use egui::epaint::{CircleShape, EllipseShape, RectShape};
use egui::{Color32, CornerRadius, Pos2, Shape, Stroke, StrokeKind, Vec2};
use hiero_core::geometry::{Point, Rect};
use hiero_core::scene::{Anchor, Marker, Node, Paint, Tone};
use hiero_core::text::font_metrics;

use super::{Ctx, fill_buffers, mesh, offset_point, stroke_buffers};
use crate::fonts::font_id;

pub(super) fn paint_node(ctx: &mut Ctx<'_>, node: &Node, parent: &Paint, offset: Point) {
    match node {
        Node::Rect { rect, rx, paint } => {
            paint_rect(ctx, *rect, *rx, &paint.over(parent), offset);
        }
        Node::Circle { center, r, paint } => {
            let paint = paint.over(parent);
            ctx.painter.add(CircleShape {
                center: ctx.xf.pos(offset_point(*center, offset)),
                radius: ctx.xf.len(*r),
                fill: ctx.fill_of(&paint),
                stroke: ctx.stroke_of(&paint).unwrap_or(Stroke::NONE),
            });
        }
        Node::Ellipse {
            center,
            rx,
            ry,
            paint,
        } => {
            let paint = paint.over(parent);
            let mut shape = EllipseShape::filled(
                ctx.xf.pos(offset_point(*center, offset)),
                Vec2::new(ctx.xf.len(*rx), ctx.xf.len(*ry)),
                ctx.fill_of(&paint),
            );
            shape.stroke = ctx.stroke_of(&paint).unwrap_or(Stroke::NONE);
            ctx.painter.add(shape);
        }
        Node::Line {
            from,
            to,
            paint,
            marker,
        } => paint_line(
            ctx,
            (*from, *to),
            &paint.over(parent),
            marker.as_ref(),
            offset,
        ),
        Node::Path { d, paint } => paint_path(ctx, d, &paint.over(parent), offset),
        Node::Text { .. } => paint_text(ctx, node, parent, offset),
        Node::Image { rect, png } => {
            if let Some(texture) = ctx.cache.texture(ctx.painter.ctx(), png) {
                paint_texture(ctx, &texture, *rect, offset);
            }
        }
        Node::Icon { rect, uri } => {
            if let Some(texture) = ctx.cache.icon(ctx.painter.ctx(), uri) {
                paint_texture(ctx, &texture, *rect, offset);
            }
        }
        Node::Group {
            translate,
            paint,
            children,
        } => {
            let inherited = paint.over(parent);
            let offset = translate.map_or(offset, |t| offset_point(t, offset));
            // A see-through group fades all it holds together.
            let before = ctx.opacity;
            #[expect(clippy::cast_possible_truncation, reason = "an opacity")]
            if let Some(opacity) = paint.opacity {
                ctx.opacity *= opacity.clamp(0.0, 1.0) as f32;
            }
            for child in children {
                paint_node(ctx, child, &inherited, offset);
            }
            ctx.opacity = before;
        }
    }
}

fn paint_rect(ctx: &mut Ctx<'_>, rect: Rect, rx: f64, paint: &Paint, offset: Point) {
    let r = ctx.xf.rect(Rect {
        x: rect.x + offset.x,
        y: rect.y + offset.y,
        ..rect
    });
    let radius = CornerRadius::same(ctx.xf.len(rx).round().clamp(0.0, 255.0) as u8);
    let fill = ctx.fill_of(paint);
    let stroke = ctx.stroke_of(paint);
    match (paint.dash, stroke) {
        (Some((dash, gap)), Some(stroke)) => {
            ctx.painter.add(RectShape::filled(r, radius, fill));
            ctx.painter.extend(Shape::dashed_line(
                &outline(r, radius),
                stroke,
                ctx.xf.len(dash),
                ctx.xf.len(gap),
            ));
        }
        _ => {
            ctx.painter.add(RectShape::new(
                r,
                radius,
                fill,
                stroke.unwrap_or(Stroke::NONE),
                StrokeKind::Middle,
            ));
        }
    }
}

/// The closed outline of `r` with round corners, clockwise, for a dashed border.
fn outline(r: egui::Rect, radius: CornerRadius) -> Vec<Pos2> {
    let mut points = Vec::new();
    rounded_rectangle(&mut points, egui::epaint::RoundedRect::new(r, radius));
    points.extend(points.first().copied());
    points
}

/// Where a line from `a` stops, with a head `size` long at `tip`: inside the head, so its end
/// doesn't poke through the tip, or, `faded`, at the head's base, as it would show through the
/// head. No further back than `a`.
fn line_end(a: Pos2, tip: Pos2, size: f32, faded: bool) -> Pos2 {
    let length = a.distance(tip);
    let under = if faded { size } else { size * 0.5 };
    tip - (tip - a).normalized() * under.min(length)
}

/// A straight line, with a head at its end when it has a `marker`.
fn paint_line(
    ctx: &mut Ctx<'_>,
    (from, to): (Point, Point),
    paint: &Paint,
    marker: Option<&Marker>,
    offset: Point,
) {
    let Some(stroke) = ctx.stroke_of(paint) else {
        return;
    };
    let a = ctx.xf.pos(offset_point(from, offset));
    let mut b = ctx.xf.pos(offset_point(to, offset));
    if let Some(marker) = marker {
        let size = ctx.xf.len(marker.size());
        let dir = (b - a).normalized();
        let tip = b;
        b = line_end(a, tip, size, ctx.opacity < 1.0);
        let base = tip - dir * size;
        let side = Vec2::new(-dir.y, dir.x) * size / 2.0;
        let marker_color = ctx.scene.marker_color.clone();
        let head = ctx.shade(&marker_color, Tone::Element);
        ctx.painter.add(Shape::convex_polygon(
            vec![tip, base + side, base - side],
            head,
            Stroke::NONE,
        ));
    }
    match paint.dash {
        Some((dash, gap)) => {
            ctx.painter.extend(Shape::dashed_line(
                &[a, b],
                stroke,
                ctx.xf.len(dash),
                ctx.xf.len(gap),
            ));
        }
        None => {
            ctx.painter.line_segment([a, b], stroke);
        }
    }
}

/// A path, tessellated once for its fill and once for each width of its line.
fn paint_path(ctx: &mut Ctx<'_>, d: &str, paint: &Paint, offset: Point) {
    let fill = ctx.fill_of(paint);
    let stroke = ctx.stroke_of(paint);
    let xf = ctx.xf;
    let entry = ctx.cache.path(d);
    if fill != Color32::TRANSPARENT {
        if entry.fill.is_none() {
            entry.fill = entry.path.as_ref().map(fill_buffers);
        }
        if let Some(buffers) = &entry.fill {
            ctx.painter
                .add(Shape::mesh(mesh(buffers, &xf, offset, fill)));
        }
    }
    if let Some(stroke) = stroke {
        let world_width = paint.stroke_width.unwrap_or(1.0) as f32;
        if let Some((dash, gap)) = paint.dash {
            let lines: Vec<Vec<Pos2>> = entry
                .polylines
                .iter()
                .map(|l| {
                    l.iter()
                        .map(|v| {
                            xf.pos(Point::new(
                                f64::from(v[0]) + offset.x,
                                f64::from(v[1]) + offset.y,
                            ))
                        })
                        .collect()
                })
                .collect();
            for line in lines {
                ctx.painter
                    .extend(Shape::dashed_line(&line, stroke, xf.len(dash), xf.len(gap)));
            }
        } else {
            let key = world_width.to_bits();
            if !entry.strokes.contains_key(&key)
                && let Some(path) = &entry.path
            {
                entry.strokes.insert(key, stroke_buffers(path, world_width));
            }
            if let Some(buffers) = entry.strokes.get(&key) {
                ctx.painter
                    .add(Shape::mesh(mesh(buffers, &xf, offset, stroke.color)));
            }
        }
    }
}

/// A line of text, unless it's being edited in place.
fn paint_text(ctx: &mut Ctx<'_>, node: &Node, parent: &Paint, offset: Point) {
    let Node::Text {
        at,
        anchor,
        size,
        weight,
        text,
        fill,
        halo,
    } = node
    else {
        return;
    };
    let placed = offset_point(*at, offset);
    if ctx.hide.iter().any(|h| h.at == placed && h.text == *text) {
        return;
    }
    let color_hex = fill
        .clone()
        .or_else(|| parent.fill.clone())
        .unwrap_or_default();
    let text_color = ctx.shade(&color_hex, Tone::Element);
    let font_size = ctx.xf.len(*size);
    if font_size < 1.0 {
        return;
    }
    let font = font_id(font_size, *weight);
    let galley = ctx.painter.layout_no_wrap(text.clone(), font, text_color);
    // Line the galley's baseline up with the scene's.
    let baseline_in_galley = galley
        .rows
        .first()
        .and_then(|row| row.glyphs.first().map(|g| row.pos.y + g.pos.y))
        .unwrap_or_else(|| font_size * font_metrics().ascent(*weight) as f32);
    let p = ctx.xf.pos(offset_point(*at, offset));
    let width = galley.size().x;
    let left = match anchor {
        Anchor::Start => p.x,
        Anchor::Middle => p.x - width / 2.0,
        Anchor::End => p.x - width,
    };
    let top_left = Pos2::new(left, p.y - baseline_in_galley);
    if let Some((color, width)) = halo {
        let w = ctx.xf.len(*width) / 2.0;
        paint_halo(ctx, text, font_id(font_size, *weight), color, top_left, w);
    }
    ctx.painter.galley(top_left, galley, text_color);
}

/// Text's halo, `w` round it, which parts it from the lines under it, in the paper's colour.
fn paint_halo(
    ctx: &mut Ctx<'_>,
    text: &str,
    font: egui::FontId,
    color: &str,
    top_left: Pos2,
    w: f32,
) {
    let color = ctx.shade(color, Tone::Paper);
    let outline = ctx.painter.layout_no_wrap(text.to_owned(), font, color);
    for (dx, dy) in [
        (-w, 0.0),
        (w, 0.0),
        (0.0, -w),
        (0.0, w),
        (-w, -w),
        (w, w),
        (-w, w),
        (w, -w),
    ] {
        let at = top_left + Vec2::new(dx, dy);
        ctx.painter.galley(at, outline.clone(), color);
    }
}

/// An image filling `rect`.
fn paint_texture(ctx: &mut Ctx<'_>, texture: &egui::TextureHandle, rect: Rect, offset: Point) {
    let r = ctx.xf.rect(Rect {
        x: rect.x + offset.x,
        y: rect.y + offset.y,
        ..rect
    });
    let whole = egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    ctx.painter
        .image(texture.id(), r, whole, ctx.tone(Color32::WHITE));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_faded_line_stops_at_its_heads_base() {
        let (a, tip) = (Pos2::new(10.0, 5.0), Pos2::new(110.0, 5.0));
        assert_eq!(line_end(a, tip, 12.0, false), Pos2::new(104.0, 5.0));
        assert_eq!(line_end(a, tip, 12.0, true), Pos2::new(98.0, 5.0));
        // A line as short as its head doesn't turn back.
        assert_eq!(line_end(a, Pos2::new(18.0, 5.0), 12.0, true), a);
    }

    #[test]
    fn a_dashed_border_follows_round_corners() {
        let r = egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(100.0, 60.0));
        let round = outline(r, CornerRadius::same(12));
        assert_eq!(round.first(), round.last());
        assert!(round.iter().all(|p| p.distance(r.left_top()) > 4.0));
        assert!(outline(r, CornerRadius::ZERO).contains(&r.left_top()));
    }
}
