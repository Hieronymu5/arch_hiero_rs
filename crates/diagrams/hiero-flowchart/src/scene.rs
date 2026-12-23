//! How a flowchart is drawn: each element in its shape and colour, and arrows as solid lines
//! for the flow, dashed for data, and dotted without a head for a note's link, each ending on
//! its elements' outlines.

use std::collections::{HashMap, HashSet};

use hiero_core::arrow_path::{AnchorContext, Bendable, End};
use hiero_core::engine::{Engine, Laid};
use hiero_core::export::drawio::{DrawioArrow, Heading, diagram_to_drawio};
use hiero_core::geometry::{Point, Rect};
use hiero_core::look::{
    ArrowJoin, ArrowLook, DiagramColors, Look, LookElement, NameAt, Shape, draw_diagram,
};
use hiero_core::model::{ConnectionId, ElementId};
use hiero_core::routing::{ConnectionEnds, Side, route_connections_centred};
use hiero_core::scene::Scene;

use crate::lanes::is_vertical;
use crate::model::{Flowchart, FlowchartKind, LANE_ALTERNATE, NameAlign};

/// The colour of arrows, the same as in every other type.
pub const LINES: &str = hiero_core::look::ARROWS;

/// The colours the shared drawing code takes. Elements set their own; these are for arrows.
pub fn colors() -> DiagramColors {
    DiagramColors {
        borders: LINES.into(),
        lines: LINES.into(),
        ..DiagramColors::default()
    }
}

/// How an element looks. `alternate` gives a lane the second of the two lane fills.
pub fn look_of(element: &Laid<Flowchart>, alternate: bool) -> LookElement {
    let kind = element.el.kind;
    let colors = element.el.props.colors_of(kind);
    let look = match kind.shape() {
        Some(shape) => Look {
            fill: Some(colors.fill.into()),
            border_color: Some(colors.border.into()),
            ..Look::new(Shape::Flow(shape))
        },
        // A pool's fill shows only in its header, as its lanes cover the rest.
        None => Look {
            fill: Some(if alternate {
                LANE_ALTERNATE.into()
            } else {
                colors.fill.into()
            }),
            border_color: Some(colors.border.into()),
            name_at: match element.el.props.name_align {
                None => NameAt::TopLeft,
                Some(NameAlign::Center) => NameAt::TopMiddle,
                Some(NameAlign::Right) => NameAt::TopRight,
            },
            // A pool's name in the middle of its header; a lane's just under its top.
            name_band: (kind == FlowchartKind::Pool).then_some(element.header),
            square: true,
            ..Look::new(Shape::Container)
        },
    };
    LookElement {
        id: element.el.id.clone(),
        parent_id: element.el.parent_id.clone(),
        label: element.el.label.clone(),
        description: None,
        look,
        rect: element.rect,
    }
}

