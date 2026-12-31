//! Generic arrow end markers, line previews for dropdowns/toolbars, and end-text placement
//! (such as ArchiMate multiplicities and entity-relationship dots).

use std::borrow::Cow;

use crate::crows_foot::Cardinality;
use crate::draw_style::BACKGROUND;
use crate::geometry::{Point, fmt_num, round2};
use crate::scene::{Anchor, Node, Paint};

fn n(v: f64) -> String {
    fmt_num(round2(v))
}

/// `value` to two decimal places, as a radius is written.
fn hundredths(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

/// A relationship's line and ends drawn small, 44 by 14, as dropdowns show each kind of
/// relationship: its line from end to end, dashed or dotted, and each end's shape, filled with
/// the line's colour or with nothing.
///
/// It can be drawn shorter than [`LinePreview::WIDTH`], such as in a toolbar: its line is
/// shortened, its end's shape moved in with it, and the shapes keep their size.
#[derive(Debug, Clone, PartialEq)]
pub struct LinePreview {
    /// Where its line starts and stops, drawn [`LinePreview::WIDTH`] long.
    pub span: (f64, f64),
    pub dash: Option<(f64, f64)>,
    /// The shapes at its start, then at its end, each filled or not.
    pub marks: Vec<(Cow<'static, str>, bool)>,
    /// How many of `marks` are at its start.
    pub start_marks: usize,
}

impl LinePreview {
    /// Its size.
    pub const WIDTH: f64 = 44.0;
    pub const HEIGHT: f64 = 14.0;

    /// The relationship with the line `dash` (unset for solid) and the shapes `start` and
    /// `end` at its ends, as the prototype's `archimateRelationPreview`.
    pub fn new(
        dash: Option<(f64, f64)>,
        start: Option<RelationEnd>,
        end: Option<RelationEnd>,
    ) -> Self {
        let mut marks: Vec<(Cow<'static, str>, bool)> = Vec::new();
        let feet = |cardinality: Cardinality, start: bool| {
            let (paths, free) = cardinality.preview(start);
            (paths.into_iter().map(|d| (d, false)), free)
        };
        let mut x1 = 2.0;
        let mut x2 = 42.0;
        match start {
            Some(RelationEnd::DiamondOpen | RelationEnd::DiamondFilled) => {
                marks.push((
                    "M1.5 7 L6.75 3.5 L12 7 L6.75 10.5 Z".into(),
                    start == Some(RelationEnd::DiamondFilled),
                ));
                x1 = 12.0;
            }
            Some(RelationEnd::Dot) => {
                marks.push((
                    "M1.9 7 A2.6 2.6 0 1 0 7.1 7 A2.6 2.6 0 1 0 1.9 7 Z".into(),
                    true,
                ));
                x1 = 7.0;
            }
            Some(RelationEnd::OpenArrow) => {
                marks.push(("M9 3.2 L2.5 7 L9 10.8".into(), false));
                x1 = 3.0;
            }
            Some(RelationEnd::CrowsFoot(cardinality)) => {
                let (feet, free) = feet(cardinality, true);
                marks.extend(feet);
                x1 = free;
            }
            _ => {}
        }
        let start_marks = marks.len();
        match end {
            Some(RelationEnd::TriangleFilled) => {
                marks.push(("M33.5 3.2 L42.5 7 L33.5 10.8 Z".into(), true));
                x2 = 33.5;
            }
            Some(RelationEnd::TriangleOpen) => {
                marks.push(("M33 2.8 L42.5 7 L33 11.2 Z".into(), false));
                x2 = 33.0;
            }
            Some(RelationEnd::OpenArrow) => {
                marks.push(("M35 3.2 L42 7 L35 10.8".into(), false));
                x2 = 41.5;
            }
            Some(RelationEnd::HalfArrow) => marks.push(("M35 3.2 L42 7".into(), false)),
            Some(RelationEnd::CrowsFoot(cardinality)) => {
                let (feet, free) = feet(cardinality, false);
                marks.extend(feet);
                x2 = free;
            }
            _ => {}
        }
        Self {
            span: (x1, x2),
            dash,
            marks,
            start_marks,
        }
    }

    /// Its line, drawn `length` long.
    pub fn line(&self, length: f64) -> String {
        let (x1, x2) = self.span;
        let x2 = x1.max(x2 + length - Self::WIDTH);
        format!("M{} 7 H{}", fmt_num(x1), fmt_num(x2))
    }

    /// It drawn `length` long, in `color`, its lines `width` wide, from its top-left corner.
    pub fn nodes(&self, color: &str, width: f64, length: f64) -> Vec<Node> {
        let mut nodes = vec![Node::path(
            self.line(length),
            Paint {
                fill: Some("none".into()),
                dash: self.dash,
                ..Paint::stroke(color.to_owned(), width)
            },
        )];
        let mark = |(d, solid): &(Cow<'static, str>, bool)| {
            Node::path(
                d.as_ref(),
                Paint::fill_stroke(
                    if *solid {
                        color.to_owned()
                    } else {
                        "none".into()
                    },
                    color.to_owned(),
                    width,
                ),
            )
        };
        let (start, end) = self.marks.split_at(self.start_marks);
        nodes.extend(start.iter().map(mark));
        if !end.is_empty() {
            // The end's shape moved in with the line's end.
            nodes.push(Node::Group {
                translate: Some(Point::new(length - Self::WIDTH, 0.0)),
                paint: Paint::default(),
                children: end.iter().map(mark).collect(),
            });
        }
        nodes
    }
}

/// Where text beside one end of a line goes, such as a multiplicity, and how it's anchored:
/// 20 px along from the end (or a third of a short first piece), below a level piece and
/// centred, or right of an upright one, as ArchiMate 4's Example 5-16 has it. `start` picks
/// the line's start, else its end.
pub fn end_text_at(polyline: &[Point], start: bool) -> Option<(Point, Anchor)> {
    let [first, second, ..] = polyline else {
        return None;
    };
    let (p, q) = if start {
        (*first, *second)
    } else {
        let n = polyline.len();
        (polyline[n - 1], polyline[n - 2])
    };
    let (dx, dy) = (q.x - p.x, q.y - p.y);
    let length = dx.hypot(dy);
    if length < 1e-3 {
        return Some((
            Point::new(round2(p.x + 8.0), round2(p.y + 14.0)),
            Anchor::Start,
        ));
    }
    let (ux, uy) = (dx / length, dy / length);
    let along = 20f64.min(length * 0.35);
    let (mx, my) = (p.x + ux * along, p.y + uy * along);
    Some(if ux.abs() >= uy.abs() {
        (Point::new(round2(mx), round2(my + 16.0)), Anchor::Middle)
    } else {
        (
            Point::new(round2(mx + 10.0), round2(my + 4.0)),
            Anchor::Start,
        )
    })
}

/// What a relationship's line has at one end, as ArchiMate 4 and entity relationships draw it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelationEnd {
    /// A composition's whole.
    DiamondFilled,
    /// An aggregation's whole.
    DiamondOpen,
    /// An assignment's start.
    Dot,
    /// Triggering, flow, and assignment heads.
    TriangleFilled,
    /// Realization and specialization heads.
    TriangleOpen,
    /// Serving, access, and influence heads.
    OpenArrow,
    /// A directed association's head.
    HalfArrow,
    /// The "many" end of a conceptual relationship between two entities: a solid dot, larger
    /// than an assignment's, centred on the line's end, on its element's border.
    ManyDot,
    /// How many rows an entity relationship diagram's relationship joins there.
    CrowsFoot(Cardinality),
}

impl RelationEnd {
    /// draw.io's arrow for it, and whether it's filled.
    pub const fn drawio(self) -> (&'static str, bool) {
        match self {
            Self::DiamondFilled => ("diamondThin", true),
            Self::DiamondOpen => ("diamondThin", false),
            Self::Dot | Self::ManyDot => ("oval", true),
            Self::TriangleFilled => ("block", true),
            Self::TriangleOpen => ("block", false),
            Self::OpenArrow => ("open", false),
            Self::HalfArrow => ("openAsync", false),
            Self::CrowsFoot(cardinality) => (cardinality.drawio(), false),
        }
    }

    /// draw.io's size for it, where it's drawn larger than draw.io's own: realization's and
    /// specialization's open triangles, serving's open arrowhead, an entity's dot, and a crow's
    /// foot.
    pub const fn drawio_size(self) -> Option<u8> {
        match self {
            Self::TriangleOpen => Some(12),
            Self::OpenArrow | Self::ManyDot => Some(10),
            Self::CrowsFoot(_) => Some(8),
            _ => None,
        }
    }

    /// The end's shape at `tip`, pointing along `dir` (a unit vector pointing out of the line),
    /// in `color` over `background`.
    pub fn nodes(self, tip: Point, dir: Point, color: &str, background: &str) -> Vec<Node> {
        // As the prototype's SVG markers: a box `scale` px a unit, its reference point at the
        // tip, x pointing out of the line.
        let (scale, refer) = match self {
            Self::DiamondFilled | Self::DiamondOpen => (1.0, (14.0, 5.0)),
            Self::Dot => (0.8, (8.0, 5.0)),
            Self::TriangleFilled => (1.1, (10.0, 5.0)),
            // Larger, to read at a glance.
            Self::TriangleOpen => (17.0 / 18.0, (16.5, 9.0)),
            Self::OpenArrow => (1.0, (13.5, 7.5)),
            Self::HalfArrow => (1.1, (9.0, 5.0)),
            // The prototype's entity marker: 12 px for its 12 unit box, centred on the tip.
            Self::ManyDot => (1.0, (6.0, 6.0)),
            Self::CrowsFoot(cardinality) => {
                return cardinality.nodes(tip, dir, color, background);
            }
        };
        let at = |x: f64, y: f64| {
            let (a, b) = ((x - refer.0) * scale, (y - refer.1) * scale);
            Point::new(tip.x + dir.x * a - dir.y * b, tip.y + dir.y * a + dir.x * b)
        };
        let path = |points: &[(f64, f64)], close: bool| {
            let mut d = String::new();
            for (i, &(x, y)) in points.iter().enumerate() {
                let p = at(x, y);
                d.push_str(&format!(
                    "{}{} {} ",
                    if i == 0 { 'M' } else { 'L' },
                    n(p.x),
                    n(p.y)
                ));
            }
            if close {
                d.push('Z');
            }
            d.trim_end().to_owned()
        };
        let stroke = |width: f64| Paint::stroke(color.to_owned(), width * scale);
        match self {
            Self::DiamondFilled => vec![Node::path(
                path(&[(0.0, 5.0), (7.0, 1.0), (14.0, 5.0), (7.0, 9.0)], true),
                Paint::fill_stroke(color.to_owned(), color.to_owned(), 1.0),
            )],
            Self::DiamondOpen => vec![Node::path(
                path(&[(1.0, 5.0), (7.0, 1.2), (13.0, 5.0), (7.0, 8.8)], true),
                Paint::fill_stroke(background.to_owned(), color.to_owned(), 1.4),
            )],
            Self::Dot => vec![Node::Circle {
                center: at(5.0, 5.0),
                r: hundredths(3.0 * scale),
                paint: Paint::fill(color.to_owned()),
            }],
            Self::TriangleFilled => vec![Node::path(
                path(&[(0.0, 1.0), (10.0, 5.0), (0.0, 9.0)], true),
                Paint::fill(color.to_owned()),
            )],
            Self::TriangleOpen => vec![Node::path(
                path(&[(1.5, 2.0), (16.0, 9.0), (1.5, 16.0)], true),
                Paint::fill_stroke(background.to_owned(), color.to_owned(), 1.6),
            )],
            Self::OpenArrow => vec![Node::path(
                path(&[(1.5, 2.0), (13.0, 7.5), (1.5, 13.0)], false),
                Paint {
                    fill: Some("none".into()),
                    ..stroke(1.6)
                },
            )],
            Self::HalfArrow => vec![Node::path(
                path(&[(1.0, 1.5), (9.0, 5.0)], false),
                Paint {
                    fill: Some("none".into()),
                    ..stroke(1.5)
                },
            )],
            Self::ManyDot => vec![Node::Circle {
                center: at(6.0, 6.0),
                r: hundredths(5.0 * scale),
                paint: Paint::fill(color.to_owned()),
            }],
            // Drawn above.
            Self::CrowsFoot(_) => Vec::new(),
        }
    }
}

/// A relationship's end shapes over the page's background.
pub fn end_nodes(end: RelationEnd, tip: Point, toward: Point, color: &str) -> Vec<Node> {
    let (dx, dy) = (tip.x - toward.x, tip.y - toward.y);
    let length = dx.hypot(dy);
    if length < 1e-6 {
        return Vec::new();
    }
    end.nodes(tip, Point::new(dx / length, dy / length), color, BACKGROUND)
}
