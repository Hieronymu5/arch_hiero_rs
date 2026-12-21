//! ArchiMate 4's shapes: square boxes for structure, rounded ones for behaviour, chamfered ones
//! for motivation, a dashed frame for a grouping, and a dot for a junction, each element with
//! its type's symbol in its top-right corner; and the ends of its relationships, such as a
//! composition's filled diamond. A port of the prototype's `utils/archimate-shapes.ts`.
//!
//! The scene and the draw.io file both come from here, so the editor, the SVG export, and
//! draw.io agree.

use crate::export::drawio::{Style, cell, rect_attributes};
use crate::export::svg::escape_xml;
use crate::geometry::{Point, Rect, fmt_num, round2};
use crate::look::{BACKGROUND, LookElement, TEXT, text_lines};
use crate::model::LineWeight;
use crate::routing::Side;
use crate::scene::{Anchor, Node, Paint};
use crate::text::{MeasureText, TextStyle, Weight, wrap_text};

/// An element's outline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchimateShape {
    /// Structure: actors, interfaces, objects, nodes, and the like.
    Square,
    /// Behaviour: processes, functions, events, services, and the like.
    Rounded,
    /// Motivation: stakeholders, goals, principles, and the like.
    Chamfered,
    /// A dashed frame, named along its top.
    Grouping,
    /// A filled dot where relationships join: an And junction.
    JunctionAnd,
    /// An open dot: an Or junction.
    JunctionOr,
}

impl ArchimateShape {
    pub const fn is_junction(self) -> bool {
        matches!(self, Self::JunctionAnd | Self::JunctionOr)
    }
}

/// The symbol in an element's top-right corner, saying what it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArchimateIcon {
    Grouping,
    Location,
    Role,
    Collaboration,
    Process,
    Function,
    Event,
    Service,
    Path,
    Stakeholder,
    Driver,
    Assessment,
    Goal,
    Outcome,
    Principle,
    Requirement,
    Meaning,
    Value,
    Resource,
    Capability,
    ValueStream,
    CourseOfAction,
    BusinessActor,
    Interface,
    Object,
    Product,
    ApplicationComponent,
    Node,
    Device,
    SystemSoftware,
    Network,
    DistributionNetwork,
    Artifact,
    Equipment,
    Facility,
    Material,
    WorkPackage,
    Deliverable,
    Plateau,
}

/// How a part of a shape or symbol is filled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartFill {
    /// The element's fill.
    Fill,
    /// The colour of its lines.
    Solid,
    None,
}

/// A path of a shape or a symbol.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Part {
    pub d: &'static str,
    pub fill: PartFill,
    pub dashed: bool,
    /// Unset, a symbol's lines are 1.25 px.
    pub stroke_width: Option<f64>,
}

const fn line(d: &'static str) -> Part {
    Part {
        d,
        fill: PartFill::None,
        dashed: false,
        stroke_width: None,
    }
}

const fn solid(d: &'static str) -> Part {
    Part {
        fill: PartFill::Solid,
        ..line(d)
    }
}

const fn dashed(d: &'static str) -> Part {
    Part {
        dashed: true,
        ..line(d)
    }
}

const fn thick(d: &'static str, width: f64) -> Part {
    Part {
        stroke_width: Some(width),
        ..line(d)
    }
}

/// How big a corner symbol is, in pixels, square.
pub const ICON_SIZE: f64 = 16.0;
/// How far a corner symbol is from the element's top and right.
pub const ICON_INSET: f64 = 6.0;
/// How big a motivation box's cut corners are.
pub const CHAMFER: f64 = 8.0;
/// How thick a symbol's lines are.
pub const ICON_LINE: f64 = 1.25;
/// An element's name: 13 px, regular, up to four lines.
pub const NAME: TextStyle = TextStyle::new(13.0, Weight::Regular, 17.0, 4);
/// The name along the top of an element holding others: one line.
pub const HEADER_NAME: TextStyle = TextStyle::new(13.0, Weight::Regular, 17.0, 1);
/// A domain letter's size.
pub const LETTER_SIZE: f64 = 11.0;

