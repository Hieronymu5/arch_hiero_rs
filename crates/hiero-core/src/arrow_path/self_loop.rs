//! An arrow from an element to itself: a loop round one of its corners, such as an employee
//! table's manager or a state's retry.

use crate::geometry::{Point, Rect};
use crate::routing::Side;

use super::{ArrowGeometry, ArrowRoute, BaseRoute, Bendable, Routing, anchor_point_on_rect};

/// How far a loop goes out from its corner, and each next round of four one more.
const REACH: f64 = 30.0;
const STEP: f64 = 14.0;
/// How far from the corner it meets the element's top or bottom, and its side.
const ALONG: f64 = 30.0;
const SIDE: f64 = 14.0;

/// The corners an element's loops take in turn, each with its two sides.
const CORNERS: [(Side, Side); 4] = [
    (Side::Top, Side::Right),
    (Side::Bottom, Side::Right),
    (Side::Top, Side::Left),
    (Side::Bottom, Side::Left),
];

/// `geometry` without the corners it was built through: those it goes round by itself aren't
/// ones the user can drag or remove.
#[must_use]
pub fn of_its_own_accord(mut geometry: ArrowGeometry) -> ArrowGeometry {
    geometry.vertices.clear();
    geometry.segment_spans.fill(0);
    geometry
}

/// An arrow from the element at `rect` to itself, the `index`th of the element's: a loop round
/// one of its corners. It's elbowed unless it's curved, as a straight line would run under the
/// element.
///
/// Also returns the corner it goes round, unless it has corners set by hand.
pub fn self_loop(route: &ArrowRoute, rect: Rect, index: usize) -> (Bendable, Option<Point>) {
    let (across, side) = CORNERS[index % CORNERS.len()];
    let reach = REACH + STEP * (index / CORNERS.len()) as f64;
    let (edge_x, out_x) = if side == Side::Right {
        (rect.right(), 1.0)
    } else {
        (rect.x, -1.0)
    };
    let (edge_y, out_y) = if across == Side::Top {
        (rect.y, -1.0)
    } else {
        (rect.bottom(), 1.0)
    };
    let (from, from_side) = route.source_anchor.map_or(
        (Point::new(edge_x - out_x * ALONG, edge_y), across),
        |anchor| anchor_point_on_rect(rect, anchor),
    );
    let (to, to_side) = route.target_anchor.map_or(
        (Point::new(edge_x, edge_y - out_y * SIDE), side),
        |anchor| anchor_point_on_rect(rect, anchor),
    );
    let base = BaseRoute {
        from,
        from_side,
        to,
        to_side,
        context: None,
    };
    let routing = if route.routing == Routing::Curved {
        Routing::Curved
    } else {
        Routing::Elbow
    };
    let corner = route
        .vertices
        .is_empty()
        .then(|| Point::new(edge_x + out_x * reach, edge_y + out_y * reach));
    let mut geometry = match corner {
        Some(corner) => of_its_own_accord(base.geometry(routing, &[corner])),
        None => base.geometry(routing, &route.vertices),
    };
    geometry.pinned = route.source_anchor.is_some() || route.target_anchor.is_some();
    (Bendable { geometry, base }, corner)
}
