//! Whole-symbol outlines and edge geometry for ArchiMate 4 elements drawn as symbols.

use crate::geometry::{Point, Rect, round2};
use crate::routing::Side;
use crate::text::{TextStyle, Weight};

use super::{ArchimateShape, PartFill, n, outline};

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
pub(super) fn symbol_height(height: f64) -> f64 {
    24f64.max(if height >= 72.0 {
        height - 34.0
    } else {
        (height * 0.54).round()
    })
}

/// A grouping symbol's tab, in an element `width` by `height`.
pub(super) fn grouping_tab(width: f64, height: f64) -> (f64, f64) {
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
pub(super) fn symbol_parts(symbol: Symbol, width: f64, height: f64, line: f64) -> Vec<OutlinePart> {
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

/// Where an arrow end at `point` on `side` of a symbol at `rect` is drawn: on an oval, clear of
/// a service's round ends, on a component's body past its tabs, on a cloud past its bubbles, on
/// a process's shaft, or on a grouping's frame beside its tab.
pub(super) fn symbol_edge_point(symbol: Symbol, rect: Rect, side: Side, point: Point) -> Point {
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