impl ArchimateIcon {
    /// The symbol's paths, in a 16 px square.
    pub const fn parts(self) -> &'static [Part] {
        match self {
            Self::Grouping => {
                const {
                    &[
                        dashed("M1.5 5.5 V2.5 H7.5 V5.5 H14.5 V13.5 H1.5 Z"),
                        dashed("M1.5 5.5 H7.5"),
                    ]
                }
            }
            Self::Location => {
                const {
                    &[
                        line(
                            "M8 1.5 C5 1.5 3 3.6 3 6.3 C3 9.7 8 14.5 8 14.5 C8 14.5 13 9.7 13 6.3 C13 3.6 11 1.5 8 1.5 Z",
                        ),
                        solid("M8 4.6 A1.7 1.7 0 1 0 8 8 A1.7 1.7 0 1 0 8 4.6 Z"),
                    ]
                }
            }
            Self::Role | Self::Stakeholder => {
                const {
                    &[
                        line("M4 4 H12.5 A2.5 4 0 0 1 12.5 12 H4 A2.5 4 0 0 1 4 4 Z"),
                        line("M4 4 A2.5 4 0 0 1 4 12"),
                    ]
                }
            }
            Self::Collaboration => {
                const {
                    &[
                        line("M6 4 A4 4 0 1 0 6 12 A4 4 0 1 0 6 4 Z"),
                        line("M10 4 A4 4 0 1 0 10 12 A4 4 0 1 0 10 4 Z"),
                    ]
                }
            }
            Self::Process => const { &[line("M1.5 5.5 H9.5 V3 L14.5 8 L9.5 13 V10.5 H1.5 Z")] },
            Self::Function => const { &[line("M2.5 13 V5.5 L8 2 L13.5 5.5 V13 L8 9.5 Z")] },
            Self::Event => const { &[line("M2 4 H10.5 A3.5 4 0 0 1 10.5 12 H2 L5 8 Z")] },
            Self::Service => const { &[line("M5 4 H11 A4 4 0 0 1 11 12 H5 A4 4 0 0 1 5 4 Z")] },
            Self::Path => {
                const {
                    &[
                        line("M5 5 L1.5 8 L5 11"),
                        line("M11 5 L14.5 8 L11 11"),
                        dashed("M2.5 8 H13.5"),
                    ]
                }
            }
            Self::Driver => {
                const {
                    &[
                        line("M8 5.2 A2.8 2.8 0 1 0 8 10.8 A2.8 2.8 0 1 0 8 5.2 Z"),
                        line("M8 1.5 V14.5 M1.5 8 H14.5 M3.4 3.4 L12.6 12.6 M12.6 3.4 L3.4 12.6"),
                    ]
                }
            }
            Self::Assessment => {
                const {
                    &[
                        line("M9.5 2.5 A4 4 0 1 0 9.5 10.5 A4 4 0 1 0 9.5 2.5 Z"),
                        line("M6.6 9.4 L2 14"),
                    ]
                }
            }
            Self::Goal => {
                const {
                    &[
                        line("M8 1.5 A6.5 6.5 0 1 0 8 14.5 A6.5 6.5 0 1 0 8 1.5 Z"),
                        line("M8 4 A4 4 0 1 0 8 12 A4 4 0 1 0 8 4 Z"),
                        solid("M8 6.5 A1.5 1.5 0 1 0 8 9.5 A1.5 1.5 0 1 0 8 6.5 Z"),
                    ]
                }
            }
            Self::Outcome => {
                const {
                    &[
                        line("M7 3 A5 5 0 1 0 7 13 A5 5 0 1 0 7 3 Z"),
                        line("M7 5.5 A2.5 2.5 0 1 0 7 10.5 A2.5 2.5 0 1 0 7 5.5 Z"),
                        line("M14.5 1.5 L7.5 8.5 M11.5 1.5 H14.5 V4.5"),
                    ]
                }
            }
            Self::Principle => {
                const {
                    &[
                        line("M8 1.5 A6.5 6.5 0 1 0 8 14.5 A6.5 6.5 0 1 0 8 1.5 Z"),
                        thick("M8 4.2 V9.2", 1.6),
                        solid("M8 11.1 A0.8 0.8 0 1 0 8 12.7 A0.8 0.8 0 1 0 8 11.1 Z"),
                    ]
                }
            }
            Self::Requirement => {
                const {
                    &[
                        line("M3.5 3.5 H14.5 L12.5 12.5 H1.5 Z"),
                        line("M5.5 6.5 L4 8 L5.5 9.5 M10.5 6.5 L12 8 L10.5 9.5"),
                    ]
                }
            }
            Self::Meaning => {
                const {
                    &[
                        line(
                            "M5.6 10.6 C4.1 10.6 3.5 9.2 4.3 8.1 C3.4 7.1 4.1 5.4 5.4 5.3 C5.6 3.7 7.6 3.2 8.8 4.2 C9.9 3.2 12.1 3.7 12.2 5.2 C13.7 5.2 14.4 6.8 13.5 8 C14.3 9.2 13.4 10.8 11.9 10.7 C11.1 11.5 9.3 11.4 8.5 10.7 C7.6 11.4 6.2 11.3 5.6 10.6 Z",
                        ),
                        line("M4 11.4 A1.2 1 0 1 0 4 13.4 A1.2 1 0 1 0 4 11.4 Z"),
                        line("M2.1 13.5 A0.8 0.7 0 1 0 2.1 14.9 A0.8 0.7 0 1 0 2.1 13.5 Z"),
                    ]
                }
            }
            Self::Value => const { &[line("M2 8 A6 4 0 1 0 14 8 A6 4 0 1 0 2 8 Z")] },
            Self::Resource => {
                const {
                    &[
                        line("M1.5 4 H13 V12 H1.5 Z"),
                        line("M13 6.2 H14.8 V9.8 H13"),
                        thick("M4.5 5.8 V10.2 M7.2 5.8 V10.2 M10 5.8 V10.2", 1.4),
                    ]
                }
            }
            Self::Capability => {
                const {
                    &[line(
                        "M10.5 2 H14.5 V6 H10.5 Z M6.5 6 H10.5 V10 H6.5 Z M10.5 6 H14.5 V10 H10.5 Z M2.5 10 H6.5 V14 H2.5 Z M6.5 10 H10.5 V14 H6.5 Z M10.5 10 H14.5 V14 H10.5 Z",
                    )]
                }
            }
            Self::ValueStream => const { &[line("M1.5 3.5 H11 L14.5 8 L11 12.5 H1.5 L5 8 Z")] },
            Self::CourseOfAction => {
                const {
                    &[
                        line("M10 2.5 A4 4 0 1 0 10 10.5 A4 4 0 1 0 10 2.5 Z"),
                        solid("M10 5 A1.5 1.5 0 1 0 10 8 A1.5 1.5 0 1 0 10 5 Z"),
                        line("M2 14 C2 10.5 4.5 9 7.5 9 M5.8 7.5 L7.8 9 L5.8 10.5"),
                    ]
                }
            }
            Self::BusinessActor => {
                const {
                    &[
                        line("M8 2 A2.1 2.1 0 1 0 8 6.2 A2.1 2.1 0 1 0 8 2 Z"),
                        line("M8 6.2 V11 M4 8 H12 M8 11 L4.5 14.5 M8 11 L11.5 14.5"),
                    ]
                }
            }
            Self::Interface => {
                const {
                    &[
                        line("M1.5 8 H7.5"),
                        line("M11 4.5 A3.5 3.5 0 1 0 11 11.5 A3.5 3.5 0 1 0 11 4.5 Z"),
                    ]
                }
            }
            Self::Object => const { &[line("M2 3 H14 V13 H2 Z"), line("M2 6 H14")] },
            Self::Product => const { &[line("M2 3 H14 V13 H2 Z"), line("M2 6 H8.5 V3")] },
            Self::ApplicationComponent => {
                const {
                    &[
                        line("M4.5 2 H14 V14 H4.5 V11.5 M4.5 8.5 V7.5 M4.5 4.5 V2"),
                        line("M2 4.5 H7 V7.5 H2 Z M2 8.5 H7 V11.5 H2 Z"),
                    ]
                }
            }
            Self::Node => {
                const {
                    &[
                        line("M2 5.5 H10.5 V14 H2 Z"),
                        line("M2 5.5 L5.5 2 H14 V10.5 L10.5 14"),
                        line("M10.5 5.5 L14 2"),
                    ]
                }
            }
            Self::Device => {
                const {
                    &[
                        line("M2 2.5 H14 V10.5 H2 Z"),
                        line("M5 10.5 L3.5 14 H12.5 L11 10.5"),
                    ]
                }
            }
            Self::SystemSoftware => {
                const {
                    &[
                        line("M6.8 4.8 A4.2 4.2 0 1 0 6.8 13.2 A4.2 4.2 0 1 0 6.8 4.8 Z"),
                        line("M6.5 4.8 A4.2 4.2 0 1 1 11 9.5"),
                    ]
                }
            }
            Self::Network => {
                const {
                    &[
                        line("M5 4 H13 M3 12 H11 M5 4 L3 12 M13 4 L11 12"),
                        solid("M5 2.8 A1.2 1.2 0 1 0 5 5.2 A1.2 1.2 0 1 0 5 2.8 Z"),
                        solid("M13 2.8 A1.2 1.2 0 1 0 13 5.2 A1.2 1.2 0 1 0 13 2.8 Z"),
                        solid("M3 10.8 A1.2 1.2 0 1 0 3 13.2 A1.2 1.2 0 1 0 3 10.8 Z"),
                        solid("M11 10.8 A1.2 1.2 0 1 0 11 13.2 A1.2 1.2 0 1 0 11 10.8 Z"),
                    ]
                }
            }
            Self::DistributionNetwork => {
                const {
                    &[
                        line("M5.5 4.5 L2 8 L5.5 11.5 M10.5 4.5 L14 8 L10.5 11.5"),
                        line("M3.6 6.8 H12.4 M3.6 9.2 H12.4"),
                    ]
                }
            }
            Self::Artifact => const { &[line("M3 2 H10 L13 5 V14 H3 Z"), line("M10 2 V5 H13")] },
            Self::Equipment => {
                const {
                    &[
                        line("M5.5 7.2 A2.3 2.3 0 1 0 5.5 11.8 A2.3 2.3 0 1 0 5.5 7.2 Z"),
                        line("M5.5 5.6 V7.2 M5.5 11.8 V13.4 M1.8 9.5 H3.2 M7.8 9.5 H9.2"),
                        line("M10.8 3.2 A2.3 2.3 0 1 0 10.8 7.8 A2.3 2.3 0 1 0 10.8 3.2 Z"),
                        line("M10.8 1.6 V3.2 M10.8 7.8 V9.4 M7.2 5.5 H8.5 M13.1 5.5 H14.4"),
                    ]
                }
            }
            Self::Facility => {
                const { &[line("M2 14 V3 H4.5 V8 L7.5 6 V8 L10.5 6 V8 L14 6 V14 Z")] }
            }
            Self::Material => {
                const {
                    &[
                        line("M8 1.8 L13.8 5 V11 L8 14.2 L2.2 11 V5 Z"),
                        line("M2.2 5 L8 8 L13.8 5 M8 8 V14.2"),
                    ]
                }
            }
            Self::WorkPackage => {
                const {
                    &[
                        line("M2 3.5 H14 V13.5 H2 Z"),
                        line("M2 6.5 H14 M5.5 2 V5 M10.5 2 V5"),
                    ]
                }
            }
            Self::Deliverable => const { &[line("M2.5 2.5 H13.5 V12 C11 10.5 8 14.5 2.5 12.5 Z")] },
            Self::Plateau => {
                const {
                    &[line(
                        "M2 4 H10 V6 H2 Z M4 7.5 H12 V9.5 H4 Z M6 11 H14 V13 H6 Z",
                    )]
                }
            }
        }
    }
}

