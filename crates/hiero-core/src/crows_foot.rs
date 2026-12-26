//! Crow's feet: how many of a table's rows a relationship can join at one end of its line, as
//! an entity relationship diagram draws it. A port of the prototype's `utils/erd/crows-foot.ts`.

use std::borrow::Cow;

use serde::{Deserialize, Serialize};

use crate::geometry::{Point, fmt_num, round2};
use crate::scene::{Node, Paint};

/// How many rows a relationship can join at one end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Cardinality {
    ZeroOrOne,
    Many,
    One,
    OneOnly,
    ZeroOrMany,
    OneOrMany,
}

/// How far from the table the prongs meet.
const FORK: f64 = 11.0;
const CIRCLE_RADIUS: f64 = 4.5;
/// How far the foot reaches either side of its line, and in a preview.
const HALF: f64 = 7.0;
const PREVIEW_HALF: f64 = 5.5;
const STROKE: f64 = 1.5;

/// A crow's foot: its points are a distance from the table along the line, and one across it.
struct Foot {
    /// Prongs, bars, and the end of the relationship's line itself.
    lines: Vec<Vec<(f64, f64)>>,
    /// Where the circle for "zero" is centred. It hides the line behind it.
    circle: Option<f64>,
    /// How far from the table the relationship's line starts to be free of the foot.
    reach: f64,
}

impl Cardinality {
    /// Every cardinality, in the order offered.
    pub const ALL: [Self; 6] = [
        Self::ZeroOrOne,
        Self::Many,
        Self::One,
        Self::OneOnly,
        Self::ZeroOrMany,
        Self::OneOrMany,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::ZeroOrOne => "Zero or one",
            Self::Many => "Many",
            Self::One => "One",
            Self::OneOnly => "One (and only one)",
            Self::ZeroOrMany => "Zero or many",
            Self::OneOrMany => "One or many",
        }
    }

    /// draw.io's own arrowhead for it.
    pub const fn drawio(self) -> &'static str {
        match self {
            Self::ZeroOrOne => "ERzeroToOne",
            Self::Many => "ERmany",
            Self::One => "ERone",
            Self::OneOnly => "ERmandOne",
            Self::ZeroOrMany => "ERzeroToMany",
            Self::OneOrMany => "ERoneToMany",
        }
    }

    fn foot(self, half: f64) -> Foot {
        let bar = |at: f64| vec![(at, -half), (at, half)];
        let line = |to: f64| vec![(0.0, 0.0), (to, 0.0)];
        let fork = || vec![vec![(0.0, -half), (FORK, 0.0), (0.0, half)], line(FORK)];
        let foot = |lines, reach| Foot {
            lines,
            circle: None,
            reach,
        };
        match self {
            Self::Many => foot(fork(), FORK),
            Self::One => foot(vec![bar(8.0), line(8.0)], 8.0),
            Self::OneOnly => foot(vec![bar(7.0), bar(12.0), line(12.0)], 12.0),
            Self::OneOrMany => {
                let mut lines = fork();
                lines.push(bar(FORK));
                foot(lines, FORK)
            }
            Self::ZeroOrMany => {
                let at = FORK + CIRCLE_RADIUS;
                Foot {
                    lines: fork(),
                    circle: Some(at),
                    reach: at + CIRCLE_RADIUS,
                }
            }
            Self::ZeroOrOne => {
                // The bar shows above and below the circle.
                let at = 9.0;
                Foot {
                    lines: vec![
                        vec![(at, -half), (at, -CIRCLE_RADIUS)],
                        vec![(at, CIRCLE_RADIUS), (at, half)],
                        line(at - CIRCLE_RADIUS),
                    ],
                    circle: Some(at),
                    reach: at + CIRCLE_RADIUS,
                }
            }
        }
    }

    /// The foot at `tip`, on the table's border, with the line coming in along `dir` (a unit
    /// vector pointing out of the line), in `color` over `background`.
    pub fn nodes(self, tip: Point, dir: Point, color: &str, background: &str) -> Vec<Node> {
        let foot = self.foot(HALF);
        let at = |(along, across): (f64, f64)| {
            Point::new(
                round2(tip.x - dir.x * along - dir.y * across),
                round2(tip.y - dir.y * along + dir.x * across),
            )
        };
        let mut nodes = vec![Node::path(
            path(&foot.lines, at),
            Paint::fill_stroke("none", color, STROKE),
        )];
        nodes.extend(foot.circle.map(|along| Node::Circle {
            center: at((along, 0.0)),
            r: CIRCLE_RADIUS,
            paint: Paint::fill_stroke(background, color, STROKE),
        }));
        nodes
    }

    /// The foot in a [`LinePreview`](crate::arrow_style::LinePreview), 44 by 14, at the line's
    /// start or its end: its paths, and where the line is free of it.
    pub(crate) fn preview(self, start: bool) -> (Vec<Cow<'static, str>>, f64) {
        let foot = self.foot(PREVIEW_HALF);
        let x = |along: f64| if start { 2.0 + along } else { 42.0 - along };
        let at = |(along, across): (f64, f64)| Point::new(x(along), 7.0 + across);
        let mut paths = vec![Cow::Owned(path(&foot.lines, at))];
        paths.extend(foot.circle.map(|along| {
            let (left, right) = (x(along) - CIRCLE_RADIUS, x(along) + CIRCLE_RADIUS);
            let arc = format!("A{CIRCLE_RADIUS} {CIRCLE_RADIUS} 0 1 0");
            Cow::Owned(format!("M{left} 7 {arc} {right} 7 {arc} {left} 7 Z"))
        }));
        (paths, x(foot.reach))
    }
}

