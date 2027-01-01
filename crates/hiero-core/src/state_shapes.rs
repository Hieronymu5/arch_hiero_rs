//! A state diagram's start, end, fork, and join: a solid circle, a ring round a dot, and bars.
//! They're solid black, and white on the dark canvas. Shared by its scene and its exports.

use crate::draw_style::ElementView;
use crate::drawio_xml::{Style, cell, escape_xml, rect_attributes};
use crate::geometry::{Point, Rect, round2};
use crate::model::LineWeight;
use crate::scene::{Node, Paint, Tone};

/// What they're drawn in.
pub const INK: &str = "#000000";

/// How thick a fork's or join's bar is, in the middle of its area.
pub const BAR_THICKNESS: f64 = 8.0;

/// How big the dot in an end's ring is, as a share of the ring.
const DOT_SCALE: f64 = 0.55;

/// A state diagram's shapes other than its states and groups.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateShape {
    /// Where it starts: a solid circle.
    Start,
    /// Where it ends: a ring round a dot.
    End,
    /// A fork or a join: a bar, upright when `vertical`.
    Bar { vertical: bool },
}

impl StateShape {
    /// What's drawn of it, in an element's area `rect`: a bar is thinner than its area, which
    /// is also what's pressed to pick it.
    pub fn drawn_rect(self, rect: Rect) -> Rect {
        match self {
            Self::Start | Self::End => rect,
            Self::Bar { vertical: true } => {
                let width = BAR_THICKNESS.min(rect.width);
                Rect::new(
                    rect.x + (rect.width - width) / 2.0,
                    rect.y,
                    width,
                    rect.height,
                )
            }
            Self::Bar { vertical: false } => {
                let height = BAR_THICKNESS.min(rect.height);
                Rect::new(
                    rect.x,
                    rect.y + (rect.height - height) / 2.0,
                    rect.width,
                    height,
                )
            }
        }
    }

    pub const fn is_circle(self) -> bool {
        matches!(self, Self::Start | Self::End)
    }

    /// The nodes that draw it.
    pub fn draw(self, element: &ElementView<'_>, weight: LineWeight) -> Vec<Node> {
        let ink = |paint: Paint| paint.toned(Tone::Inverse);
        let rect = self.drawn_rect(element.rect);
        let (center, r) = circle(rect);
        let center = Point::new(round2(center.x), round2(center.y));
        match self {
            Self::Start => vec![Node::Circle {
                center,
                r: round2(r),
                paint: ink(Paint::fill(INK)),
            }],
            Self::End => vec![
                Node::Circle {
                    center,
                    r: round2((r - weight.width() / 2.0).max(1.0)),
                    paint: ink(Paint::fill_stroke("none", INK, weight.width())),
                },
                Node::Circle {
                    center,
                    r: round2(r * DOT_SCALE),
                    paint: ink(Paint::fill(INK)),
                },
            ],
            Self::Bar { .. } => vec![Node::rect(
                rect,
                round2(rect.width.min(rect.height) / 2.0),
                ink(Paint::fill(INK)),
            )],
        }
    }

    /// Its draw.io cells, at `(left, top)` in `parent`.
    pub(crate) fn drawio_cells(
        self,
        element: &ElementView<'_>,
        (left, top): (f64, f64),
        parent: &str,
        weight: LineWeight,
    ) -> Vec<String> {
        let id = element.id.as_str();
        let area = Rect::new(left, top, element.rect.width, element.rect.height);
        let ellipse = |fill: &str| {
            Style::new()
                .set("shape", "ellipse")
                .set("perimeter", "ellipsePerimeter")
                .set("aspect", "fixed")
                .set("html", 1)
                .set("fillColor", fill)
        };
        let outer = |style: Style| {
            cell(
                id,
                "",
                &style.build(),
                parent,
                &rect_attributes(self.drawn_rect(area)),
            )
        };
        match self {
            Self::Start => vec![outer(
                ellipse(INK)
                    .set("strokeColor", INK)
                    .num("strokeWidth", weight.width()),
            )],
            Self::End => {
                let size = area.width.min(area.height);
                let dot = (size * DOT_SCALE).round();
                let inset = ((size - dot) / 2.0).round();
                vec![
                    outer(
                        ellipse("none")
                            .set("strokeColor", INK)
                            .num("strokeWidth", weight.width()),
                    ),
                    cell(
                        &format!("{id}-dot"),
                        "",
                        &ellipse(INK)
                            .set("strokeColor", "none")
                            .set("pointerEvents", 0)
                            .build(),
                        &escape_xml(id),
                        &rect_attributes(Rect::new(inset, inset, dot, dot)),
                    ),
                ]
            }
            Self::Bar { .. } => vec![outer(
                Style::new()
                    .set("rounded", 1)
                    .set("arcSize", 50)
                    .set("html", 1)
                    .set("fillColor", INK)
                    .set("strokeColor", INK),
            )],
        }
    }
}

/// The circle in the middle of `rect`.
fn circle(rect: Rect) -> (Point, f64) {
    (rect.center(), rect.width.min(rect.height) / 2.0)
}

/// Where the line from the middle of the circle in `rect` to `toward` leaves it, or `point`
/// when `toward` is its middle.
pub fn circle_edge(rect: Rect, point: Point, toward: Point) -> Point {
    let (center, r) = circle(rect);
    let (dx, dy) = (toward.x - center.x, toward.y - center.y);
    let length = dx.hypot(dy);
    if length < 0.5 || r <= 0.0 {
        return point;
    }
    Point::new(
        round2(center.x + dx / length * r),
        round2(center.y + dy / length * r),
    )
}