/// What an element is drawn as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArchimateFigure {
    pub shape: ArchimateShape,
    pub icon: Option<ArchimateIcon>,
    /// Its domain's letter in its top-left corner, such as B for business, when the diagram
    /// shows them.
    pub letter: Option<char>,
    /// Whether it holds other elements: its name moves to its top.
    pub holds: bool,
    /// What draw.io's ArchiMate 3 shapes call its kind, its `appType`, such as `comp`.
    pub app_type: &'static str,
}

fn n(v: f64) -> String {
    fmt_num(round2(v))
}

/// The outline of an element `width` by `height`, from its top-left corner, inset by half
/// its line so the line stays inside it.
pub fn outline(shape: ArchimateShape, width: f64, height: f64, line: f64) -> String {
    let half = line / 2.0;
    let (x0, y0) = (half, half);
    let x1 = (x0 + 1.0).max(width - half);
    let y1 = (y0 + 1.0).max(height - half);
    let (w, h) = (x1 - x0, y1 - y0);
    match shape {
        ArchimateShape::Square | ArchimateShape::Grouping => {
            format!("M{} {} H{} V{} H{} Z", n(x0), n(y0), n(x1), n(y1), n(x0))
        }
        ArchimateShape::Rounded => {
            let r = 10f64.min(w / 2.0).min(h / 2.0);
            format!(
                "M{} {} H{} A{r} {r} 0 0 1 {} {} V{} A{r} {r} 0 0 1 {} {} H{} A{r} {r} 0 0 1 {} {} V{} A{r} {r} 0 0 1 {} {} Z",
                n(x0 + r),
                n(y0),
                n(x1 - r),
                n(x1),
                n(y0 + r),
                n(y1 - r),
                n(x1 - r),
                n(y1),
                n(x0 + r),
                n(x0),
                n(y1 - r),
                n(y0 + r),
                n(x0 + r),
                n(y0),
                r = n(r),
            )
        }
        ArchimateShape::Chamfered => {
            let c = CHAMFER.min(w / 4.0).min(h / 4.0);
            format!(
                "M{} {} H{} L{} {} V{} L{} {} H{} L{} {} V{} Z",
                n(x0 + c),
                n(y0),
                n(x1 - c),
                n(x1),
                n(y0 + c),
                n(y1 - c),
                n(x1 - c),
                n(y1),
                n(x0 + c),
                n(x0),
                n(y1 - c),
                n(y0 + c),
            )
        }
        ArchimateShape::JunctionAnd | ArchimateShape::JunctionOr => {
            let (cx, cy) = (width / 2.0, height / 2.0);
            let r = 2f64.max(width.min(height) / 2.0 - half);
            format!(
                "M{} {} A{r} {r} 0 1 0 {} {} A{r} {r} 0 1 0 {} {} Z",
                n(cx - r),
                n(cy),
                n(cx + r),
                n(cy),
                n(cx - r),
                n(cy),
                r = n(r),
            )
        }
    }
}

