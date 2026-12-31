//! Drawing arrows, their heads, jumps, tags, connector boxes, and wrapped labels.

use std::borrow::Cow;

use crate::arrow_jumps;
use crate::arrow_labels::{
    Align, CONNECTOR_BOX_FONT_SIZE, LabelPlacement, Vertical, box_text_position,
    connector_text_position, label_text_position, payload_icon_paths, payload_icon_placement,
    return_arrow_placement,
};
use crate::arrow_path::{ArrowGeometry, LinePieces, straight_line};
use crate::arrow_style::end_nodes;
use crate::color::readable_text;
use crate::geometry::{Point, Rect, round2};
use crate::model::LineWeight;
use crate::scene::{Anchor, Marker, Node, Paint};
use crate::text::{MeasureText, TextStyle, Weight, wrap_text};

use super::types::{
    ANNOTATION_DASH, ARROW_LABEL_SIZE, ASYNC_DASH, ArrowLook, ArrowTag, ArrowText, BACKGROUND,
    DiagramColors, LabelPart, LookElement, Shape, text_box,
};

impl ArrowLook {
    /// The boxes of its labels that can be moved along it, by which they are: its text,
    /// caption, or tag, and its transformation box.
    pub fn label_rects(&self, measure: &dyn MeasureText) -> Vec<(LabelPart, Rect)> {
        let mut rects: Vec<(LabelPart, Rect)> = self
            .text_rects(measure)
            .into_iter()
            .filter_map(|(text, rect)| match text {
                ArrowText::Label | ArrowText::Description => Some((LabelPart::Label, rect)),
                ArrowText::Transformation => Some((LabelPart::Transformation, rect)),
                ArrowText::Connector => None,
            })
            .collect();
        rects.extend(self.tag.iter().map(|t| (LabelPart::Label, t.rect)));
        rects
    }

    /// Where the arrow's texts are drawn, each with the text it shows, so double-clicking one
    /// can type it in place.
    pub fn text_rects(&self, measure: &dyn MeasureText) -> Vec<(ArrowText, Rect)> {
        let mut rects = Vec::new();
        if let Some(label) = self.label.as_ref().filter(|l| !l.is_empty()) {
            let (x, align, lines) = label_text_lines(
                self.label_place(),
                ARROW_LABEL_SIZE,
                arrow_label_lines(label, measure),
            );
            let anchor = anchor_of(align);
            let boxes: Vec<Rect> = lines
                .iter()
                .map(|(line, y)| {
                    let width = measure.width(line, ARROW_LABEL_SIZE, Weight::Regular);
                    text_box(Point::new(x, *y), width, ARROW_LABEL_SIZE, anchor)
                })
                .collect();
            if let Some(first) = boxes.first() {
                let union = boxes.iter().fold(*first, |u, b| {
                    let (left, top) = (u.x.min(b.x), u.y.min(b.y));
                    let right = u.right().max(b.right());
                    let bottom = u.bottom().max(b.bottom());
                    Rect::new(left, top, right - left, bottom - top)
                });
                rects.push((ArrowText::Label, union));
            }
        }
        if let Some((_, rect)) = &self.connector {
            rects.push((ArrowText::Connector, *rect));
        }
        if let Some((_, rect)) = &self.transformation {
            rects.push((ArrowText::Transformation, *rect));
        }
        if let Some(caption) = &self.caption {
            rects.push((
                ArrowText::Description,
                caption.rect(self.caption_at(), measure),
            ));
        }
        rects
    }
}

/// A box of text with its label centred, as an arrow's tag, with corners of `radius` and its
/// border as thick as `weight`.
fn tag_nodes(tag: &ArrowTag, radius: f64, weight: LineWeight) -> [Node; 2] {
    let paint = match &tag.border {
        Some(border) => Paint::fill_stroke(
            tag.fill.clone(),
            border.clone(),
            tag.border_width.unwrap_or(weight.width()),
        ),
        None => Paint::fill(tag.fill.clone()),
    };
    [
        Node::rect(tag.rect, radius, paint),
        Node::Text {
            at: box_text_position(&tag.rect, tag.font_size.unwrap_or(CONNECTOR_BOX_FONT_SIZE)),
            anchor: Anchor::Middle,
            size: tag.font_size.unwrap_or(CONNECTOR_BOX_FONT_SIZE),
            weight: tag.font_weight.unwrap_or(Weight::SemiBold),
            text: tag.label.clone(),
            fill: Some(tag.text_color.clone()),
            halo: None,
        },
    ]
}

/// An elbowed or curved line, or one bent through corners: a path, with straight pieces at
/// its ends carrying its heads, a head at its end when `head`, and at its start too with
/// `both`.
pub fn routed_line(
    geometry: &ArrowGeometry,
    paint: &Paint,
    head: Option<Marker>,
    both: bool,
) -> Vec<Node> {
    let size = head.map_or(0.0, Marker::size);
    line_pieces(geometry.pieces(size, both), paint, head)
}

