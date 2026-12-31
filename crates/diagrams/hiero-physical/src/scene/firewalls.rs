//! The firewalls on a zone's edge, where arrows from outside it come in.

use hiero_core::arrow_path::entry_into_polyline;
use hiero_core::color::{black_or_white, border_for};
use hiero_core::engine::{Engine, Laid};
use hiero_core::figures::PhysicalFigure;
use hiero_core::geometry::{Point, Rect};
use hiero_core::look::{Look, LookElement, Shape};
use hiero_core::model::{ConnectionId, ElementId};
use hiero_core::routing::Side;

use super::{DrawnArrow, entry_point, within};
use crate::model::{Physical, PhysicalKind};

/// Where an arrow crosses into a zone that has a firewall.
pub(super) struct FirewallPoint {
    pub arrow: ConnectionId,
    pub at: Point,
    /// Whether it's on the zone's left or right edge, so its firewall stands upright.
    pub upright: bool,
}

impl FirewallPoint {
    const fn figure(&self) -> PhysicalFigure {
        if self.upright {
            PhysicalFigure::UprightFirewall
        } else {
            PhysicalFigure::LowFirewall
        }
    }

    /// The area of its firewall, centred on it.
    pub fn rect(&self) -> Rect {
        let size = self.figure().size();
        Rect::new(
            self.at.x - size.width / 2.0,
            self.at.y - size.height / 2.0,
            size.width,
            size.height,
        )
    }
}

/// Whether `at`, on an edge of `rect`, is on its left or right one, and not at a corner.
fn on_a_side(rect: Rect, at: Point) -> bool {
    let near = |a: f64, b: f64| (a - b).abs() < 1e-3;
    (near(at.x, rect.x) || near(at.x, rect.right()))
        && !near(at.y, rect.y)
        && !near(at.y, rect.bottom())
}

/// Where arrows cross into zones that have a firewall: each arrow from outside such a zone,
/// including a line that points both ways, at the point it enters. A line from one such zone
/// into another crosses both at the same point.
pub(super) fn firewall_points(
    eng: &Engine<Physical>,
    layout: &[Laid<Physical>],
    arrows: &[DrawnArrow],
) -> Vec<FirewallPoint> {
    let mut points = Vec::new();
    for zone in layout
        .iter()
        .filter(|z| z.el.kind.has_firewall() && z.el.props.firewall)
    {
        for arrow in arrows {
            let source_in = within(eng, &arrow.source_id, zone);
            let target_in = within(eng, &arrow.target_id, zone);
            let ends = match (source_in, target_in) {
                (false, true) => Some(false),
                (true, false) if arrow.reverse.is_some() => Some(true),
                _ => None,
            };
            let mut polyline = arrow.look.polyline();
            let entry = ends.and_then(|reversed| {
                if reversed {
                    polyline.reverse();
                }
                match polyline.as_slice() {
                    [outside, inside] => entry_point(zone.rect, *outside, *inside)
                        .map(|at| (at, on_a_side(zone.rect, at))),
                    _ => entry_into_polyline(&polyline, zone.rect)
                        .map(|e| (e.point, matches!(e.side, Side::Left | Side::Right))),
                }
            });
            if let Some((at, upright)) = entry {
                points.push(FirewallPoint {
                    arrow: arrow.id.clone(),
                    at,
                    upright,
                });
            }
        }
    }
    points
}

/// The firewalls on the edges of zones that have one, where arrows come in
/// ([`firewall_points`]), one at each point. They aren't elements, so they can't be selected;
/// they come and go with the zone's Firewall property.
pub fn edge_firewalls(
    eng: &Engine<Physical>,
    layout: &[Laid<Physical>],
    arrows: &[DrawnArrow],
) -> Vec<LookElement> {
    let fill = PhysicalKind::Firewall.fill().of(eng.colors()).to_owned();
    let mut points: Vec<FirewallPoint> = Vec::new();
    for point in firewall_points(eng, layout, arrows) {
        if !points.iter().any(|p| p.at.distance(point.at) < 1.0) {
            points.push(point);
        }
    }
    points
        .into_iter()
        .map(|p| LookElement {
            id: ElementId::from(format!(
                "{}-firewall-{}-{}",
                p.arrow,
                p.at.x.round(),
                p.at.y.round()
            )),
            parent_id: None,
            label: String::new(),
            description: None,
            look: Look {
                detail_color: Some(black_or_white(&fill).to_owned()),
                // Bordered and detailed in a shade of its fill, as a firewall element is.
                border_color: Some(border_for(&fill)),
                fill: Some(fill.clone()),
                on_top: true,
                ..Look::new(Shape::Physical(p.figure()))
            },
            rect: p.rect(),
        })
        .collect()
}