/// Where the corner symbol goes in an element `width` wide, from its top-left corner: a
/// motivation box's further in, clear of its cut corner.
pub fn icon_origin(shape: ArchimateShape, width: f64) -> Point {
    let chamfered = shape == ArchimateShape::Chamfered;
    let right = ICON_INSET + if chamfered { 4.0 } else { 0.0 };
    let top = ICON_INSET + if chamfered { 2.0 } else { 0.0 };
    Point::new(4f64.max(width - ICON_SIZE - right), top)
}

/// Where a domain letter's baseline starts, from the element's top-left corner.
pub fn letter_origin(shape: ArchimateShape) -> Point {
    if shape == ArchimateShape::Chamfered {
        Point::new(10.0, 16.0)
    } else {
        Point::new(7.0, 15.0)
    }
}

/// Where an arrow end at `point` on `side` of an element at `rect` is drawn: on a junction's
/// circle, or clear of a motivation box's cut corners.
pub fn edge_point(shape: ArchimateShape, rect: Rect, side: Side, point: Point) -> Point {
    match shape {
        ArchimateShape::JunctionAnd | ArchimateShape::JunctionOr => {
            let c = rect.center();
            let r = rect.width.min(rect.height) / 2.0;
            let (dx, dy) = (point.x - c.x, point.y - c.y);
            let d = dx.hypot(dy);
            if d < 0.5 {
                return match side {
                    Side::Left => Point::new(c.x - r, c.y),
                    Side::Right => Point::new(c.x + r, c.y),
                    Side::Top => Point::new(c.x, c.y - r),
                    Side::Bottom => Point::new(c.x, c.y + r),
                };
            }
            Point::new(round2(c.x + dx / d * r), round2(c.y + dy / d * r))
        }
        ArchimateShape::Chamfered => {
            let c = CHAMFER.min(rect.width / 4.0).min(rect.height / 4.0);
            if matches!(side, Side::Top | Side::Bottom) {
                Point::new(round2(point.x.clamp(rect.x + c, rect.right() - c)), point.y)
            } else {
                Point::new(
                    point.x,
                    round2(point.y.clamp(rect.y + c, rect.bottom() - c)),
                )
            }
        }
        _ => point,
    }
}

