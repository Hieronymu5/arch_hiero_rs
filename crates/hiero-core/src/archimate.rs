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
    /// The element's own symbol, drawn whole in place of a box, as ArchiMate allows for some
    /// kinds.
    Symbol(Symbol),
}

impl ArchimateShape {
    pub const fn is_junction(self) -> bool {
        matches!(self, Self::JunctionAnd | Self::JunctionOr)
    }
}

/// A kind's symbol drawn whole: most hold the element's name, but a few (`label_below`) are a
/// small figure with the name under it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Symbol {
    /// A dashed frame with its name in a tab at its top left.
    Grouping,
    /// An ellipse: a value.
    Oval,
    /// A thought cloud: a meaning.
    Cloud,
    /// A stadium: a service.
    Service,
    /// A notched box with a round end: an event.
    Event,
    /// A chevron: a value stream.
    ValueStream,
    /// A fat arrow: a process.
    Process,
    /// A chevron pointing up: a function.
    Function,
    /// A cylinder on its side: a role.
    Role,
    /// A box with a band across its top: an object.
    Object,
    /// A box with a tab at its top left: a product.
    Product,
    /// A box with two tabs on its left: a component.
    Component,
    /// A 3D box: a node.
    Node,
    /// A screen on a stand: a device.
    Device,
    /// A factory: a facility.
    Facility,
    /// A page with a folded corner: an artifact.
    Artifact,
    /// A page with a wavy bottom: a deliverable.
    Deliverable,
    /// A stick figure: an actor.
    Actor,
    /// A lollipop: an interface.
    Interface,
    /// A pin: a location.
    Location,
    /// Two overlapping circles: a collaboration.
    Collaboration,
    /// Two circles, one behind the other: system software.
    SystemSoftware,
}

impl Symbol {
    /// Whether its name goes under it, as the symbol's a small figure.
    pub const fn label_below(self) -> bool {
        matches!(
            self,
            Self::Actor
                | Self::Interface
                | Self::Location
                | Self::Collaboration
                | Self::SystemSoftware
        )
    }
}

/// A path of an element's outline: filled with the element's fill, its line colour, or
/// nothing, and maybe dashed.
#[derive(Debug, Clone, PartialEq)]
pub struct OutlinePart {
    pub d: String,
    pub fill: PartFill,
    pub dashed: bool,
}

/// How tall the symbol is above a name under it, in an element `height` tall.
fn symbol_height(height: f64) -> f64 {
    24f64.max(if height >= 72.0 {
        height - 34.0
    } else {
        (height * 0.54).round()
    })
}

/// A grouping symbol's tab, in an element `width` by `height`.
fn grouping_tab(width: f64, height: f64) -> (f64, f64) {
    (
        (width - 20.0).max(40.0).min(96f64.max(width * 0.45)),
        26f64.min(20f64.max(height * 0.22)),
    )
}

