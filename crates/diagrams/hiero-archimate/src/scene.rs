//! How an ArchiMate 4 diagram is drawn: each element in its domain's colour and its aspect's
//! outline, with its symbol in its corner, and each relationship in its line style with the
//! ends ArchiMate gives its kind.

use std::collections::{BTreeMap, BTreeSet};

use hiero_core::archimate::{ArchimateFigure, edge_point};
use hiero_core::arrow_path::{AnchorContext, Bendable, End};
use hiero_core::engine::{Engine, LabelPart, Laid};
use hiero_core::export::drawio::{DrawioArrow, Heading, diagram_to_drawio};
use hiero_core::geometry::{Point, Rect};
use hiero_core::look::{ArrowLook, DiagramColors, Look, LookElement, Shape, draw_diagram};
use hiero_core::model::{ConnectionId, ElementId};
use hiero_core::routing::{ConnectionEnds, Side, route_connections_centred};
use hiero_core::scene::Scene;

use crate::model::{Archimate, LINES, LineStyle};

/// The colours the shared drawing code takes: black lines, as ArchiMate draws them.
pub fn colors() -> DiagramColors {
    DiagramColors {
        borders: LINES.into(),
        lines: LINES.into(),
        ..DiagramColors::default()
    }
}

/// How an element looks: lighter while it holds others.
pub fn look_of(element: &Laid<Archimate>, holds: bool) -> LookElement {
    let kind = element.el.kind;
    let colors = kind.colors();
    let figure = ArchimateFigure {
        shape: kind.shape(element.el.props.junction_type),
        icon: kind.icon(),
        letter: None,
        holds,
        app_type: kind.drawio_app_type(),
    };
    LookElement {
        id: element.el.id.clone(),
        parent_id: element.el.parent_id.clone(),
        label: element.el.label.clone(),
        description: None,
        look: Look {
            fill: Some(
                if holds {
                    colors.container_fill
                } else {
                    colors.fill
                }
                .into(),
            ),
            border_color: Some(colors.border.into()),
            ..Look::new(Shape::Archimate(figure))
        },
        rect: element.rect,
    }
}

/// Every element's look.
pub fn looks(layout: &[Laid<Archimate>]) -> Vec<LookElement> {
    let parents: BTreeSet<&ElementId> = layout
        .iter()
        .filter_map(|e| e.el.parent_id.as_ref())
        .collect();
    layout
        .iter()
        .map(|e| look_of(e, parents.contains(e.id())))
        .collect()
}

/// Where a relationship's end at `point` on `side` of `element` is drawn: on a junction's
/// circle, or clear of a motivation element's cut corners.
fn on_outline(element: Option<&Laid<Archimate>>, side: Side, point: Point) -> Point {
    match element {
        Some(e) => edge_point(
            e.el.kind.shape(e.el.props.junction_type),
            e.rect,
            side,
            point,
        ),
        None => point,
    }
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
}

/// Every relationship, between its elements' facing sides.
pub fn drawn_arrows(eng: &Engine<Archimate>, layout: &[Laid<Archimate>]) -> Vec<DrawnArrow> {
    let rects: std::collections::HashMap<ElementId, Rect> =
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
    let routes = route_connections_centred(&rects, &ends, &std::collections::HashSet::new());
    let by_id: BTreeMap<&ElementId, &Laid<Archimate>> =
        layout.iter().map(|e| (&e.el.id, e)).collect();
    eng.connections()
        .iter()
        .filter_map(|c| {
            let route = routes.get(&c.id)?;
            let source = by_id.get(&c.source_id).copied();
            let target = by_id.get(&c.target_id).copied();
            let context = match (source, target) {
                (Some(s), Some(t)) => {
                    let (s, t) = ((*s).clone(), (*t).clone());
                    Some(
                        AnchorContext::new(s.rect, t.rect).resolving(move |which, side, point| {
                            on_outline(Some(if which == End::From { &s } else { &t }), side, point)
                        }),
                    )
                }
                _ => None,
            };
            let bend = Bendable::new(
                (
                    on_outline(source, route.from_side, route.from),
                    route.from_side,
                ),
                (on_outline(target, route.to_side, route.to), route.to_side),
                context,
                &eng.route_of(c),
            );
            let (style, start, end) = c.props.visual();
            Some(DrawnArrow {
                id: c.id.clone(),
                source_id: c.source_id.clone(),
                target_id: c.target_id.clone(),
                look: ArrowLook {
                    from: bend.geometry.from,
                    to: bend.geometry.to,
                    dashed: style == LineStyle::Dashed,
                    dotted: style == LineStyle::Dotted,
                    label: c.props.shown_label(),
                    label_position: Some(eng.label_position_of(c, LabelPart::Label).unwrap_or(50)),
                    geometry: bend.shown(),
                    ends: Some((start, end)),
                    ..ArrowLook::default()
                },
                bend,
            })
        })
        .collect()
}