/// A line split as [`ArrowGeometry::pieces`] splits it, drawn: its path, then its heads.
fn line_pieces(pieces: LinePieces, paint: &Paint, head: Option<Marker>) -> Vec<Node> {
    let mut nodes = Vec::new();
    if !pieces.path.is_empty() {
        nodes.push(Node::path(
            pieces.path,
            Paint {
                fill: Some("none".into()),
                ..paint.clone()
            },
        ));
    }
    for (from, to) in [pieces.end_head, pieces.start_head].into_iter().flatten() {
        nodes.push(Node::Line {
            from: Point::new(round2(from.x), round2(from.y)),
            to: Point::new(round2(to.x), round2(to.y)),
            paint: paint.clone(),
            marker: head,
        });
    }
    nodes
}

/// The arrows' lines, return arrows, figure badges, boxes, tags, and text. The borders of the
/// boxes, tags, and badges are as thick as `weight`; the lines keep their width.
pub fn draw_arrows(
    elements: &[LookElement],
    arrows: &[ArrowLook],
    measure: &dyn MeasureText,
    colors: &DiagramColors,
    weight: LineWeight,
) -> Vec<Node> {
    let mut nodes: Vec<Node> = Vec::new();
    // Where lines cross, one jumps over the other. A plain line is taken as straight.
    let lines: Vec<Cow<ArrowGeometry>> = arrows
        .iter()
        .map(|a| match &a.geometry {
            Some(g) => Cow::Borrowed(g),
            None => Cow::Owned(straight_line(a.from, a.to)),
        })
        .collect();
    let geometries: Vec<&ArrowGeometry> = lines.iter().map(AsRef::as_ref).collect();
    let jumps = arrow_jumps::crossings(&geometries, |i, j| {
        match (&arrows[i].join, &arrows[j].join) {
            (Some(a), Some(b)) => a.bridges(b),
            _ => true,
        }
    });
    for ((a, geometry_line), jumps) in arrows.iter().zip(&geometries).zip(&jumps) {
        let dash = if a.annotation {
            Some(ANNOTATION_DASH)
        } else if a.dotted {
            Some(ASYNC_DASH)
        } else {
            a.dashed.then_some((8.0, 4.0))
        };
        let paint = Paint::stroke(colors.lines.clone(), a.stroke_width.unwrap_or(2.0)).dashed(dash);
        let head = (!a.annotation && a.ends.is_none()).then_some(if a.stroke_width.is_some() {
            Marker::SmallArrowhead
        } else {
            Marker::Arrowhead
        });
        let line = |from: Point, to: Point| Node::Line {
            from: Point::new(round2(from.x), round2(from.y)),
            to: Point::new(round2(to.x), round2(to.y)),
            paint: paint.clone(),
            marker: head,
        };
        let size = head.map_or(0.0, Marker::size);
        if let Some(pieces) = arrow_jumps::jumped_pieces(geometry_line, jumps, size, a.two_heads) {
            nodes.extend(line_pieces(pieces, &paint, head));
        } else if let Some(geometry) = &a.geometry {
            nodes.extend(routed_line(geometry, &paint, head, a.two_heads));
        } else if a.two_heads {
            // Two halves from the middle, each with its head.
            let middle = Point::new(
                f64::midpoint(a.from.x, a.to.x),
                f64::midpoint(a.from.y, a.to.y),
            );
            nodes.push(line(middle, a.to));
            nodes.push(line(middle, a.from));
        } else {
            nodes.push(line(a.from, a.to));
        }
        // Shapes of its own at its ends, pointing out along the line where it ends.
        if let Some((start, end)) = a.ends {
            let points = &geometry_line.polyline;
            if let (Some(end), [.., toward, _]) = (end, points.as_slice()) {
                nodes.extend(end_nodes(end, a.to, *toward, &colors.lines));
            }
            if let (Some(start), [_, toward, ..]) = (start, points.as_slice()) {
                nodes.extend(end_nodes(start, a.from, *toward, &colors.lines));
            }
        }
    }
    for a in arrows.iter().filter(|a| a.bidirectional) {
        if let Some((from, to)) = return_arrow_placement(a.from, a.start_toward()) {
            nodes.push(Node::Line {
                from,
                to,
                paint: Paint::stroke(colors.lines.clone(), 1.5),
                marker: Some(Marker::ReturnArrowhead),
            });
        }
    }
    // Icons of what arrows carry, such as an e-mail's envelope, opposite their text.
    for a in arrows {
        if let Some(rect) =
            payload_icon_placement(a.from, a.start_toward(), a.payload, a.bidirectional)
        {
            let (outline, details) = payload_icon_paths(a.payload, rect);
            nodes.push(Node::Path {
                d: outline,
                paint: Paint::fill_stroke(BACKGROUND, colors.lines.clone(), 1.25),
            });
            // Stroked only: SVG fills a path with no fill in black.
            nodes.push(Node::Path {
                d: details,
                paint: Paint::fill_stroke("none", colors.lines.clone(), 1.25),
            });
        }
    }
    // Over the arrows, so they don't move to make room.
    for e in elements {
        if let (Some(badge), Shape::Physical(_)) = (&e.look.figure_badge, e.look.shape) {
            nodes.extend(tag_nodes(badge, badge.rect.height / 2.0, weight));
        }
    }
    let connector_text = readable_text(&colors.connectors);
    for (label, rect) in arrows
        .iter()
        .flat_map(|a| [a.connector.as_ref(), a.transformation.as_ref()])
        .flatten()
    {
        let text = connector_text_position(rect);
        nodes.push(Node::rect(
            *rect,
            3.0,
            Paint::fill_stroke(
                colors.connectors.clone(),
                colors.borders.clone(),
                weight.width(),
            ),
        ));
        nodes.push(Node::Text {
            at: text,
            anchor: Anchor::Middle,
            size: CONNECTOR_BOX_FONT_SIZE,
            weight: Weight::SemiBold,
            text: label.clone(),
            fill: Some(connector_text.into()),
            halo: None,
        });
    }
    for tag in arrows.iter().filter_map(|a| a.tag.as_ref()) {
        nodes.extend(tag_nodes(tag, 3.0, weight));
    }
    for a in arrows {
        let ends = [(&a.end_texts.0, true), (&a.end_texts.1, false)];
        for (text, start) in ends {
            let Some(text) = text.as_ref().filter(|t| !t.is_empty()) else {
                continue;
            };
            let polyline = a
                .geometry
                .as_ref()
                .map_or_else(|| vec![a.from, a.to], |g| g.polyline.clone());
            if let Some((at, anchor)) = crate::arrow_style::end_text_at(&polyline, start) {
                nodes.push(Node::Text {
                    at,
                    anchor,
                    size: ARROW_LABEL_SIZE,
                    weight: Weight::Regular,
                    text: text.clone(),
                    fill: None,
                    halo: Some((BACKGROUND.into(), 3.0)),
                });
            }
        }
        if let Some(caption) = &a.caption {
            nodes.extend(caption.nodes(a.caption_at(), BACKGROUND, measure));
        }
        let Some(label) = a.label.as_ref().filter(|l| !l.is_empty()) else {
            continue;
        };
        let (x, align, lines) = label_text_lines(
            a.label_place(),
            ARROW_LABEL_SIZE,
            arrow_label_lines(label, measure),
        );
        for (text, y) in lines {
            nodes.push(Node::Text {
                at: Point::new(round2(x), round2(y)),
                anchor: anchor_of(align),
                size: ARROW_LABEL_SIZE,
                weight: Weight::Regular,
                text,
                fill: None,
                halo: Some((BACKGROUND.into(), 3.0)),
            });
        }
    }
    nodes
}