/// A circle as a path.
fn circle(cx: f64, cy: f64, r: f64) -> String {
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

/// The parts of a symbol `width` by `height`, from its top-left corner, inset by half its line.
#[expect(
    clippy::too_many_lines,
    reason = "one arm a symbol, as the prototype's"
)]
fn symbol_parts(symbol: Symbol, width: f64, height: f64, line: f64) -> Vec<OutlinePart> {
    let half = line / 2.0;
    let (x0, y0) = (half, half);
    let x1 = (x0 + 1.0).max(width - half);
    let y1 = (y0 + 1.0).max(height - half);
    let (w, h) = (x1 - x0, y1 - y0);
    let part = |d: String| OutlinePart {
        d,
        fill: PartFill::Fill,
        dashed: false,
    };
    let stroke = |d: String| OutlinePart {
        d,
        fill: PartFill::None,
        dashed: false,
    };
    let rect = |top: f64| format!("M{} {} H{} V{} H{} Z", n(x0), n(top), n(x1), n(y1), n(x0));
    match symbol {
        Symbol::Grouping => {
            let (tw, th) = grouping_tab(w, h);
            let dashed = |d: String| OutlinePart {
                d,
                fill: PartFill::None,
                dashed: true,
            };
            vec![
                dashed(format!(
                    "M{} {} V{} H{} V{} H{} V{} H{} Z",
                    n(x0),
                    n(y0 + th),
                    n(y0),
                    n(x0 + tw),
                    n(y0 + th),
                    n(x1),
                    n(y1),
                    n(x0)
                )),
                dashed(format!("M{} {} H{}", n(x0), n(y0 + th), n(x0 + tw))),
            ]
        }
        Symbol::Oval => {
            let (cx, cy, rx, ry) = (x0 + w / 2.0, y0 + h / 2.0, w / 2.0, h / 2.0);
            vec![part(format!(
                "M{} {} A{rx} {ry} 0 1 0 {} {} A{rx} {ry} 0 1 0 {} {} Z",
                n(cx - rx),
                n(cy),
                n(cx + rx),
                n(cy),
                n(cx - rx),
                n(cy),
                rx = n(rx),
                ry = n(ry),
            ))]
        }
        Symbol::Cloud => {
            // A cloud over the top right, with two bubbles trailing to the bottom left.
            let (bx, bw, by, bh) = (x0 + w * 0.14, w * 0.86, y0, h * 0.86);
            let p = |tx: f64, ty: f64| format!("{} {}", n(bx + bw * tx), n(by + bh * ty));
            let r1 = 6f64.min(w * 0.04).min(h * 0.08);
            let r2 = 4f64.min(w * 0.028).min(h * 0.055);
            vec![
                part(format!(
                    "M{} C{} {} {} C{} {} {} C{} {} {} C{} {} {} C{} {} {} C{} {} {} C{} {} {} Z",
                    p(0.16, 0.84),
                    p(0.02, 0.84),
                    p(0.0, 0.56),
                    p(0.11, 0.46),
                    p(0.04, 0.24),
                    p(0.22, 0.04),
                    p(0.38, 0.12),
                    p(0.48, 0.0),
                    p(0.72, 0.0),
                    p(0.8, 0.14),
                    p(0.98, 0.14),
                    p(1.02, 0.42),
                    p(0.92, 0.54),
                    p(1.0, 0.72),
                    p(0.88, 0.94),
                    p(0.72, 0.88),
                    p(0.58, 1.0),
                    p(0.36, 0.98),
                    p(0.28, 0.88),
                    p(0.22, 0.9),
                    p(0.19, 0.86),
                    p(0.16, 0.84),
                )),
                part(circle(x0 + w * 0.13, y0 + h * 0.84, r1)),
                part(circle(x0 + w * 0.055, y0 + h * 0.93, r2)),
            ]
        }
        Symbol::Service | Symbol::Role => {
            let ry = h / 2.0;
            let rx = if symbol == Symbol::Service {
                ry.min(w / 2.0)
            } else {
                14f64.min(w * 0.14)
            };
            let mut parts = vec![part(format!(
                "M{} {} H{} A{rx} {ry} 0 0 1 {} {} H{} A{rx} {ry} 0 0 1 {} {} Z",
                n(x0 + rx),
                n(y0),
                n(x1 - rx),
                n(x1 - rx),
                n(y1),
                n(x0 + rx),
                n(x0 + rx),
                n(y0),
                rx = n(rx),
                ry = n(ry),
            ))];
            if symbol == Symbol::Role {
                parts.push(stroke(format!(
                    "M{} {} A{rx} {ry} 0 0 1 {} {}",
                    n(x0 + rx),
                    n(y0),
                    n(x0 + rx),
                    n(y1),
                    rx = n(rx),
                    ry = n(ry),
                )));
            }
            parts
        }
        Symbol::Event => {
            let (cy, ry) = (y0 + h / 2.0, h / 2.0);
            let notch = 18f64.min(w * 0.16);
            let cap = ry.min(w * 0.25);
            vec![part(format!(
                "M{} {} H{} A{} {} 0 0 1 {} {} H{} L{} {} Z",
                n(x0),
                n(y0),
                n(x1 - cap),
                n(cap),
                n(ry),
                n(x1 - cap),
                n(y1),
                n(x0),
                n(x0 + notch),
                n(cy)
            ))]
        }
        Symbol::ValueStream => {
            let cy = y0 + h / 2.0;
            let tip = 22f64.min(w * 0.16).min(h * 0.45);
            vec![part(format!(
                "M{} {} H{} L{} {} L{} {} H{} L{} {} Z",
                n(x0),
                n(y0),
                n(x1 - tip),
                n(x1),
                n(cy),
                n(x1 - tip),
                n(y1),
                n(x0),
                n(x0 + tip),
                n(cy)
            ))]
        }
        Symbol::Process => {
            let cy = y0 + h / 2.0;
            let step = 14f64.min(h * 0.2);
            let head = 34f64.min(w * 0.28);
            vec![part(format!(
                "M{} {} H{} V{} L{} {} L{} {} V{} H{} Z",
                n(x0),
                n(y0 + step),
                n(x1 - head),
                n(y0),
                n(x1),
                n(cy),
                n(x1 - head),
                n(y1),
                n(y1 - step),
                n(x0)
            ))]
        }
        Symbol::Function => {
            let cx = x0 + w / 2.0;
            let apex = 18f64.min(h * 0.26);
            let indent = 12f64.min(h * 0.16);
            vec![part(format!(
                "M{} {} V{} L{} {} L{} {} V{} L{} {} Z",
                n(x0),
                n(y1),
                n(y0 + apex),
                n(cx),
                n(y0),
                n(x1),
                n(y0 + apex),
                n(y1),
                n(cx),
                n(y1 - indent)
            ))]
        }
        Symbol::Object => {
            let bar = 15f64.min(h * 0.22);
            vec![
                part(rect(y0)),
                stroke(format!("M{} {} H{}", n(x0), n(y0 + bar), n(x1))),
            ]
        }
        Symbol::Product => {
            let bar = 15f64.min(h * 0.22);
            let split = x0 + w * 0.55;
            vec![
                part(rect(y0)),
                stroke(format!(
                    "M{} {} H{} V{}",
                    n(x0),
                    n(y0 + bar),
                    n(split),
                    n(y0)
                )),
            ]
        }
        Symbol::Component => {
            let tab_w = 16.0;
            let tab_h = 13f64.min(h * 0.18);
            let bx = x0 + tab_w / 2.0;
            let t1 = y0 + 10f64.max(h * 0.18);
            let t2 = (y1 - tab_h - 8.0).min(t1 + tab_h + 8f64.max(h * 0.12));
            let tab = |t: f64| {
                format!(
                    "M{} {} H{} V{} H{} Z",
                    n(x0),
                    n(t),
                    n(x0 + tab_w),
                    n(t + tab_h),
                    n(x0)
                )
            };
            vec![
                part(format!(
                    "M{} {} H{} V{} H{} Z",
                    n(bx),
                    n(y0),
                    n(x1),
                    n(y1),
                    n(bx)
                )),
                part(format!("{} {}", tab(t1), tab(t2))),
            ]
        }
        Symbol::Node => {
            let d = 14f64.min(w * 0.12).min(h * 0.22);
            vec![
                part(format!(
                    "M{} {} L{} {} H{} V{} L{} {} H{} Z",
                    n(x0),
                    n(y0 + d),
                    n(x0 + d),
                    n(y0),
                    n(x1),
                    n(y1 - d),
                    n(x1 - d),
                    n(y1),
                    n(x0)
                )),
                stroke(format!(
                    "M{} {} H{} V{} M{} {} L{} {}",
                    n(x0),
                    n(y0 + d),
                    n(x1 - d),
                    n(y1),
                    n(x1 - d),
                    n(y0 + d),
                    n(x1),
                    n(y0)
                )),
            ]
        }
        Symbol::Device => {
            let stand = 15f64.min(h * 0.2);
            let screen = y1 - stand;
            let cx = x0 + w / 2.0;
            let top = 28f64.min(w * 0.22);
            let bottom = 40f64.min(w * 0.32);
            vec![
                part(format!(
                    "M{} {} L{} {} H{} L{} {} Z",
                    n(cx - top),
                    n(screen),
                    n(cx - bottom),
                    n(y1),
                    n(cx + bottom),
                    n(cx + top),
                    n(screen)
                )),
                part(format!(
                    "M{} {} H{} V{} H{} Z",
                    n(x0),
                    n(y0),
                    n(x1),
                    n(screen),
                    n(x0)
                )),
            ]
        }
        Symbol::Facility => {
            let roof = y0 + 20f64.min(h * 0.26);
            let chimney = 18f64.min(w * 0.12);
            let tooth = (w - chimney) / 3.0;
            let peak = y0 + 8f64.min(h * 0.1);
            vec![part(format!(
                "M{} {} V{} H{} V{} L{} {} V{} L{} {} V{} L{} {} V{} Z",
                n(x0),
                n(y1),
                n(y0),
                n(x0 + chimney),
                n(roof),
                n(x0 + chimney + tooth),
                n(peak),
                n(roof),
                n(x0 + chimney + tooth * 2.0),
                n(peak),
                n(roof),
                n(x1),
                n(peak),
                n(y1)
            ))]
        }
        Symbol::Artifact => {
            let fold = 18f64.min(w * 0.16).min(h * 0.26);
            vec![
                part(format!(
                    "M{} {} H{} L{} {} V{} H{} Z",
                    n(x0),
                    n(y0),
                    n(x1 - fold),
                    n(x1),
                    n(y0 + fold),
                    n(y1),
                    n(x0)
                )),
                stroke(format!(
                    "M{} {} V{} H{}",
                    n(x1 - fold),
                    n(y0),
                    n(y0 + fold),
                    n(x1)
                )),
            ]
        }
        Symbol::Deliverable => {
            let wave = 11f64.min(h * 0.16);
            vec![part(format!(
                "M{} {} H{} V{} C{} {} {} {} {} {} Z",
                n(x0),
                n(y0),
                n(x1),
                n(y1 - wave),
                n(x0 + w * 0.72),
                n(y1 - wave * 2.1),
                n(x0 + w * 0.35),
                n(y1 + wave * 0.6),
                n(x0),
                n(y1 - wave * 0.5)
            ))]
        }
        Symbol::Actor => {
            let sym = symbol_height(height) - 2.0;
            let cx = width / 2.0;
            let top = y0 + 2.0;
            let head = 8.5f64.min(sym * 0.2);
            let head_cy = top + head;
            let neck = head_cy + head;
            let arms = neck + sym * 0.16;
            let hip = neck + sym * 0.4;
            let foot = top + sym;
            let arm = 16f64.min(sym * 0.36);
            let leg = 12f64.min(sym * 0.28);
            vec![
                part(circle(cx, head_cy, head)),
                stroke(format!(
                    "M{} {} V{} M{} {} H{} M{} {} L{} {} M{} {} L{} {}",
                    n(cx),
                    n(neck),
                    n(hip),
                    n(cx - arm),
                    n(arms),
                    n(cx + arm),
                    n(cx),
                    n(hip),
                    n(cx - leg),
                    n(foot),
                    n(cx),
                    n(hip),
                    n(cx + leg),
                    n(foot)
                )),
            ]
        }
        Symbol::Interface => {
            let sym = symbol_height(height);
            let cy = y0 + sym / 2.0;
            let r = 14f64.min(sym * 0.36).min(w * 0.16);
            let stem = 26f64.min(r * 1.7);
            let start = width / 2.0 - (stem + r * 2.0) / 2.0;
            let cx = start + stem + r;
            vec![
                stroke(format!("M{} {} H{}", n(start), n(cy), n(cx - r))),
                part(circle(cx, cy, r)),
            ]
        }
        Symbol::Location => {
            let sym = symbol_height(height) - 2.0;
            let cx = width / 2.0;
            let top = y0 + 2.0;
            let r = 13f64.min(sym * 0.33).min(w * 0.16);
            let cy = top + r;
            let tip = top + sym;
            let dot = 3f64.max(r * 0.34);
            vec![
                part(format!(
                    "M{} {} C{} {} {} {} {} {} A{r} {r} 0 1 1 {} {} C{} {} {} {} {} {} Z",
                    n(cx),
                    n(tip),
                    n(cx - r * 1.15),
                    n(cy + r * 0.9),
                    n(cx - r),
                    n(cy + r * 0.2),
                    n(cx - r),
                    n(cy),
                    n(cx + r),
                    n(cy),
                    n(cx + r),
                    n(cy + r * 0.2),
                    n(cx + r * 1.15),
                    n(cy + r * 0.9),
                    n(cx),
                    n(tip),
                    r = n(r),
                )),
                OutlinePart {
                    d: circle(cx, cy, dot),
                    fill: PartFill::Solid,
                    dashed: false,
                },
            ]
        }
        Symbol::Collaboration => {
            let sym = symbol_height(height);
            let cy = y0 + sym / 2.0;
            let r = 15f64.min(sym * 0.38).min(w * 0.18);
            let dx = r * 0.55;
            let (c1, c2) = (width / 2.0 - dx, width / 2.0 + dx);
            vec![
                part(circle(c1, cy, r)),
                part(circle(c2, cy, r)),
                stroke(circle(c1, cy, r)),
            ]
        }
        Symbol::SystemSoftware => {
            let sym = symbol_height(height);
            let r = 14f64.min(sym * 0.34).min(w * 0.16);
            vec![
                part(circle(width / 2.0 + r * 0.38, y0 + sym / 2.0 - r * 0.26, r)),
                part(circle(width / 2.0 - r * 0.32, y0 + sym / 2.0 + r * 0.26, r)),
            ]
        }
    }
}

