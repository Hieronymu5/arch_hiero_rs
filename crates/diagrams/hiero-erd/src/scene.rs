//! How an entity relationship diagram is drawn: tables with their attributes in rows, and
//! relationships with a crow's foot at each end, looping round a table's corner when they join
//! it to itself.

use std::collections::{BTreeMap, HashMap};

use hiero_core::arrow_path::{
    AnchorContext, ArrowGeometry, BaseRoute, Bendable, Routing, anchor_point_on_rect,
    build_arrow_geometry,
};
use hiero_core::arrow_style::RelationEnd;
use hiero_core::engine::{Conn, Engine, LabelPart, Laid};
use hiero_core::geometry::{Point, Rect};
use hiero_core::look::{ArrowLook, DiagramColors, Look, LookElement, Shape, TEXT, draw_diagram};
use hiero_core::model::{ConnectionId, ElementId};
use hiero_core::routing::{ConnectionEnds, Route, Side, route_connections};
use hiero_core::scene::Scene;

use crate::model::{Erd, Relationship};

/// The colours the shared drawing code takes: relationships in the diagram's ink.
pub fn colors() -> DiagramColors {
    DiagramColors {
        lines: TEXT.into(),
        ..DiagramColors::default()
    }
}

/// How a table or view looks.
pub fn look_of(element: &Laid<Erd>) -> LookElement {
    let kind = element.el.kind;
    let colors = kind.colors();
    LookElement {
        id: element.el.id.clone(),
        parent_id: None,
        label: element.el.label.clone(),
        description: None,
        look: Look {
            fill: Some(colors.fill.into()),
            border_color: Some(colors.border.into()),
            dashed: kind.is_dashed(),
            attributes: element.el.props.attributes.clone(),
            ..Look::new(Shape::Table)
        },
        rect: element.rect,
    }
}

/// `geometry` without the corners it was built through: those it goes round by itself aren't
/// ones the user can drag or remove.
fn of_its_own_accord(mut geometry: ArrowGeometry) -> ArrowGeometry {
    geometry.vertices.clear();
    geometry.segment_spans.fill(0);
    geometry
}

/// How far a table's relationship to itself goes out from its corner, and each next round of
/// four one more.
const LOOP_REACH: f64 = 30.0;
const LOOP_STEP: f64 = 14.0;
/// How far from the corner it meets the table's top or bottom, and its side.
const LOOP_ALONG: f64 = 30.0;
const LOOP_SIDE: f64 = 14.0;

/// The corners a table's relationships to itself take in turn, each with its two sides.
const LOOP_CORNERS: [(Side, Side); 4] = [
    (Side::Top, Side::Right),
    (Side::Bottom, Side::Right),
    (Side::Top, Side::Left),
    (Side::Bottom, Side::Left),
];

/// A relationship from a table to itself, such as an employee's manager: a loop round one of
/// its corners, the `index`th of the table's. It always has corners, as a straight line would
/// run under the table.
///
/// Also returns the corner it goes round, unless it has corners set by hand.
fn self_relationship(arrow: &Relationship, table: Rect, index: usize) -> (Bendable, Option<Point>) {
    let (across, side) = LOOP_CORNERS[index % LOOP_CORNERS.len()];
    let reach = LOOP_REACH + LOOP_STEP * (index / LOOP_CORNERS.len()) as f64;
    let (edge_x, out_x) = if side == Side::Right {
        (table.right(), 1.0)
    } else {
        (table.x, -1.0)
    };
    let (edge_y, out_y) = if across == Side::Top {
        (table.y, -1.0)
    } else {
        (table.bottom(), 1.0)
    };
    let (from, from_side) = arrow.source_anchor.map_or(
        (Point::new(edge_x - out_x * LOOP_ALONG, edge_y), across),
        |anchor| anchor_point_on_rect(table, anchor),
    );
    let (to, to_side) = arrow.target_anchor.map_or(
        (Point::new(edge_x, edge_y - out_y * LOOP_SIDE), side),
        |anchor| anchor_point_on_rect(table, anchor),
    );
    let base = BaseRoute {
        from,
        from_side,
        to,
        to_side,
        context: None,
    };
    let routing = if arrow.routing == Routing::Curved {
        Routing::Curved
    } else {
        Routing::Elbow
    };
    let corner = arrow
        .vertices
        .is_empty()
        .then(|| Point::new(edge_x + out_x * reach, edge_y + out_y * reach));
    let mut geometry = match corner {
        Some(corner) => of_its_own_accord(base.geometry(routing, &[corner])),
        None => base.geometry(routing, &arrow.vertices),
    };
    geometry.pinned = arrow.source_anchor.is_some() || arrow.target_anchor.is_some();
    (Bendable { geometry, base }, corner)
}

