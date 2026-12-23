//! How an ArchiMate 4 diagram is drawn: each element in its domain's colour and its aspect's
//! outline, with its symbol in its corner, and each relationship in its line style with the
//! ends ArchiMate gives its kind.

use std::collections::{BTreeMap, BTreeSet};

use hiero_core::archimate::{ArchimateFigure, ArchimateShape, edge_point};
use hiero_core::arrow_path::{AnchorContext, Bendable, End, point_along_polyline};
use hiero_core::engine::{Conn, Engine, LabelPart, Laid};
use hiero_core::export::drawio::{DrawioArrow, Heading, diagram_to_drawio};
use hiero_core::geometry::{Point, Rect, round2};
use hiero_core::look::{
    ArrowJoin, ArrowLook, DiagramColors, Look, LookElement, Shape, draw_diagram,
};
use hiero_core::model::{ConnectionId, ElementId};
use hiero_core::routing::{ConnectionEnds, Side, route_connections_centred};
use hiero_core::scene::Scene;

use crate::model::{Archimate, ArchimateKind, LINES, LineStyle};
use crate::rules::DOMAIN_LETTERS;

/// The colours the shared drawing code takes: black lines, as ArchiMate draws them.
pub fn colors() -> DiagramColors {
    DiagramColors {
        borders: LINES.into(),
        lines: LINES.into(),
        ..DiagramColors::default()
    }
}