/// How text aligned `align` to its anchor is written from it.
pub(super) const fn anchor_of(align: Align) -> Anchor {
    match align {
        Align::Start => Anchor::Start,
        Align::Middle => Anchor::Middle,
        Align::End => Anchor::End,
    }
}

/// How wide an arrow's text runs before it wraps onto another line, and its lines' spacing.
pub const ARROW_LABEL_WRAP_WIDTH: f64 = 160.0;
pub const ARROW_LABEL_LINE_HEIGHT: f64 = 16.0;

/// An arrow's text, wrapped onto lines no wider than [`ARROW_LABEL_WRAP_WIDTH`], and at each
/// line break in it.
pub fn arrow_label_lines(label: &str, measure: &dyn MeasureText) -> Vec<String> {
    let style = TextStyle::new(
        ARROW_LABEL_SIZE,
        Weight::Regular,
        ARROW_LABEL_LINE_HEIGHT,
        usize::MAX,
    );
    wrap_text(label, ARROW_LABEL_WRAP_WIDTH, style, measure)
}

/// Where an arrow's text, wrapped into `lines`, is drawn at `placement`: its x, its alignment,
/// and each line with its baseline. The line nearest the arrow is where text of one line would
/// be, and the rest run away from the arrow: down from text hanging below its anchor, up from
/// text sitting above it.
pub fn label_text_lines(
    placement: LabelPlacement,
    font_size: f64,
    lines: Vec<String>,
) -> (f64, Align, Vec<(String, f64)>) {
    let (at, align) = label_text_position(placement, font_size);
    let count = lines.len().saturating_sub(1) as f64;
    let first = match placement.vertical {
        Vertical::Top => at.y,
        Vertical::Bottom => at.y - count * ARROW_LABEL_LINE_HEIGHT,
    };
    let lines = lines
        .into_iter()
        .enumerate()
        .map(|(i, text)| (text, first + i as f64 * ARROW_LABEL_LINE_HEIGHT))
        .collect();
    (at.x, align, lines)
}