/// How far apart the bends of relationships between the same two tables are: room for text.
const BEND_GAP: f64 = 26.0;

/// One of the relationships between two tables: where it leaves the table with the lesser id,
/// and where it meets the other.
struct Between<'a> {
    id: &'a ConnectionId,
    start: Point,
    end: Point,
}

/// `value`'s sign, with none for zero.
fn sign(value: f64) -> f64 {
    if value == 0.0 { 0.0 } else { value.signum() }
}

/// Where each relationship that shares its two tables with others crosses from one to the
/// other, so they don't run over each other between them. The one that's furthest the way they
/// go turns first, so they don't cross either. Only for relationships with corners of their own
/// accord, from facing sides; the rest are left out.
fn parallel_bends<'a>(
    connections: &'a [Conn<Erd>],
    routes: &HashMap<ConnectionId, Route>,
) -> HashMap<&'a ConnectionId, Point> {
    // By the two tables, whichever way each runs, and whether they run up and down.
    let mut pairs: BTreeMap<(&ElementId, &ElementId), (bool, Vec<Between>)> = BTreeMap::new();
    for c in connections {
        let arrow = &c.props;
        let Some(route) = routes.get(&c.id) else {
            continue;
        };
        if arrow.routing != Routing::Elbow
            || !arrow.vertices.is_empty()
            || arrow.source_anchor.is_some()
            || arrow.target_anchor.is_some()
        {
            continue;
        }
        let up_and_down = !route.from_side.is_vertical();
        let across = if up_and_down {
            route.to.x - route.from.x
        } else {
            route.to.y - route.from.y
        };
        if route.to_side != route.from_side.opposite() || across.abs() < 1.0 {
            continue;
        }
        let (pair, start, end) = if c.source_id < c.target_id {
            ((&c.source_id, &c.target_id), route.from, route.to)
        } else {
            ((&c.target_id, &c.source_id), route.to, route.from)
        };
        let lines = &mut pairs.entry(pair).or_insert((up_and_down, Vec::new())).1;
        lines.push(Between {
            id: &c.id,
            start,
            end,
        });
    }
    let mut bends = HashMap::new();
    for (up_and_down, mut lines) in pairs.into_values().filter(|(_, l)| l.len() > 1) {
        // Along the way from one table to the other, and across it.
        let along = |p: Point| if up_and_down { p.y } else { p.x };
        let across = |p: Point| if up_and_down { p.x } else { p.y };
        lines.sort_by(|a, b| across(a.start).total_cmp(&across(b.start)));
        let count = lines.len() as f64;
        for (i, Between { id, start, end }) in lines.into_iter().enumerate() {
            let length = along(end) - along(start);
            let gap = BEND_GAP.min(length.abs() / (count + 1.0));
            let turn = sign(across(end) - across(start)) * sign(length);
            let shift = turn * (i as f64 - (count - 1.0) / 2.0) * gap;
            let middle = Point::new(f64::midpoint(start.x, end.x), f64::midpoint(start.y, end.y));
            let bend = if up_and_down {
                Point::new(middle.x, middle.y - shift)
            } else {
                Point::new(middle.x - shift, middle.y)
            };
            bends.insert(id, bend);
        }
    }
    bends
}