/// How an element looks: lighter while it holds others, and with its domain's letter in its
/// corner when `letters`. A junction has none.
pub fn look_of(element: &Laid<Archimate>, holds: bool, letters: bool) -> LookElement {
    let kind = element.el.kind;
    let colors = kind.colors();
    let shape = kind.drawn_shape(&element.el.props, holds);
    let figure = ArchimateFigure {
        shape,
        icon: kind
            .icon()
            .filter(|_| !matches!(shape, ArchimateShape::Symbol(_))),
        letter: (letters && kind != ArchimateKind::Junction).then(|| kind.domain().letter()),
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
pub fn looks(eng: &Engine<Archimate>, layout: &[Laid<Archimate>]) -> Vec<LookElement> {
    let letters = eng.settings().flag(DOMAIN_LETTERS);
    let parents: BTreeSet<&ElementId> = layout
        .iter()
        .filter_map(|e| e.el.parent_id.as_ref())
        .collect();
    layout
        .iter()
        .map(|e| look_of(e, parents.contains(e.id()), letters))
        .collect()
}

/// Where a relationship's end at `point` on `side` of `element` is drawn: on a junction's
/// circle, or clear of a motivation element's cut corners.
fn on_outline(element: Option<&Laid<Archimate>>, side: Side, point: Point) -> Point {
    match element {
        // A symbol whose name is under it isn't drawn as one while holding others, but its
        // ends then meet its box as they would the symbol's.
        Some(e) => edge_point(
            e.el.kind.drawn_shape(&e.el.props, false),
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

/// Every relationship: between its elements' facing sides, or, for one on another
/// relationship, from its element to the middle of that one's line, so the two meet in a T.
pub fn drawn_arrows(eng: &Engine<Archimate>, layout: &[Laid<Archimate>]) -> Vec<DrawnArrow> {
    let rects: std::collections::HashMap<ElementId, Rect> =
        layout.iter().map(|e| (e.el.id.clone(), e.rect)).collect();
    let by_id: BTreeMap<&ElementId, &Laid<Archimate>> =
        layout.iter().map(|e| (&e.el.id, e)).collect();
    let between_elements =
        |c: &&Conn<Archimate>| by_id.contains_key(&c.source_id) && by_id.contains_key(&c.target_id);
    let ends: Vec<ConnectionEnds> = eng
        .connections()
        .iter()
        .filter(between_elements)
        .map(|c| ConnectionEnds {
            id: c.id.clone(),
            source_id: c.source_id.clone(),
            target_id: c.target_id.clone(),
            manual_offset: None,
        })
        .collect();
    let routes = route_connections_centred(&rects, &ends, &std::collections::HashSet::new());
    let mut drawn: BTreeMap<String, DrawnArrow> = BTreeMap::new();
    for c in eng.connections().iter().filter(between_elements) {
        let Some(route) = routes.get(&c.id) else {
            continue;
        };
        let (s, t) = (by_id[&c.source_id], by_id[&c.target_id]);
        let context = {
            let (s, t) = (s.clone(), t.clone());
            AnchorContext::new(s.rect, t.rect).resolving(move |which, side, point| {
                on_outline(Some(if which == End::From { &s } else { &t }), side, point)
            })
        };
        let bend = Bendable::new(
            (
                on_outline(Some(s), route.from_side, route.from),
                route.from_side,
            ),
            (on_outline(Some(t), route.to_side, route.to), route.to_side),
            Some(context),
            &eng.route_of(c),
        );
        drawn.insert(c.id.0.clone(), drawn_arrow(eng, c, bend));
    }
    // Then those on another relationship, which has its line by now.
    for c in eng.connections() {
        if drawn.contains_key(&c.id.0) {
            continue;
        }
        let line = |id: &ElementId| drawn.get(&id.0).map(|d| d.bend.geometry.polyline.clone());
        let (source, target) = (by_id.get(&c.source_id), by_id.get(&c.target_id));
        let bend = match (source, target, line(&c.source_id), line(&c.target_id)) {
            (Some(element), None, None, Some(on)) => {
                let at = anchor_on_line(&on);
                let (from, from_side) = element_anchor(element, at);
                let to_side = side_toward(at, from);
                Bendable::new((from, from_side), (at, to_side), None, &eng.route_of(c))
            }
            (None, Some(element), Some(on), None) => {
                let at = anchor_on_line(&on);
                let (to, to_side) = element_anchor(element, at);
                let from_side = side_toward(at, to);
                Bendable::new((at, from_side), (to, to_side), None, &eng.route_of(c))
            }
            _ => continue,
        };
        drawn.insert(c.id.0.clone(), drawn_arrow(eng, c, bend));
    }
    eng.connections()
        .iter()
        .filter_map(|c| drawn.remove(&c.id.0))
        .collect()
}

/// A relationship as drawn along `bend`.
fn drawn_arrow(eng: &Engine<Archimate>, c: &Conn<Archimate>, bend: Bendable) -> DrawnArrow {
    let (style, start, end) = c.props.visual();
    DrawnArrow {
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
            end_texts: (
                c.props.source_multiplicity.clone(),
                c.props.target_multiplicity.clone(),
            ),
            join: Some(ArrowJoin::new(
                &c.id,
                &c.source_id,
                &c.target_id,
                format!(
                    "{:?} {:?} {}",
                    c.props.relation_type, c.props.access_type, c.props.directed
                ),
            )),
            ..ArrowLook::default()
        },
        bend,
    }
}

/// Where a relationship ends on the line through `points`: halfway along it, wherever the
/// relationship's element is.
pub fn anchor_on_line(points: &[Point]) -> Point {
    let p = point_along_polyline(points, 0.5);
    Point::new(round2(p.x), round2(p.y))
}

/// The side of a point on a line that faces `toward`.
fn side_toward(at: Point, toward: Point) -> Side {
    let (dx, dy) = (toward.x - at.x, toward.y - at.y);
    if dx.abs() >= dy.abs() {
        if dx >= 0.0 { Side::Right } else { Side::Left }
    } else if dy >= 0.0 {
        Side::Bottom
    } else {
        Side::Top
    }
}

/// Where a line from `element`'s centre toward `toward` leaves its outline, and the side.
fn element_anchor(element: &Laid<Archimate>, toward: Point) -> (Point, Side) {
    let r = element.rect;
    let c = r.center();
    let (dx, dy) = (toward.x - c.x, toward.y - c.y);
    if dx.hypot(dy) < 0.5 {
        return (Point::new(r.right(), c.y), Side::Right);
    }
    let tx = if dx.abs() > 1e-6 {
        r.width / 2.0 / dx.abs()
    } else {
        f64::INFINITY
    };
    let ty = if dy.abs() > 1e-6 {
        r.height / 2.0 / dy.abs()
    } else {
        f64::INFINITY
    };
    let t = tx.min(ty);
    let side = if tx <= ty {
        if dx >= 0.0 { Side::Right } else { Side::Left }
    } else if dy >= 0.0 {
        Side::Bottom
    } else {
        Side::Top
    };
    let raw = Point::new(round2(c.x + dx * t), round2(c.y + dy * t));
    (on_outline(Some(element), side, raw), side)
}

/// The diagram drawn from `layout`, such as the engine's, or one being dragged.
pub fn scene_of(eng: &Engine<Archimate>, layout: &[Laid<Archimate>]) -> Scene {
    let elements = looks(eng, layout);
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
    let elements = looks(eng, eng.layout());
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
                { "id": "r1", "sourceId": "n", "targetId": "a", "relationType": "serving",
                  "sourceMultiplicity": "1", "targetMultiplicity": "0..*" },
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
    fn a_relationship_on_another_meets_its_line_in_a_t() {
        let engine = |dx: f64| {
            Engine::<Archimate>::new(
                serde_json::from_value(serde_json::json!([
                    { "id": "a", "kind": "process", "label": "A", "x": 0, "y": 0 },
                    { "id": "b", "kind": "process", "label": "B", "x": 400, "y": 0 },
                    { "id": "d", "kind": "business-object", "label": "D", "x": dx, "y": 200 },
                ]))
                .unwrap(),
                serde_json::from_value(serde_json::json!([
                    { "id": "f", "sourceId": "a", "targetId": "b", "relationType": "flow" },
                    { "id": "x", "sourceId": "d", "targetId": "f" },
                ]))
                .unwrap(),
                NoColors {},
            )
            .with_measure(&ESTIMATE)
        };
        let e = engine(200.0);
        let arrows = drawn_arrows(&e, e.layout());
        let x = &arrows.iter().find(|a| a.id.as_str() == "x").unwrap().look;
        // Straight up from D's top to the flow's line, at y 40.
        assert_eq!(
            (x.from, x.to),
            (Point::new(280.0, 200.0), Point::new(280.0, 40.0))
        );
        // D off to one side still meets the flow halfway along it.
        let e = engine(400.0);
        let arrows = drawn_arrows(&e, e.layout());
        let x = &arrows.iter().find(|a| a.id.as_str() == "x").unwrap().look;
        assert_eq!(x.to, Point::new(280.0, 40.0));
        let drawio = to_drawio(&e, "Test", None);
        assert!(drawio.contains(r#"as="targetPoint""#), "{drawio}");
        assert!(drawio.contains(r#"edge="1" parent="1" source="d">"#));
    }

    #[test]
    fn an_element_is_drawn_as_its_symbol_when_asked_and_able() {
        let shape_of = |kind: &str, holds: bool| {
            let e = Engine::<Archimate>::new(
                serde_json::from_value(serde_json::json!([
                    { "id": "x", "kind": kind, "notation": "symbol", "label": "X",
                      "x": 0, "y": 0, "width": 300, "height": 200 },
                    { "id": "in", "kind": "artifact", "label": "In",
                      "parentId": if holds { "x" } else { "" }, "x": 40, "y": 80 },
                ]))
                .unwrap(),
                Vec::new(),
                NoColors {},
            )
            .with_measure(&ESTIMATE);
            let x = e.layout().iter().find(|l| l.id().as_str() == "x").unwrap();
            let look = look_of(x, holds, false);
            let Shape::Archimate(figure) = look.look.shape else {
                panic!("not ArchiMate");
            };
            (figure.shape, figure.icon)
        };
        assert_eq!(
            shape_of("node", true),
            (
                ArchimateShape::Symbol(hiero_core::archimate::Symbol::Node),
                None
            )
        );
        // An actor's stick figure can't hold anything: holding, it's a box with its symbol.
        assert_eq!(
            shape_of("business-actor", false).0,
            ArchimateShape::Symbol(hiero_core::archimate::Symbol::Actor)
        );
        let (shape, icon) = shape_of("business-actor", true);
        assert_eq!(shape, ArchimateShape::Square);
        assert!(icon.is_some());
        // A kind without a symbol keeps its box.
        assert_eq!(shape_of("goal", false).0, ArchimateShape::Chamfered);
    }

    #[test]
    fn domain_letters_show_only_when_the_diagram_asks() {
        let mut e = engine();
        let letter = |e: &Engine<Archimate>| scene_to_svg("Test", &scene(e)).contains(">T</text>");
        assert!(!letter(&e));
        let mut fields = std::collections::BTreeMap::new();
        fields.insert(DOMAIN_LETTERS.to_owned(), serde_json::Value::Bool(true));
        e.set_settings(hiero_core::engine::DiagramSettings {
            subtype: None,
            fields,
        });
        let svg = scene_to_svg("Test", &scene(&e));
        assert!(letter(&e), "{svg}");
        assert!(svg.contains(">M</text>") && svg.contains(">A</text>"));
        assert!(to_drawio(&e, "Test", None).contains(r#"id="n-domain-letter" value="T""#));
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
        // Multiplicities beside each end, below the level line.
        assert!(svg.contains(">0..*</text>"));
        assert!(
            drawio.contains(r#"id="r1-mult-source" value="1""#),
            "{drawio}"
        );
        assert!(drawio.contains(r#"id="r1-mult-target" value="0..*""#));
    }
}