/// The name's lines and where its first one's top is, from the element's top-left corner:
/// across the top of one holding others, else centred, clear of the corner symbol. A junction
/// shows none.
pub fn name_lines(
    figure: ArchimateFigure,
    width: f64,
    height: f64,
    label: &str,
    measure: &dyn MeasureText,
) -> (Vec<String>, TextStyle, f64) {
    if figure.shape.is_junction() || label.trim().is_empty() {
        return (Vec::new(), NAME, 0.0);
    }
    if figure.holds {
        let side = ICON_SIZE + ICON_INSET + 10.0;
        let lines = wrap_text(label, 40f64.max(width - side * 2.0), HEADER_NAME, measure);
        // The prototype's baseline is 21 px down.
        let top =
            21.0 - (HEADER_NAME.line_height - HEADER_NAME.size) / 2.0 - HEADER_NAME.size * 0.8;
        return (lines, HEADER_NAME, top);
    }
    let pad = if figure.shape == ArchimateShape::Chamfered {
        20.0
    } else {
        14.0
    };
    // A strip along the top keeps several lines clear of the corner symbol.
    let clear = if height >= 72.0 { 14.0 } else { 6.0 };
    let room = NAME.line_height.max(height - clear - 6.0);
    let fits = ((room / NAME.line_height).floor() as usize).clamp(1, 4);
    let lines = wrap_text(
        label,
        40f64.max(width - pad * 2.0),
        NAME.with_max_lines(fits),
        measure,
    );
    let block = lines.len() as f64 * NAME.line_height;
    (lines, NAME, clear + (room - block) / 2.0)
}

