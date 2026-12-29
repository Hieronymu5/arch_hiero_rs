//! The firewalls on a zone's edge, where arrows from outside it come in.

use hiero_core::arrow_path::entry_into_polyline;
use hiero_core::color::{black_or_white, border_for};
use hiero_core::engine::{Engine, Laid};
use hiero_core::figures::PhysicalFigure;
use hiero_core::geometry::{Point, Rect};
use hiero_core::look::{Look, LookElement, Shape};
use hiero_core::model::{ConnectionId, ElementId};

use super::{DrawnArrow, entry_point, within};
use crate::model::{Physical, PhysicalKind};

/// Where arrows cross into zones that have a firewall: each arrow from outside such a zone,
/// including a line that points both ways, at the point it enters. A line from one such zone
/// into another crosses both at the same point.
pub(super) fn firewall_points(
    eng: &Engine<Physical>,
    layout: &[Laid<Physical>],
    arrows: &[DrawnArrow],
) -> Vec<(ConnectionId, Point)> {
    let mut points = Vec::new();
    for zone in layout
        .iter()
        .filter(|z| z.el.kind.has_firewall() && z.el.props.firewall)
    {
        let zone_id = &zone.el.id;
        for arrow in arrows {
            let source_in = within(eng, &arrow.source_id, zone_id);
            let target_in = within(eng, &arrow.target_id, zone_id);
            let ends = match (source_in, target_in) {
                (false, true) => Some(false),
                (true, false) if arrow.reverse.is_some() => Some(true),
                _ => None,
            };
            let mut polyline = arrow.look.polyline();
            let at = ends.and_then(|reversed| {
                if reversed {
                    polyline.reverse();
                }
                match polyline.as_slice() {
                    [outside, inside] => entry_point(zone.rect, *outside, *inside),
                    _ => entry_into_polyline(&polyline, zone.rect).map(|e| e.point),
                }
            });
            if let Some(at) = at {
                points.push((arrow.id.clone(), at));
            }
        }
    }
    points
}

/// The area of a zone's firewall, two bricks tall, centred on `at`.
pub(super) fn firewall_rect(at: Point) -> Rect {
    let size = PhysicalFigure::LowFirewall.size();
    Rect::new(
        at.x - size.width / 2.0,
        at.y - size.height / 2.0,
        size.width,
        size.height,
    )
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
    let mut points: Vec<(ConnectionId, Point)> = Vec::new();
    for (id, at) in firewall_points(eng, layout, arrows) {
        if !points.iter().any(|(_, p)| p.distance(at) < 1.0) {
            points.push((id, at));
        }
    }
    points
        .into_iter()
        .map(|(id, at)| LookElement {
            id: ElementId::from(format!("{id}-firewall-{}-{}", at.x.round(), at.y.round())),
            parent_id: None,
            label: String::new(),
            description: None,
            look: Look {
                detail_color: Some(black_or_white(&fill).to_owned()),
                // Bordered and detailed in a shade of its fill, as a firewall element is.
                border_color: Some(border_for(&fill)),
                fill: Some(fill.clone()),
                on_top: true,
                ..Look::new(Shape::Physical(PhysicalFigure::LowFirewall))
            },
            rect: firewall_rect(at),
        })
        .collect()
}