/// `lines` as one SVG path, each point placed by `at`.
fn path(lines: &[Vec<(f64, f64)>], at: impl Fn((f64, f64)) -> Point) -> String {
    let points: Vec<String> = lines
        .iter()
        .flat_map(|line| {
            line.iter().enumerate().map(|(i, &p)| {
                let p = at(p);
                let command = if i == 0 { 'M' } else { 'L' };
                format!("{command}{} {}", fmt_num(p.x), fmt_num(p.y))
            })
        })
        .collect();
    points.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_foot_meets_its_table_whichever_way_the_line_runs() {
        let paths = |dir: Point| {
            let nodes = Cardinality::Many.nodes(Point::new(100.0, 50.0), dir, "#000", "#fff");
            let [Node::Path { d, .. }] = nodes.as_slice() else {
                panic!("one path: {nodes:?}");
            };
            d.clone()
        };
        assert_eq!(
            paths(Point::new(1.0, 0.0)),
            "M100 43 L89 50 L100 57 M100 50 L89 50"
        );
        assert_eq!(
            paths(Point::new(0.0, 1.0)),
            "M107 50 L100 39 L93 50 M100 50 L100 39"
        );
    }

    #[test]
    fn only_zero_has_a_circle() {
        for cardinality in Cardinality::ALL {
            let nodes = cardinality.nodes(Point::default(), Point::new(1.0, 0.0), "#000", "#fff");
            let zero = cardinality.label().starts_with("Zero");
            assert_eq!(nodes.len(), if zero { 2 } else { 1 }, "{cardinality:?}");
            let (paths, free) = cardinality.preview(true);
            assert_eq!(paths.len(), nodes.len());
            let (_, end) = cardinality.preview(false);
            assert!((free + end - 44.0).abs() < 1e-9);
        }
    }

    #[test]
    fn cardinalities_are_stored_as_the_prototype_names_them() {
        let names: Vec<String> = Cardinality::ALL
            .iter()
            .map(|c| serde_json::to_value(c).unwrap().as_str().unwrap().into())
            .collect();
        assert_eq!(
            names,
            [
                "zero-or-one",
                "many",
                "one",
                "one-only",
                "zero-or-many",
                "one-or-many"
            ]
        );
    }
}