/// An element drawn: its outline in its fill, its domain letter, its symbol, and its name.
pub fn draw(
    element: &LookElement,
    figure: ArchimateFigure,
    measure: &dyn MeasureText,
    border: &str,
    weight: LineWeight,
) -> Vec<Node> {
    let rect = element.rect;
    let look = &element.look;
    let border = look
        .border_color
        .clone()
        .unwrap_or_else(|| border.to_owned());
    let fill = look.fill.clone().unwrap_or_else(|| "#ffffff".into());
    let width = look.stroke_width.unwrap_or_else(|| weight.width());
    let outline_fill = match figure.shape {
        ArchimateShape::Grouping => "none".to_owned(),
        ArchimateShape::JunctionAnd => border.clone(),
        ArchimateShape::JunctionOr => "#ffffff".to_owned(),
        _ => fill,
    };
    let mut nodes = vec![Node::path(
        outline(figure.shape, rect.width, rect.height, width),
        Paint {
            dash: (figure.shape == ArchimateShape::Grouping).then_some((6.0, 4.0)),
            ..Paint::fill_stroke(outline_fill, border.clone(), width)
        },
    )];
    if let Some(letter) = figure.letter {
        let at = letter_origin(figure.shape);
        nodes.push(Node::Text {
            at,
            anchor: Anchor::Start,
            size: LETTER_SIZE,
            weight: Weight::SemiBold,
            text: letter.to_string(),
            fill: Some(border.clone()),
            halo: None,
        });
    }
    if let Some(icon) = figure.icon {
        let parts = icon
            .parts()
            .iter()
            .map(|part| {
                Node::path(
                    part.d,
                    Paint {
                        dash: part.dashed.then_some((2.5, 2.0)),
                        ..Paint::fill_stroke(
                            if part.fill == PartFill::Solid {
                                border.clone()
                            } else {
                                "none".into()
                            },
                            border.clone(),
                            part.stroke_width.unwrap_or(ICON_LINE),
                        )
                    },
                )
            })
            .collect();
        nodes.push(Node::group(
            Some(icon_origin(figure.shape, rect.width)),
            Paint::default(),
            parts,
        ));
    }
    let (lines, style, top) = name_lines(figure, rect.width, rect.height, &element.label, measure);
    if !lines.is_empty() {
        let text = text_lines(&lines, rect.width / 2.0, top, style, Anchor::Middle);
        nodes.push(Node::group(
            None,
            look.text_color
                .clone()
                .map_or_else(Paint::default, Paint::fill),
            text,
        ));
    }
    vec![Node::group(
        Some(Point::new(rect.x, rect.y)),
        Paint::default(),
        nodes,
    )]
}

/// The draw.io cells for an element at `left`, `top` in `parent`: one of draw.io's ArchiMate 3
/// shapes, and its domain letter in a cell of its own inside it.
pub fn drawio_cell(
    element: &LookElement,
    figure: ArchimateFigure,
    (left, top): (f64, f64),
    parent: &str,
    border: &str,
    weight: LineWeight,
) -> String {
    let look = &element.look;
    let rect = element.rect;
    let stroke = look.border_color.as_deref().unwrap_or(border);
    let width = look.stroke_width.unwrap_or_else(|| weight.width());
    let geometry = rect_attributes(Rect::new(left, top, rect.width, rect.height));
    if figure.shape.is_junction() {
        let style = Style::new()
            .set("ellipse", 1)
            .set("html", 1)
            .set("outlineConnect", 0)
            .set(
                "fillColor",
                if figure.shape == ArchimateShape::JunctionAnd {
                    stroke
                } else {
                    "#ffffff"
                },
            )
            .set("strokeColor", stroke)
            .num("strokeWidth", width);
        return cell(element.id.as_str(), "", &style.build(), parent, &geometry);
    }
    let grouping = figure.shape == ArchimateShape::Grouping;
    let mut style = Style::new()
        .set("html", 1)
        .set("outlineConnect", 0)
        .set("whiteSpace", "wrap")
        .set("shape", "mxgraph.archimate3.application")
        .set("appType", figure.app_type)
        .set(
            "archiType",
            match figure.shape {
                ArchimateShape::Rounded => "rounded",
                ArchimateShape::Chamfered => "oct",
                _ => "square",
            },
        );
    if grouping {
        style = style.set("dashed", 1);
    }
    if figure.holds {
        style = style
            .set("container", 1)
            .set("collapsible", 0)
            .set("verticalAlign", "top")
            .set("align", "center")
            .set("spacingTop", 4);
    }
    let fill = if grouping {
        "none"
    } else {
        look.fill.as_deref().unwrap_or("#ffffff")
    };
    let style = style
        .set("fillColor", fill)
        .set("strokeColor", stroke)
        .num("strokeWidth", width)
        .set("fontColor", look.text_color.as_deref().unwrap_or(TEXT))
        .set("fontSize", 13);
    let mut out = cell(
        element.id.as_str(),
        &escape_xml(&escape_xml(&element.label)),
        &style.build(),
        parent,
        &geometry,
    );
    if let Some(letter) = figure.letter {
        let style = Style::new()
            .set("text", 1)
            .set("html", 1)
            .set("align", "left")
            .set("verticalAlign", "top")
            .set("strokeColor", "none")
            .set("fillColor", "none")
            .set("fontColor", stroke)
            .set("fontSize", 11)
            .set("fontStyle", 1)
            .set("spacing", 0)
            .set("spacingLeft", 2)
            .set("spacingTop", 1);
        let x = if figure.shape == ArchimateShape::Chamfered {
            8.0
        } else {
            4.0
        };
        out.push('\n');
        out.push_str(&cell(
            &format!("{}-domain-letter", element.id),
            &letter.to_string(),
            &style.build(),
            element.id.as_str(),
            &rect_attributes(Rect::new(x, 2.0, 16.0, 16.0)),
        ));
    }
    out
}