/// The paths of an element's outline `width` by `height`, from its top-left corner, inset by
/// half its line: one for a box, a dashed frame, or a junction, and a few for a symbol.
pub fn outline_parts(
    shape: ArchimateShape,
    width: f64,
    height: f64,
    line: f64,
) -> Vec<OutlinePart> {
    match shape {
        ArchimateShape::Symbol(symbol) => symbol_parts(symbol, width, height, line),
        _ => vec![OutlinePart {
            d: outline(shape, width, height, line),
            fill: PartFill::Fill,
            dashed: shape == ArchimateShape::Grouping,
        }],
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
    if let ArchimateShape::Symbol(symbol) = shape {
        return symbol_parts(symbol, width, height, line).swap_remove(0).d;
    }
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
        ArchimateShape::Symbol(_) => unreachable!("drawn by symbol_parts"),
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

/// Where the mark saying an element opens a diagram goes in `rect`, its top-left corner, clear
/// of the corner symbol and of a symbol's lines: in the bottom-right corner of a box that has a
/// symbol (further in on a motivation box), and on each symbol where it has room.
pub fn link_mark_at(shape: ArchimateShape, rect: Rect, has_icon: bool) -> Point {
    use crate::look::{LINK_MARK_INSET as INSET, LINK_MARK_SIZE as SIZE};
    let (width, height) = (rect.width, rect.height);
    let bottom_corner = |right: f64, bottom: f64| {
        Point::new(
            4f64.max(width - right - SIZE),
            4f64.max(height - bottom - SIZE),
        )
    };
    let at = if has_icon {
        let chamfered = shape == ArchimateShape::Chamfered;
        bottom_corner(
            INSET + if chamfered { 4.0 } else { 0.0 },
            INSET + if chamfered { 2.0 } else { 0.0 },
        )
    } else {
        match shape {
            ArchimateShape::Symbol(Symbol::Grouping) => {
                let (_, tab) = grouping_tab(width, height);
                Point::new(width - INSET - SIZE, 2f64.max((tab - SIZE - 3.0).round()))
            }
            ArchimateShape::Symbol(Symbol::Oval) => Point::new(width - SIZE, 2.0),
            ArchimateShape::Symbol(Symbol::Cloud) => Point::new(width - SIZE + 2.0, -2.0),
            ArchimateShape::Symbol(Symbol::Service | Symbol::Event | Symbol::ValueStream) => {
                Point::new(width - SIZE + 2.0, 0.0)
            }
            ArchimateShape::Symbol(Symbol::Process | Symbol::Function) => {
                Point::new(width - SIZE, 0.0)
            }
            ArchimateShape::Symbol(Symbol::Role) => {
                let rx = 14f64.min(width * 0.14);
                Point::new(4f64.max((width - rx - SIZE - 3.0).round()), INSET)
            }
            ArchimateShape::Symbol(Symbol::Object) => {
                let bar = 15f64.min(height * 0.22);
                Point::new(width - INSET - SIZE, bar.round() + 5.0)
            }
            ArchimateShape::Symbol(Symbol::Node) => {
                let d = 14f64.min(width * 0.12).min(height * 0.22);
                Point::new(
                    4f64.max((width - d - INSET - SIZE).round()),
                    d.round() + INSET,
                )
            }
            ArchimateShape::Symbol(Symbol::Facility) => {
                let roof = 20f64.min(height * 0.26);
                Point::new(width - INSET - SIZE, roof.round() + 4.0)
            }
            ArchimateShape::Symbol(Symbol::Artifact) => bottom_corner(INSET, INSET),
            _ => Point::new(width - INSET - SIZE, INSET),
        }
    };
    Point::new(rect.x + at.x, rect.y + at.y)
}

/// Where a domain letter's baseline starts, from the element's top-left corner.
pub fn letter_origin(shape: ArchimateShape) -> Point {
    let (x, y) = match shape {
        ArchimateShape::Chamfered => (10.0, 16.0),
        ArchimateShape::Symbol(symbol) => match symbol {
            Symbol::Component | Symbol::Event | Symbol::ValueStream => (14.0, 15.0),
            Symbol::Node => (7.0, 27.0),
            Symbol::Object | Symbol::Product | Symbol::Process => (7.0, 28.0),
            Symbol::Facility => (7.0, 31.0),
            Symbol::Service => (20.0, 16.0),
            Symbol::Role => (34.0, 16.0),
            Symbol::Oval => (28.0, 22.0),
            Symbol::Cloud => (46.0, 20.0),
            Symbol::Function => (10.0, 28.0),
            Symbol::Grouping => (7.0, 41.0),
            _ => (7.0, 15.0),
        },
        _ => (7.0, 15.0),
    };
    Point::new(x, y)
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
        ArchimateShape::Symbol(symbol) => symbol_edge_point(symbol, rect, side, point),
        _ => point,
    }
}

/// Where an arrow end at `point` on `side` of a symbol at `rect` is drawn: on an oval, clear of
/// a service's round ends, on a component's body past its tabs, on a cloud past its bubbles, on
/// a process's shaft, or on a grouping's frame beside its tab.
fn symbol_edge_point(symbol: Symbol, rect: Rect, side: Side, point: Point) -> Point {
    let vertical = matches!(side, Side::Top | Side::Bottom);
    match symbol {
        Symbol::Oval => {
            let c = rect.center();
            let (rx, ry) = (rect.width / 2.0, rect.height / 2.0);
            let (dx, dy) = (point.x - c.x, point.y - c.y);
            let scale = (dx / rx).hypot(dy / ry);
            if scale > 1e-3 {
                Point::new(round2(c.x + dx / scale), round2(c.y + dy / scale))
            } else {
                point
            }
        }
        Symbol::Service if vertical => {
            let rx = (rect.height / 2.0).min(rect.width / 2.0);
            Point::new(
                round2(point.x.clamp(rect.x + rx, rect.right() - rx)),
                point.y,
            )
        }
        Symbol::Component if side == Side::Left => Point::new(round2(rect.x + 8.0), point.y),
        Symbol::Cloud if side == Side::Left => {
            Point::new(round2(rect.x + rect.width * 0.17), point.y)
        }
        Symbol::Process => {
            let step = 14f64.min(rect.height * 0.2);
            let head = 34f64.min(rect.width * 0.28);
            if side == Side::Left {
                Point::new(
                    point.x,
                    round2(point.y.clamp(rect.y + step, rect.bottom() - step)),
                )
            } else if vertical && point.x < rect.right() - head {
                let y = if side == Side::Top {
                    rect.y + step
                } else {
                    rect.bottom() - step
                };
                Point::new(point.x, round2(y))
            } else {
                point
            }
        }
        Symbol::Grouping if side == Side::Top => {
            let (tw, th) = grouping_tab(rect.width, rect.height);
            if point.x > rect.x + tw {
                Point::new(point.x, round2(rect.y + th))
            } else {
                point
            }
        }
        _ => point,
    }
}

/// A name under a symbol: a little smaller, on at most two lines.
pub const BELOW_NAME: TextStyle = TextStyle::new(12.5, Weight::Regular, 15.0, 2);

/// Where a line's top is for its baseline to be at `baseline`, as the prototype places it.
fn top_for_baseline(baseline: f64, style: TextStyle) -> f64 {
    baseline - (style.line_height - style.size) / 2.0 - style.size * 0.8
}

/// An element's name laid out: its lines, their style, where the first one's top is, and
/// the middle they're centred on, from the element's top-left corner.
#[derive(Debug, Clone, PartialEq)]
pub struct NameLayout {
    pub lines: Vec<String>,
    pub style: TextStyle,
    pub top: f64,
    pub center: f64,
}

/// The name's lines and where they go: across the top of one holding others, under a small
/// symbol, in a grouping symbol's tab, else centred, clear of the corner symbol or inside the
/// symbol. A junction shows none.
pub fn name_lines(
    figure: ArchimateFigure,
    width: f64,
    height: f64,
    label: &str,
    measure: &dyn MeasureText,
) -> NameLayout {
    let none = NameLayout {
        lines: Vec::new(),
        style: NAME,
        top: 0.0,
        center: width / 2.0,
    };
    if figure.shape.is_junction() || label.trim().is_empty() {
        return none;
    }
    let symbol = match figure.shape {
        ArchimateShape::Symbol(symbol) => Some(symbol),
        _ => None,
    };
    if symbol.is_some_and(Symbol::label_below) {
        let style = BELOW_NAME;
        let sym = symbol_height(height);
        let room = style.line_height.max(height - sym - 2.0);
        let fits = ((room / style.line_height).floor() as usize).clamp(1, 2);
        let lines = wrap_text(
            label,
            40f64.max(width - 8.0),
            style.with_max_lines(fits),
            measure,
        );
        let block = lines.len() as f64 * style.line_height;
        return NameLayout {
            lines,
            style,
            top: sym + (room - block) / 2.0,
            center: width / 2.0,
        };
    }
    if symbol == Some(Symbol::Grouping) {
        let (tw, th) = grouping_tab(width, height);
        let lines = wrap_text(label, 24f64.max(tw - 14.0), HEADER_NAME, measure);
        return NameLayout {
            lines,
            style: HEADER_NAME,
            top: top_for_baseline(th / 2.0 + HEADER_NAME.size * 0.35, HEADER_NAME),
            center: tw / 2.0,
        };
    }
    if figure.holds {
        let baseline = match symbol {
            Some(Symbol::Node) => 30.0,
            Some(Symbol::Object | Symbol::Product) => 32.0,
            Some(Symbol::Process) => 14f64.min(height * 0.2) + 18.0,
            Some(Symbol::Facility) => 36.0,
            _ => 21.0,
        };
        let side = if matches!(symbol, Some(Symbol::Component | Symbol::Node)) {
            26.0
        } else {
            ICON_SIZE + ICON_INSET + 10.0
        };
        let lines = wrap_text(label, 40f64.max(width - side * 2.0), HEADER_NAME, measure);
        return NameLayout {
            lines,
            style: HEADER_NAME,
            top: top_for_baseline(baseline, HEADER_NAME),
            center: width / 2.0,
        };
    }
    // Room either side, and clear of the top and the bottom: a strip along the top keeps
    // several lines clear of the corner symbol.
    let (mut left, mut right) = (14.0, 14.0);
    let mut clear = if height >= 72.0 { 14.0 } else { 6.0 };
    let mut bottom = 6.0;
    match figure.shape {
        ArchimateShape::Chamfered => (left, right) = (20.0, 20.0),
        ArchimateShape::Symbol(symbol) => match symbol {
            Symbol::Oval => (left, right, clear, bottom) = (24.0, 24.0, 10.0, 10.0),
            Symbol::Cloud => {
                (left, right, clear, bottom) =
                    ((width * 0.25).round(), 16.0, 10.0, (height * 0.22).round());
            }
            Symbol::Service => (left, right, clear, bottom) = (22.0, 22.0, 8.0, 8.0),
            Symbol::Role => {
                (left, right, clear, bottom) = (
                    34f64.min((width * 0.22).round()),
                    18f64.min((width * 0.12).round()),
                    8.0,
                    8.0,
                );
            }
            Symbol::Event => (left, right, clear, bottom) = (24.0, 22.0, 8.0, 8.0),
            Symbol::ValueStream => (left, right, clear, bottom) = (28.0, 22.0, 8.0, 8.0),
            Symbol::Process => {
                let step = 14f64.min(height * 0.2);
                (left, right, clear, bottom) = (
                    10.0,
                    36f64.min((width * 0.26).round()),
                    step + 2.0,
                    step + 2.0,
                );
            }
            Symbol::Function => {
                (left, right, clear, bottom) = (
                    12.0,
                    12.0,
                    20f64.min(height * 0.28),
                    14f64.min(height * 0.18),
                );
            }
            Symbol::Object | Symbol::Product => (clear, bottom) = (18f64.min(height * 0.24), 6.0),
            Symbol::Component => (left, right, clear) = (22.0, 10.0, 8.0),
            Symbol::Node => (left, right, clear) = (10.0, 20.0, 18f64.min(height * 0.24)),
            Symbol::Device => (clear, bottom) = (6.0, 18f64.min(height * 0.24)),
            Symbol::Facility => (clear, bottom) = (22f64.min(height * 0.28), 6.0),
            Symbol::Artifact => (left, right, clear) = (10.0, 22.0, 10.0),
            Symbol::Deliverable => (clear, bottom) = (8.0, 16f64.min(height * 0.2)),
            _ => {}
        },
        _ => {}
    }
    let room = NAME.line_height.max(height - clear - bottom);
    let fits = ((room / NAME.line_height).floor() as usize).clamp(1, 4);
    let lines = wrap_text(
        label,
        40f64.max(width - left - right),
        NAME.with_max_lines(fits),
        measure,
    );
    let block = lines.len() as f64 * NAME.line_height;
    NameLayout {
        lines,
        style: NAME,
        top: clear + (room - block) / 2.0,
        center: left + (width - left - right) / 2.0,
    }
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
    let mut nodes: Vec<Node> = outline_parts(figure.shape, rect.width, rect.height, width)
        .into_iter()
        .map(|part| {
            let fill = match part.fill {
                PartFill::Fill => outline_fill.clone(),
                PartFill::Solid => border.clone(),
                PartFill::None => "none".to_owned(),
            };
            Node::path(
                part.d,
                Paint {
                    dash: part.dashed.then_some((6.0, 4.0)),
                    ..Paint::fill_stroke(fill, border.clone(), width)
                },
            )
        })
        .collect();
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
    let name = name_lines(figure, rect.width, rect.height, &element.label, measure);
    if !name.lines.is_empty() {
        let text = text_lines(
            &name.lines,
            name.center,
            name.top,
            name.style,
            Anchor::Middle,
        );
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
    if let ArchimateShape::Symbol(symbol) = figure.shape {
        return drawio_symbol_cell(element, figure, symbol, &geometry, parent, stroke, width);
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
    out.push_str(&letter_cell(element, figure, stroke));
    out
}

/// A symbol's draw.io cell: draw.io's own ArchiMate 3 symbol where it has one, with its name
/// under the small ones.
fn drawio_symbol_cell(
    element: &LookElement,
    figure: ArchimateFigure,
    symbol: Symbol,
    geometry: &str,
    parent: &str,
    stroke: &str,
    width: f64,
) -> String {
    let look = &element.look;
    let mut style = Style::new()
        .set("html", 1)
        .set("outlineConnect", 0)
        .set("whiteSpace", "wrap");
    let archimate = |name: &str| format!("mxgraph.archimate3.{name}");
    style = match symbol {
        Symbol::Grouping => style
            .set("shape", archimate("grouping"))
            .set("dashed", 1)
            .set("dashPattern", "6 4")
            .set("verticalAlign", "top")
            .set("align", "left")
            .set("spacingTop", 4)
            .set("spacingLeft", 8),
        Symbol::Oval => style.set("ellipse", 1),
        Symbol::Cloud => style.set("shape", "cloud"),
        Symbol::Service => style.set("rounded", 1).set("arcSize", 50),
        Symbol::Artifact => style.set("shape", "note").set("size", 16),
        Symbol::Deliverable => style.set("shape", "document"),
        _ => {
            let name = match symbol {
                Symbol::Event => "event",
                Symbol::ValueStream => "valueStream",
                Symbol::Process => "process",
                Symbol::Function => "function",
                Symbol::Role => "role",
                Symbol::Object => "businessObject",
                Symbol::Product => "product",
                Symbol::Component => "component",
                Symbol::Node => "node",
                Symbol::Device => "device",
                Symbol::Facility => "facility",
                Symbol::Actor => "actor",
                Symbol::Interface => "interface",
                Symbol::Location => "location",
                Symbol::Collaboration => "collaboration",
                _ => "systemSoftware",
            };
            style.set("shape", archimate(name))
        }
    };
    if symbol.label_below() {
        style = style
            .set("verticalLabelPosition", "bottom")
            .set("verticalAlign", "top");
    }
    let style = style
        .set("fillColor", look.fill.as_deref().unwrap_or("#ffffff"))
        .set("strokeColor", stroke)
        .num("strokeWidth", width)
        .set("fontColor", look.text_color.as_deref().unwrap_or(TEXT))
        .set("fontSize", 13);
    let style = match (figure.holds, symbol) {
        (false, _) => style,
        (true, Symbol::Grouping) => style.set("container", 1).set("collapsible", 0),
        (true, _) => style
            .set("container", 1)
            .set("collapsible", 0)
            .set("verticalAlign", "top")
            .set("align", "center")
            .set("spacingTop", 4),
    };
    let mut out = cell(
        element.id.as_str(),
        &escape_xml(&escape_xml(&element.label)),
        &style.build(),
        parent,
        geometry,
    );
    out.push_str(&letter_cell(element, figure, stroke));
    out
}

/// The cell of an element's domain letter, inside it, after a line break; nothing without one.
fn letter_cell(element: &LookElement, figure: ArchimateFigure, stroke: &str) -> String {
    let mut out = String::new();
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
    pub marks: Vec<(&'static str, bool)>,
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
        let mut marks = Vec::new();
        let mut x1 = 2.0;
        let mut x2 = 42.0;
        match start {
            Some(RelationEnd::DiamondOpen | RelationEnd::DiamondFilled) => {
                marks.push((
                    "M1.5 7 L6.75 3.5 L12 7 L6.75 10.5 Z",
                    start == Some(RelationEnd::DiamondFilled),
                ));
                x1 = 12.0;
            }
            Some(RelationEnd::Dot) => {
                marks.push(("M1.9 7 A2.6 2.6 0 1 0 7.1 7 A2.6 2.6 0 1 0 1.9 7 Z", true));
                x1 = 7.0;
            }
            Some(RelationEnd::OpenArrow) => {
                marks.push(("M9 3.2 L2.5 7 L9 10.8", false));
                x1 = 3.0;
            }
            _ => {}
        }
        let start_marks = marks.len();
        match end {
            Some(RelationEnd::TriangleFilled) => {
                marks.push(("M33.5 3.2 L42.5 7 L33.5 10.8 Z", true));
                x2 = 33.5;
            }
            Some(RelationEnd::TriangleOpen) => {
                marks.push(("M33 2.8 L42.5 7 L33 11.2 Z", false));
                x2 = 33.0;
            }
            Some(RelationEnd::OpenArrow) => {
                marks.push(("M35 3.2 L42 7 L35 10.8", false));
                x2 = 41.5;
            }
            Some(RelationEnd::HalfArrow) => marks.push(("M35 3.2 L42 7", false)),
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
        let mark = |&(d, solid): &(&str, bool)| {
            Node::path(
                d,
                Paint::fill_stroke(
                    if solid {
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
    /// The "many" end of a conceptual relationship between two entities: a solid dot, larger
    /// than an assignment's, centred on the line's end, on its element's border.
    ManyDot,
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
        }
    }

    /// draw.io's size for it, where it's drawn larger than draw.io's own: realization's and
    /// specialization's open triangles, serving's open arrowhead, and an entity's dot.
    pub const fn drawio_size(self) -> Option<u8> {
        match self {
            Self::TriangleOpen => Some(12),
            Self::OpenArrow | Self::ManyDot => Some(10),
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
        }
    }
}

/// `value` to two decimal places, as a radius is written.
fn hundredths(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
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
    fn the_link_mark_moves_clear_of_the_corner_symbol_and_symbol_lines() {
        use crate::look::{LINK_MARK_SIZE, link_mark_corner};
        let rect = Rect::new(100.0, 50.0, 160.0, 80.0);
        // A box with no symbol keeps the usual top-right corner.
        assert_eq!(
            link_mark_at(ArchimateShape::Square, rect, false),
            link_mark_corner(rect)
        );
        // One with a symbol there has it in the bottom-right corner, a motivation box's further
        // in, clear of its cut corner.
        let boxed = link_mark_at(ArchimateShape::Square, rect, true);
        assert_eq!(boxed, Point::new(242.0, 112.0));
        let cut = link_mark_at(ArchimateShape::Chamfered, rect, true);
        assert!(cut.x < boxed.x && cut.y < boxed.y);
        assert!(cut.x + LINK_MARK_SIZE < rect.right() && cut.y + LINK_MARK_SIZE < rect.bottom());
        // Below an object's band and a node's top face, under the grouping's tab's top.
        let object = link_mark_at(ArchimateShape::Symbol(Symbol::Object), rect, false);
        assert!(object.y >= rect.y + 15f64.min(80.0 * 0.22));
        let node = link_mark_at(ArchimateShape::Symbol(Symbol::Node), rect, false);
        assert!(node.y >= rect.y + 14.0 && node.x + LINK_MARK_SIZE <= rect.right() - 14.0);
        let group = link_mark_at(ArchimateShape::Symbol(Symbol::Grouping), rect, false);
        assert!(group.y + LINK_MARK_SIZE <= rect.y + grouping_tab(160.0, 80.0).1);
        // An artifact's folded corner leaves it the bottom right.
        assert_eq!(
            link_mark_at(ArchimateShape::Symbol(Symbol::Artifact), rect, false),
            boxed
        );
    }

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

    const SYMBOLS: [Symbol; 22] = [
        Symbol::Grouping,
        Symbol::Oval,
        Symbol::Cloud,
        Symbol::Service,
        Symbol::Event,
        Symbol::ValueStream,
        Symbol::Process,
        Symbol::Function,
        Symbol::Role,
        Symbol::Object,
        Symbol::Product,
        Symbol::Component,
        Symbol::Node,
        Symbol::Device,
        Symbol::Facility,
        Symbol::Artifact,
        Symbol::Deliverable,
        Symbol::Actor,
        Symbol::Interface,
        Symbol::Location,
        Symbol::Collaboration,
        Symbol::SystemSoftware,
    ];

    #[test]
    fn symbols_are_drawn_inside_their_box() {
        for symbol in SYMBOLS {
            let parts = outline_parts(ArchimateShape::Symbol(symbol), 160.0, 80.0, 2.0);
            assert!(!parts.is_empty(), "{symbol:?}");
            for part in &parts {
                // Every number in the path is within the box (arc radii included), but for
                // the cloud's curves, whose control points reach a little past it.
                for v in part
                    .d
                    .split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
                    .filter_map(|t| t.parse::<f64>().ok())
                {
                    assert!((-1.0..=164.0).contains(&v), "{symbol:?}: {}", part.d);
                }
            }
        }
        // A grouping symbol is a dashed frame with a tab, filled with nothing.
        let grouping = outline_parts(ArchimateShape::Symbol(Symbol::Grouping), 280.0, 180.0, 2.0);
        assert!(
            grouping
                .iter()
                .all(|p| p.dashed && p.fill == PartFill::None)
        );
        // A location's pin has a solid dot.
        let pin = outline_parts(ArchimateShape::Symbol(Symbol::Location), 160.0, 80.0, 2.0);
        assert_eq!(pin[1].fill, PartFill::Solid);
    }

    #[test]
    fn a_name_goes_under_a_small_symbol_and_in_a_groupings_tab() {
        let figure = |symbol: Symbol, holds: bool| ArchimateFigure {
            shape: ArchimateShape::Symbol(symbol),
            icon: None,
            letter: None,
            holds,
            app_type: "actor",
        };
        let actor = name_lines(
            figure(Symbol::Actor, false),
            160.0,
            80.0,
            "Customer",
            &EstimateText,
        );
        assert_eq!(actor.style, BELOW_NAME);
        assert!(actor.top >= symbol_height(80.0), "{actor:?}");
        let grouping = name_lines(
            figure(Symbol::Grouping, true),
            280.0,
            180.0,
            "Sales",
            &EstimateText,
        );
        let (tab, _) = grouping_tab(280.0, 180.0);
        assert_eq!(grouping.center, tab / 2.0);
        // A role's name is centred right of its round end.
        let role = name_lines(
            figure(Symbol::Role, false),
            160.0,
            80.0,
            "Clerk",
            &EstimateText,
        );
        assert!(role.center > 80.0, "{role:?}");
    }

    #[test]
    fn a_line_preview_stops_short_of_its_ends() {
        let assignment = LinePreview::new(
            None,
            Some(RelationEnd::Dot),
            Some(RelationEnd::TriangleFilled),
        );
        assert_eq!(assignment.line(LinePreview::WIDTH), "M7 7 H33.5");
        // Shorter, the line stops sooner, and its end's shape moves in with it.
        assert_eq!(assignment.line(30.0), "M7 7 H19.5");
        let short = assignment.nodes("#000000", 1.5, 30.0);
        assert!(matches!(
            short.last(),
            Some(Node::Group { translate: Some(t), .. }) if t.x == -14.0
        ));
        assert_eq!(
            assignment.marks.iter().map(|m| m.1).collect::<Vec<_>>(),
            [true, true]
        );
        let read = LinePreview::new(Some((1.5, 2.5)), Some(RelationEnd::OpenArrow), None);
        assert_eq!(read.line(LinePreview::WIDTH), "M3 7 H42");
        assert_eq!(read.nodes("#000000", 1.5, LinePreview::WIDTH).len(), 2);
    }

    #[test]
    fn ends_meet_an_oval_and_a_process_shaft() {
        let rect = Rect::new(0.0, 0.0, 200.0, 100.0);
        // Towards the oval's top right, on its edge rather than its box's corner.
        let on_oval = edge_point(
            ArchimateShape::Symbol(Symbol::Oval),
            rect,
            Side::Right,
            Point::new(200.0, 0.0),
        );
        let (dx, dy) = ((on_oval.x - 100.0) / 100.0, (on_oval.y - 50.0) / 50.0);
        assert!((dx.hypot(dy) - 1.0).abs() < 0.01, "{on_oval:?}");
        // From above, onto a process's shaft, below its arrowhead's top.
        assert_eq!(
            edge_point(
                ArchimateShape::Symbol(Symbol::Process),
                rect,
                Side::Top,
                Point::new(50.0, 0.0),
            ),
            Point::new(50.0, 14.0)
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
        let NameLayout { lines, top, .. } =
            name_lines(figure, 160.0, 80.0, "Server", &EstimateText);
        assert_eq!(lines, ["Server"]);
        // Centred below the strip kept clear for the symbol.
        assert!((top - (14.0 + (60.0 - 17.0) / 2.0)).abs() < 1e-9);
        let holding = ArchimateFigure {
            holds: true,
            ..figure
        };
        let NameLayout {
            lines, style, top, ..
        } = name_lines(holding, 300.0, 200.0, "Server", &EstimateText);
        assert_eq!((lines.len(), style.max_lines), (1, 1));
        assert!(top < 14.0);
        let junction = ArchimateFigure {
            shape: ArchimateShape::JunctionAnd,
            ..figure
        };
        assert!(
            name_lines(junction, 20.0, 20.0, "J", &EstimateText)
                .lines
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