/// The diagram drawn from `layout`, such as the engine's, or one being dragged.
pub fn scene_of(eng: &Engine<Archimate>, layout: &[Laid<Archimate>]) -> Scene {
    let elements = looks(layout);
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

pub fn scene(eng: &Engine<Archimate>) -> Scene {
    scene_of(eng, eng.layout())
}

/// The diagram as a draw.io file, in draw.io's own ArchiMate 3 shapes.
pub fn to_drawio(eng: &Engine<Archimate>, title: &str, heading: Option<&Heading>) -> String {
    let elements = looks(eng.layout());
    let arrows: Vec<DrawioArrow> = drawn_arrows(eng, eng.layout())
        .into_iter()
        .map(|a| DrawioArrow {
            id: a.id,
            source_id: a.source_id,
            target_id: a.target_id,
            label_lines: a
                .look
                .label
                .as_deref()
                .map(|l| hiero_core::look::arrow_label_lines(l, eng.measure()))
                .unwrap_or_default(),
            look: a.look,
        })
        .collect();
    diagram_to_drawio(
        title,
        &elements,
        &arrows,
        heading,
        None,
        &colors(),
        eng.line_weight(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use hiero_core::export::svg::scene_to_svg;
    use hiero_core::model::NoColors;
    use hiero_core::text::EstimateText;

    static ESTIMATE: EstimateText = EstimateText;

    fn engine() -> Engine<Archimate> {
        Engine::<Archimate>::new(
            serde_json::from_value(serde_json::json!([
                { "id": "n", "kind": "node", "label": "Server", "x": 0, "y": 0,
                  "width": 300, "height": 200 },
                { "id": "s", "kind": "system-software", "label": "Postgres", "parentId": "n",
                  "x": 40, "y": 80 },
                { "id": "a", "kind": "application-component", "label": "Portal",
                  "x": 500, "y": 0 },
                { "id": "g", "kind": "goal", "label": "Grow", "x": 500, "y": 300 },
                { "id": "j", "kind": "junction", "junctionType": "or", "label": "J",
                  "x": 900, "y": 30 },
            ]))
            .unwrap(),
            serde_json::from_value(serde_json::json!([
                { "id": "r1", "sourceId": "n", "targetId": "a", "relationType": "serving" },
                { "id": "r2", "sourceId": "a", "targetId": "g", "relationType": "realization",
                  "label": "helps" },
                { "id": "r3", "sourceId": "a", "targetId": "j", "relationType": "composition" },
            ]))
            .unwrap(),
            NoColors {},
        )
        .with_measure(&ESTIMATE)
    }

    #[test]
    fn elements_take_their_domains_colours_and_holding_lightens_them() {
        let svg = scene_to_svg("Test", &scene(&engine()));
        // The node holds Postgres, so it's the lighter technology green; Postgres the darker.
        assert!(
            svg.contains(r##"fill="#e2eddc" stroke="#000000""##),
            "{svg}"
        );
        assert!(svg.contains(r##"fill="#c1d8b2" stroke="#000000""##));
        assert!(svg.contains(r##"fill="#b6cfd8""##));
        assert!(svg.contains(r##"fill="#cdbbd9""##));
        // An Or junction is an open dot.
        assert!(svg.contains(r##"fill="#ffffff" stroke="#000000""##));
        assert!(svg.contains(">Postgres</text>"));
        assert!(!svg.contains(">J</text>"));
    }

    #[test]
    fn relationships_have_the_ends_and_lines_of_their_kind() {
        let e = engine();
        let arrows = drawn_arrows(&e, e.layout());
        let look = |id: &str| &arrows.iter().find(|a| a.id.as_str() == id).unwrap().look;
        assert!(!look("r1").dashed && !look("r1").dotted);
        assert!(look("r2").dashed);
        assert_eq!(look("r2").label.as_deref(), Some("helps"));
        // Into the junction's circle, from its left.
        assert_eq!(look("r3").to, Point::new(900.0, 40.0));
        let svg = scene_to_svg("Test", &scene(&e));
        // No usual arrowheads: each end is drawn as a shape of its own.
        assert!(!svg.contains("marker-end"), "{svg}");
        let drawio = to_drawio(&e, "Test", None);
        assert!(drawio.contains("endArrow=none;endFill=0"), "{drawio}");
        assert!(drawio.contains("startArrow=diamondThin;startFill=1"));
        assert!(
            drawio.contains("shape=mxgraph.archimate3.application;appType=node;archiType=square")
        );
        assert!(drawio.contains("appType=goal;archiType=oct"));
    }
}
