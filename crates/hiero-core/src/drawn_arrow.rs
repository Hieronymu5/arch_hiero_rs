//! Arrows as diagram types draw them: what every type does to route its arrows, bend them on
//! its elements' outlines, and draw them with its elements.

use std::collections::HashMap;

use crate::arrow_path::{AnchorContext, Bendable, End};
use crate::engine::{Conn, DiagramType, Engine, Laid};
use crate::geometry::{Point, Rect};
use crate::look::{ArrowLook, DiagramColors, LookElement, draw_diagram};
use crate::model::{Connection, ConnectionId, ElementId};
use crate::routing::{ConnectionEnds, Route, Side};
use crate::scene::Scene;

/// An arrow as it's drawn.
#[derive(Debug, Clone)]
pub struct DrawnArrow {
    pub id: ConnectionId,
    pub source_id: ElementId,
    pub target_id: ElementId,
    pub look: ArrowLook,
    /// Its line, and its ends as routed without corners, for bending it.
    pub bend: Bendable,
}

impl DrawnArrow {
    /// `connection` drawn along `bend`, looking as `look` says but for where it runs.
    pub fn new<A>(connection: &Connection<A>, bend: Bendable, look: ArrowLook) -> Self {
        Self {
            id: connection.id.clone(),
            source_id: connection.source_id.clone(),
            target_id: connection.target_id.clone(),
            look: ArrowLook {
                from: bend.geometry.from,
                to: bend.geometry.to,
                geometry: bend.shown(),
                ..look
            },
            bend,
        }
    }

    /// The arrow as `engine_to_drawio` takes it.
    pub fn exported(self) -> (ConnectionId, (ElementId, ElementId), ArrowLook) {
        (self.id, (self.source_id, self.target_id), self.look)
    }
}

/// Each element's area, by its id.
pub fn rects_of<T: DiagramType>(layout: &[Laid<T>]) -> HashMap<ElementId, Rect> {
    layout.iter().map(|e| (e.el.id.clone(), e.rect)).collect()
}

/// What `connections` join, to route them, none placed by hand.
pub fn ends_of<'a, A: 'a>(
    connections: impl IntoIterator<Item = &'a Connection<A>>,
) -> Vec<ConnectionEnds> {
    connections
        .into_iter()
        .map(|c| ConnectionEnds {
            id: c.id.clone(),
            source_id: c.source_id.clone(),
            target_id: c.target_id.clone(),
            manual_offset: None,
        })
        .collect()
}

/// `connection`'s line along `route` or through its own corners, each end drawn where
/// `on_outline` puts a point on that side of its element.
pub fn bend_on_outlines<T: DiagramType>(
    eng: &Engine<T>,
    connection: &Conn<T>,
    route: &Route,
    (source, target): (Option<&Laid<T>>, Option<&Laid<T>>),
    on_outline: fn(Option<&Laid<T>>, Side, Point) -> Point,
) -> Bendable
where
    Laid<T>: Send + Sync,
{
    let context = source.zip(target).map(|(s, t)| {
        let (s, t) = (s.clone(), t.clone());
        AnchorContext::new(s.rect, t.rect).resolving(move |which, side, point| {
            on_outline(Some(if which == End::From { &s } else { &t }), side, point)
        })
    });
    Bendable::new(
        (
            on_outline(source, route.from_side, route.from),
            route.from_side,
        ),
        (on_outline(target, route.to_side, route.to), route.to_side),
        context,
        &eng.route_of(connection),
    )
}

/// The diagram drawn: `elements`, and those of `arrows` that show.
pub fn draw_with_arrows<T: DiagramType>(
    eng: &Engine<T>,
    elements: &[LookElement],
    arrows: impl IntoIterator<Item = (ConnectionId, ArrowLook)>,
    colors: &DiagramColors,
) -> Scene {
    let arrows: Vec<ArrowLook> = arrows
        .into_iter()
        .filter(|(id, _)| eng.draws_arrow(id))
        .map(|(_, look)| look)
        .collect();
    draw_diagram(elements, &arrows, eng.measure(), colors, eng.line_weight())
}