/// A kind's symbol as the palette shows it, in a 16 px square: its closed parts filled with
/// `fill` and its lines in `stroke`, a few drawn whole, as a node with its box filled in, so
/// they read at a glance. A junction is its dot.
pub fn palette_icon(
    shape: ArchimateShape,
    icon: Option<ArchimateIcon>,
    fill: &str,
    stroke: &str,
) -> Vec<Node> {
    let part = |d: &str, fill: Option<&str>, width: f64, dashed: bool| {
        let mut paint = match fill {
            Some(fill) => Paint::fill_stroke(fill.to_owned(), stroke.to_owned(), width),
            None => Paint {
                fill: Some("none".into()),
                ..Paint::stroke(stroke.to_owned(), width)
            },
        };
        if dashed {
            paint.dash = Some((2.5, 2.0));
        }
        Node::path(d.to_owned(), paint)
    };
    let fill_only = |d: &str| Node::path(d.to_owned(), Paint::fill(fill.to_owned()));
    const LINE: f64 = 1.35;
    let Some(icon) = icon else {
        return match shape {
            ArchimateShape::JunctionAnd | ArchimateShape::JunctionOr => vec![part(
                "M8 3 A5 5 0 1 0 8 13 A5 5 0 1 0 8 3 Z",
                (shape == ArchimateShape::JunctionAnd).then_some(stroke),
                1.6,
                false,
            )],
            _ => Vec::new(),
        };
    };
    match icon {
        ArchimateIcon::Collaboration => {
            let parts = icon.parts();
            parts
                .iter()
                .map(|p| fill_only(p.d))
                .chain(parts.iter().map(|p| part(p.d, None, LINE, false)))
                .collect()
        }
        ArchimateIcon::ApplicationComponent => vec![
            part("M4.5 2 H14 V14 H4.5 Z", Some(fill), LINE, false),
            part(
                "M2 4.5 H7 V7.5 H2 Z M2 8.5 H7 V11.5 H2 Z",
                Some(fill),
                LINE,
                false,
            ),
        ],
        ArchimateIcon::Node => std::iter::once(fill_only("M2 5.5 L5.5 2 H14 V10.5 L10.5 14 H2 Z"))
            .chain(icon.parts().iter().map(|p| part(p.d, None, LINE, false)))
            .collect(),
        ArchimateIcon::Device => vec![
            part("M2 2.5 H14 V10.5 H2 Z", Some(fill), LINE, false),
            part("M5 10.5 L3.5 14 H12.5 L11 10.5 Z", Some(fill), LINE, false),
        ],
        ArchimateIcon::SystemSoftware => vec![
            part(
                "M9.2 2.4 A4.2 4.2 0 1 0 9.2 10.8 A4.2 4.2 0 1 0 9.2 2.4 Z",
                Some(fill),
                LINE,
                false,
            ),
            part(
                "M6.8 4.8 A4.2 4.2 0 1 0 6.8 13.2 A4.2 4.2 0 1 0 6.8 4.8 Z",
                Some(fill),
                LINE,
                false,
            ),
        ],
        _ => icon
            .parts()
            .iter()
            .map(|p| {
                let filled = match p.fill {
                    PartFill::Solid => Some(stroke),
                    _ if p.d.trim_end().ends_with('Z') => Some(fill),
                    _ => None,
                };
                part(p.d, filled, p.stroke_width.unwrap_or(LINE), p.dashed)
            })
            .collect(),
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

/// What a relationship's line has at one end, as ArchiMate 4 draws it.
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
}

impl RelationEnd {
    /// draw.io's arrow for it, and whether it's filled.
    pub const fn drawio(self) -> (&'static str, bool) {
        match self {
            Self::DiamondFilled => ("diamondThin", true),
            Self::DiamondOpen => ("diamondThin", false),
            Self::Dot => ("oval", true),
            Self::TriangleFilled => ("block", true),
            Self::TriangleOpen => ("block", false),
            Self::OpenArrow => ("open", false),
            Self::HalfArrow => ("openAsync", false),
        }
    }

    /// draw.io's size for it, where it's drawn larger than draw.io's own: realization's and
    /// specialization's open triangles, and serving's open arrowhead.
    pub const fn drawio_size(self) -> Option<u8> {
        match self {
            Self::TriangleOpen => Some(12),
            Self::OpenArrow => Some(10),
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
                r: 3.0 * scale,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::EstimateText;

    #[test]
    fn outlines_sit_inside_their_box() {
        assert_eq!(
            outline(ArchimateShape::Square, 160.0, 80.0, 2.0),
            "M1 1 H159 V79 H1 Z"
        );
        let chamfered = outline(ArchimateShape::Chamfered, 160.0, 80.0, 2.0);
        assert!(chamfered.starts_with("M9 1 H151 L159 9"), "{chamfered}");
        let rounded = outline(ArchimateShape::Rounded, 160.0, 80.0, 2.0);
        assert!(
            rounded.starts_with("M11 1 H149 A10 10 0 0 1 159 11"),
            "{rounded}"
        );
        assert_eq!(
            outline(ArchimateShape::JunctionAnd, 20.0, 20.0, 2.0),
            "M1 10 A9 9 0 1 0 19 10 A9 9 0 1 0 1 10 Z"
        );
    }

    #[test]
    fn ends_meet_a_junctions_circle_and_clear_a_cut_corner() {
        let rect = Rect::new(0.0, 0.0, 20.0, 20.0);
        assert_eq!(
            edge_point(
                ArchimateShape::JunctionOr,
                rect,
                Side::Right,
                Point::new(20.0, 10.0)
            ),
            Point::new(20.0, 10.0)
        );
        let near = edge_point(
            ArchimateShape::JunctionAnd,
            rect,
            Side::Top,
            Point::new(17.0, 0.0),
        );
        assert!(
            (Point::new(near.x - 10.0, near.y - 10.0)
                .x
                .hypot(near.y - 10.0)
                - 10.0)
                .abs()
                < 0.01
        );
        let rect = Rect::new(0.0, 0.0, 160.0, 80.0);
        assert_eq!(
            edge_point(
                ArchimateShape::Chamfered,
                rect,
                Side::Top,
                Point::new(2.0, 0.0)
            ),
            Point::new(8.0, 0.0)
        );
        assert_eq!(
            edge_point(
                ArchimateShape::Square,
                rect,
                Side::Top,
                Point::new(2.0, 0.0)
            ),
            Point::new(2.0, 0.0)
        );
    }

    #[test]
    fn a_name_is_centred_unless_it_heads_what_the_element_holds() {
        let figure = ArchimateFigure {
            shape: ArchimateShape::Square,
            icon: Some(ArchimateIcon::Node),
            letter: None,
            holds: false,
            app_type: "node",
        };
        let (lines, _, top) = name_lines(figure, 160.0, 80.0, "Server", &EstimateText);
        assert_eq!(lines, ["Server"]);
        // Centred below the strip kept clear for the symbol.
        assert!((top - (14.0 + (60.0 - 17.0) / 2.0)).abs() < 1e-9);
        let holding = ArchimateFigure {
            holds: true,
            ..figure
        };
        let (lines, style, top) = name_lines(holding, 300.0, 200.0, "Server", &EstimateText);
        assert_eq!((lines.len(), style.max_lines), (1, 1));
        assert!(top < 14.0);
        let junction = ArchimateFigure {
            shape: ArchimateShape::JunctionAnd,
            ..figure
        };
        assert!(
            name_lines(junction, 20.0, 20.0, "J", &EstimateText)
                .0
                .is_empty()
        );
    }

    #[test]
    fn end_text_sits_below_a_level_line_and_right_of_an_upright_one() {
        let level = [Point::new(0.0, 0.0), Point::new(200.0, 0.0)];
        assert_eq!(
            end_text_at(&level, true),
            Some((Point::new(20.0, 16.0), Anchor::Middle))
        );
        assert_eq!(
            end_text_at(&level, false),
            Some((Point::new(180.0, 16.0), Anchor::Middle))
        );
        let upright = [Point::new(0.0, 0.0), Point::new(0.0, 40.0)];
        assert_eq!(
            end_text_at(&upright, true),
            Some((Point::new(10.0, 18.0), Anchor::Start))
        );
        assert_eq!(end_text_at(&level[..1], true), None);
    }

    #[test]
    fn a_relationship_end_points_out_of_its_line() {
        // A triangle at (100, 0) on a line coming from the left: its tip there, its base back.
        let nodes = end_nodes(
            RelationEnd::TriangleFilled,
            Point::new(100.0, 0.0),
            Point::new(0.0, 0.0),
            "#000",
        );
        let Node::Path { d, .. } = &nodes[0] else {
            panic!("{nodes:?}")
        };
        assert_eq!(d, "M89 -4.4 L100 0 L89 4.4 Z");
        // At a start, it points back the other way.
        let nodes = end_nodes(
            RelationEnd::DiamondFilled,
            Point::new(0.0, 0.0),
            Point::new(100.0, 0.0),
            "#000",
        );
        let Node::Path { d, .. } = &nodes[0] else {
            panic!("{nodes:?}")
        };
        assert_eq!(d, "M14 0 L7 4 L0 0 L7 -4 Z");
    }
}