/// Every element's look, every other lane in each pool in the second lane fill.
pub fn looks(layout: &[Laid<Flowchart>]) -> Vec<LookElement> {
    let alternate: HashSet<&ElementId> = layout
        .iter()
        .filter(|e| e.el.kind == FlowchartKind::Pool)
        .flat_map(|pool| {
            let vertical = is_vertical(&pool.el);
            let mut lanes: Vec<&Laid<Flowchart>> = layout
                .iter()
                .filter(|l| l.el.parent_id.as_ref() == Some(pool.id()))
                .collect();
            lanes.sort_by(|a, b| {
                let at = |r: Rect| if vertical { r.x } else { r.y };
                at(a.rect)
                    .partial_cmp(&at(b.rect))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            lanes.into_iter().skip(1).step_by(2).map(Laid::id)
        })
        .collect();
    layout
        .iter()
        .map(|e| look_of(e, alternate.contains(e.id())))
        .collect()
}

/// Where an arrow end at `point` on `side` of `element` is drawn: on its shape's outline.
fn on_outline(element: Option<&Laid<Flowchart>>, side: Side, point: Point) -> Point {
    match element.and_then(|e| Some((e, e.el.kind.shape()?))) {
        Some((e, shape)) => shape.edge_point(e.rect, side, point),
        None => point,
    }
}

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

/// Every arrow, between its elements' facing sides, and at a decision's points.
pub fn drawn_arrows(eng: &Engine<Flowchart>, layout: &[Laid<Flowchart>]) -> Vec<DrawnArrow> {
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
    // A decision's arrows meet the points of its diamond, in the middle of its sides.
    let decisions: HashSet<ElementId> = layout
        .iter()
        .filter(|e| e.el.kind == FlowchartKind::Decision)
        .map(|e| e.el.id.clone())
        .collect();
    let routes = route_connections_centred(&rects, &ends, &decisions);
    let by_id: HashMap<&ElementId, &Laid<Flowchart>> =
        layout.iter().map(|e| (&e.el.id, e)).collect();
    eng.connections()
        .iter()
        .filter_map(|c| {
            let route = routes.get(&c.id)?;
            let source = by_id.get(&c.source_id).copied();
            let target = by_id.get(&c.target_id).copied();
            let kinds = [source, target].map(|e| e.map(|e| e.el.kind));
            let annotation = kinds.contains(&Some(FlowchartKind::Note));
            let data = kinds.iter().flatten().any(|k| k.is_data());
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
            Some(DrawnArrow {
                id: c.id.clone(),
                source_id: c.source_id.clone(),
                target_id: c.target_id.clone(),
                look: ArrowLook {
                    from: bend.geometry.from,
                    to: bend.geometry.to,
                    dashed: data && !annotation,
                    annotation,
                    label: c.props.label.clone(),
                    geometry: bend.shown(),
                    join: Some(ArrowJoin::new(
                        &c.id,
                        &c.source_id,
                        &c.target_id,
                        format!("{data} {annotation}"),
                    )),
                    ..ArrowLook::default()
                },
                bend,
            })
        })
        .collect()
}

/// The diagram drawn from `layout`, such as the engine's, or one being dragged.
pub fn scene_of(eng: &Engine<Flowchart>, layout: &[Laid<Flowchart>]) -> Scene {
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

/// The diagram as it's stored, drawn.
pub fn scene(eng: &Engine<Flowchart>) -> Scene {
    scene_of(eng, eng.layout())
}

/// The diagram as a draw.io file, with `heading` above it.
pub fn to_drawio(eng: &Engine<Flowchart>, title: &str, heading: Option<&Heading>) -> String {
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

    fn engine() -> Engine<Flowchart> {
        Engine::<Flowchart>::new(
            serde_json::from_value(serde_json::json!([
                { "id": "s", "kind": "start", "label": "Order placed", "x": 0, "y": 0 },
                { "id": "d", "kind": "decision", "label": "In stock?", "x": 0, "y": 200 },
                { "id": "p", "kind": "process", "label": "Ship order", "x": 400, "y": 220 },
                { "id": "e", "kind": "end", "label": "Done", "x": 400, "y": 400 },
                { "id": "db", "kind": "data-store", "label": "Stock", "x": 0, "y": 400 },
                { "id": "n", "kind": "note", "label": "Ships daily", "x": 800, "y": 200 },
            ]))
            .unwrap(),
            serde_json::from_value(serde_json::json!([
                { "id": "a1", "sourceId": "s", "targetId": "d" },
                { "id": "a2", "sourceId": "d", "targetId": "p", "label": "Yes" },
                { "id": "a3", "sourceId": "p", "targetId": "e" },
                { "id": "a4", "sourceId": "db", "targetId": "d" },
                { "id": "a5", "sourceId": "n", "targetId": "p" },
            ]))
            .unwrap(),
            NoColors {},
        )
        .with_measure(&ESTIMATE)
    }

    #[test]
    fn arrows_look_like_what_they_join() {
        let e = engine();
        let arrows = drawn_arrows(&e, e.layout());
        let look = |id: &str| &arrows.iter().find(|a| a.id.as_str() == id).unwrap().look;
        assert!(!look("a1").dashed && !look("a1").annotation);
        assert!(look("a4").dashed);
        assert!(look("a5").annotation && !look("a5").dashed);
        assert_eq!(look("a2").label.as_deref(), Some("Yes"));
        // Down from the start's flat bottom onto the diamond's top point.
        assert_eq!(look("a1").from, Point::new(80.0, 40.0));
        assert_eq!(look("a1").to, Point::new(80.0, 200.0));
        // Centred level with each other, out of the diamond's right point.
        assert_eq!(look("a2").from, Point::new(160.0, 260.0));
    }

    #[test]
    fn draws_each_kind_in_its_colour() {
        let svg = scene_to_svg("Test", &scene(&engine()));
        // The start green, the end red, the decision amber, all with the same lines.
        assert!(
            svg.contains(r##"fill="#d5e8d4" stroke="#356b24" stroke-width="1.5""##),
            "{svg}"
        );
        assert!(svg.contains(r##"fill="#f8cecc" stroke="#9c3530" stroke-width="1.5""##));
        assert!(svg.contains(r##"fill="#fff2cc" stroke="#9a7210""##));
        assert!(svg.contains(">In stock?</text>"));
        assert!(svg.contains(">Yes</text>"));
        // The note's link is dotted, with no head.
        assert!(svg.contains(r#"stroke-dasharray="2 4""#));
    }

    #[test]
    fn a_pools_name_is_centred_in_its_header_and_a_lanes_is_not() {
        let e = Engine::<Flowchart>::new(
            serde_json::from_value(serde_json::json!([
                { "id": "p", "kind": "pool", "label": "Orders", "x": 0, "y": 0,
                  "width": 800, "height": 300 },
                { "id": "l", "kind": "lane", "label": "Shop", "parentId": "p", "x": 0, "y": 40,
                  "width": 800, "height": 260 },
            ]))
            .unwrap(),
            Vec::new(),
            NoColors {},
        )
        .with_measure(&ESTIMATE);
        let looks = looks(e.layout());
        let band = |id: &str| {
            looks
                .iter()
                .find(|l| l.id.as_str() == id)
                .unwrap()
                .look
                .name_band
        };
        assert_eq!(band("p"), Some(40.0));
        assert_eq!(band("l"), None);
        // Its 26 px line sits 7 px down its 40 px header (its baseline at 26), while the lane's
        // is 4 px under its top (at 40 + 23), in the SVG and in draw.io.
        let svg = scene_to_svg("Test", &scene(&e));
        assert!(svg.contains(r#"<text x="10" y="26""#), "{svg}");
        assert!(svg.contains(r#"<text x="10" y="63""#), "{svg}");
        let xml = to_drawio(&e, "Test", None);
        assert!(xml.contains("spacingTop=5"), "{xml}");
    }

    #[test]
    fn a_title_can_be_centred_or_right_aligned() {
        let e = Engine::<Flowchart>::new(
            serde_json::from_value(serde_json::json!([
                { "id": "p", "kind": "pool", "label": "Orders", "x": 0, "y": 0,
                  "width": 800, "height": 300, "nameAlign": "center" },
                { "id": "l", "kind": "lane", "label": "Shop", "parentId": "p", "x": 0, "y": 40,
                  "width": 800, "height": 260, "nameAlign": "right" },
            ]))
            .unwrap(),
            Vec::new(),
            NoColors {},
        )
        .with_measure(&ESTIMATE);
        // The pool's still in the middle of its header, the lane's just under its top.
        let svg = scene_to_svg("Test", &scene(&e));
        assert!(
            svg.contains(r#"<text x="400" y="26" text-anchor="middle""#),
            "{svg}"
        );
        assert!(
            svg.contains(r#"<text x="790" y="63" text-anchor="end""#),
            "{svg}"
        );
        let xml = to_drawio(&e, "Test", None);
        assert!(xml.contains("align=right;spacingRight=10"), "{xml}");
    }

    #[test]
    fn exports_to_drawio() {
        let xml = to_drawio(&engine(), "Test", None);
        assert!(xml.contains("shape=rhombus;perimeter=rhombusPerimeter"));
        assert!(xml.contains("shape=cylinder3"));
        assert!(xml.contains("endArrow=none"));
        assert!(xml.contains(r#"value="Yes""#));
    }
}