/// A relationship as it's drawn.
#[derive(Debug, Clone)]
pub struct DrawnArrow {
    pub id: ConnectionId,
    pub source_id: ElementId,
    pub target_id: ElementId,
    pub look: ArrowLook,
    /// Its line, and its ends as routed without corners, for bending it.
    pub bend: Bendable,
    /// The corner a table's relationship to itself goes round of its own accord.
    pub corner: Option<Point>,
}

/// Every relationship whose tables are laid out.
pub fn drawn_arrows(eng: &Engine<Erd>, layout: &[Laid<Erd>]) -> Vec<DrawnArrow> {
    let rects: HashMap<ElementId, Rect> =
        layout.iter().map(|e| (e.el.id.clone(), e.rect)).collect();
    let ends: Vec<ConnectionEnds> = eng
        .connections()
        .iter()
        .map(|c| ConnectionEnds {
            id: c.id.clone(),
            source_id: c.source_id.clone(),
            target_id: c.target_id.clone(),
            manual_offset: None,
        })
        .collect();
    let routes = route_connections(&rects, &ends);
    let bends = parallel_bends(eng.connections(), &routes);
    let mut loops: HashMap<&ElementId, usize> = HashMap::new();
    eng.connections()
        .iter()
        .filter_map(|c| {
            let (source, target) = (*rects.get(&c.source_id)?, *rects.get(&c.target_id)?);
            if c.source_id == c.target_id {
                let index = loops.entry(&c.source_id).or_default();
                let (bend, corner) = self_relationship(&c.props, source, *index);
                *index += 1;
                return Some(DrawnArrow {
                    corner,
                    ..drawn_arrow(eng, c, bend)
                });
            }
            let route = routes.get(&c.id)?;
            let mut bend = Bendable::new(
                (route.from, route.from_side),
                (route.to, route.to_side),
                Some(AnchorContext::new(source, target)),
                &eng.route_of(c),
            );
            // Not while it's being bent by hand.
            if let Some(at) = bends.get(&c.id).filter(|_| !eng.route_of(c).is_shaped()) {
                bend.geometry = of_its_own_accord(build_arrow_geometry(
                    route.from,
                    route.from_side,
                    route.to,
                    route.to_side,
                    Routing::Elbow,
                    &[*at],
                    None,
                ));
            }
            Some(drawn_arrow(eng, c, bend))
        })
        .collect()
}

/// A relationship as drawn along `bend`.
fn drawn_arrow(eng: &Engine<Erd>, c: &Conn<Erd>, bend: Bendable) -> DrawnArrow {
    let foot = |cardinality| Some(RelationEnd::CrowsFoot(cardinality));
    DrawnArrow {
        id: c.id.clone(),
        source_id: c.source_id.clone(),
        target_id: c.target_id.clone(),
        look: ArrowLook {
            from: bend.geometry.from,
            to: bend.geometry.to,
            label: c.props.label.clone(),
            label_position: Some(eng.label_position_of(c, LabelPart::Label).unwrap_or(50)),
            geometry: bend.shown(),
            ends: Some((
                foot(c.props.source_cardinality),
                foot(c.props.target_cardinality),
            )),
            ..ArrowLook::default()
        },
        bend,
        corner: None,
    }
}

/// The diagram drawn from `layout`, such as the engine's, or one being dragged.
pub fn scene_of(eng: &Engine<Erd>, layout: &[Laid<Erd>]) -> Scene {
    let elements: Vec<LookElement> = layout.iter().map(look_of).collect();
    let arrows: Vec<ArrowLook> = drawn_arrows(eng, layout)
        .into_iter()
        .filter(|a| eng.draws_arrow(&a.id))
        .map(|a| a.look)
        .collect();
    draw_diagram(
        &elements,
        &arrows,
        eng.measure(),
        &colors(),
        eng.line_weight(),
    )
}

pub fn scene(eng: &Engine<Erd>) -> Scene {
    scene_of(eng, eng.layout())
}

#[cfg(test)]
mod tests;
