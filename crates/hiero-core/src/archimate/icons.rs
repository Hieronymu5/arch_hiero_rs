//! ArchiMate 4 corner symbols and palette icons.

use crate::scene::{Node, Paint};

use super::ArchimateShape;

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
