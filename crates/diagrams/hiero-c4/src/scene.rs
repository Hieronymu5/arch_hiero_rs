//! How a C4 diagram is drawn: people as the actor figure with their text underneath, everything
//! else in the C4 shapes, each in its colour, and relationships as dashed black arrows with
//! their description and technology on the middle of the line.

use std::collections::HashMap;

use hiero_core::arrow_path::{AnchorContext, Bendable, End};
use hiero_core::c4::{
    C4Shape, curved_edge_point, hexagon_edge_point, person_top_point, pipe_edge_point,
};
use hiero_core::engine::{Engine, LabelPart, Laid};
use hiero_core::export::drawio::{DrawioArrow, Heading, diagram_to_drawio};
use hiero_core::geometry::{Point, Rect};
use hiero_core::look::{
    ArrowJoin, ArrowLook, Caption, DiagramColors, Look, LookElement, Shape, draw_diagram,
};
use hiero_core::model::{ConnectionId, ElementId};
use hiero_core::palette::BLUE;
use hiero_core::routing::{ConnectionEnds, Side, route_connections};
use hiero_core::scene::Scene;

use crate::model::{BorderStyle, BoundaryType, C4, C4Kind, Color, RelationshipKind};
use crate::rules::{shape_of, type_line};

/// The colour of people's outlines.
pub const LINES: &str = "#1e1e1e";

/// The colours the shared drawing code takes. C4 elements set their own; these are for the
/// people and the relationships.
pub fn colors() -> DiagramColors {
    DiagramColors {
        borders: LINES.into(),
        lines: hiero_core::look::ARROWS.into(),
        applications: BLUE.fill.into(),
        ..DiagramColors::default()
    }
}

/// The size of a name in compact mode, larger than the usual 16.
pub const COMPACT_NAME_SIZE: f64 = 22.0;

/// How much larger compact mode draws text: names, and in proportion, type lines and
/// relationships' text.
pub const COMPACT_SCALE: f64 = COMPACT_NAME_SIZE / 16.0;

/// Whether `eng`'s diagram is drawn compact: without descriptions, and its text larger. It is
/// when its Compact setting is on, and in the editor while it's zoomed out to 50% or less,
/// without changing the setting, so exports still follow the setting.
pub fn is_compact(eng: &Engine<C4>) -> bool {
    eng.settings().flag("compact") || eng.zoomed_out()
}

/// How an element looks: in its own colours, such as a Structurizr style's, else its colour's;
/// with its border dashed or dotted (a group's and an enterprise's dashed unless it says
/// otherwise); see-through; with its icon; and in compact mode, without its description and
/// with its name larger.
pub fn look_of(element: &Laid<C4>, compact: bool) -> LookElement {
    let kind = element.el.kind;
    let props = &element.el.props;
    let colors = Color::colors(props.color);
    let fill = props
        .fill_color
        .clone()
        .unwrap_or_else(|| colors.fill.into());
    let border = props
        .stroke_color
        .clone()
        .unwrap_or_else(|| colors.border.into());
    let dashed_boundary = kind == C4Kind::Boundary
        && matches!(
            props.boundary_type,
            Some(BoundaryType::Group | BoundaryType::Enterprise)
        );
    let border_style = props
        .border_style
        .or(dashed_boundary.then_some(BorderStyle::Dashed));
    let type_line = type_line(&element.el);
    LookElement {
        id: element.el.id.clone(),
        parent_id: element.el.parent_id.clone(),
        label: element.el.label.clone(),
        description: element.el.description.clone().filter(|_| !compact),
        look: Look {
            // A boundary is only a line, in its colour.
            fill: (kind != C4Kind::Boundary).then_some(fill),
            border_color: Some(border),
            text_color: props.font_color.clone(),
            dashed: border_style == Some(BorderStyle::Dashed),
            dotted: border_style == Some(BorderStyle::Dotted),
            opacity: props.opacity.map(|o| f64::from(o) / 100.0),
            icon: props.icon.clone(),
            name_size: compact.then_some(COMPACT_NAME_SIZE),
            type_line: (!type_line.is_empty()).then_some(type_line),
            ..Look::new(Shape::C4(shape_of(&element.el)))
        },
        rect: element.rect,
    }
}

/// Where an arrow end at `point` on `side` of `element` is drawn: on a service's hexagon, a
/// queue's or topic's cylinder, or the circle on a person's top, rather than the box around it.
fn on_outline(element: Option<&Laid<C4>>, side: Side, point: Point) -> Point {
    let Some(e) = element else {
        return point;
    };
    match shape_of(&e.el) {
        C4Shape::Hexagon => hexagon_edge_point(e.rect, side, point),
        C4Shape::Pipe => pipe_edge_point(e.rect, side, point),
        C4Shape::Person | C4Shape::Robot if side == Side::Top => person_top_point(e.rect, point),
        shape @ (C4Shape::Ellipse | C4Shape::Circle | C4Shape::Diamond) => {
            curved_edge_point(shape, e.rect, side, point)
        }
        _ => point,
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

/// Every relationship as a dashed line between its elements' facing sides, with its
/// description and technology on its middle.
pub fn drawn_arrows(eng: &Engine<C4>, layout: &[Laid<C4>]) -> Vec<DrawnArrow> {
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
    let dynamic = eng.settings().is_subtype("dynamic");
    let scale = if is_compact(eng) { COMPACT_SCALE } else { 1.0 };
    let by_id: HashMap<&ElementId, &Laid<C4>> = layout.iter().map(|e| (&e.el.id, e)).collect();
    eng.connections()
        .iter()
        .filter_map(|c| {
            let route = routes.get(&c.id)?;
            let source = by_id.get(&c.source_id).copied();
            let target = by_id.get(&c.target_id).copied();
            // A dynamic diagram's step shows its order before its description, as "2: Pays".
            let order = c.props.order.as_deref().filter(|_| dynamic);
            let described = match (order, c.props.description.as_deref()) {
                (Some(order), Some(d)) => Some(format!("{order}: {d}")),
                (Some(order), None) => Some(order.to_owned()),
                (None, d) => d.map(str::to_owned),
            };
            let caption =
                Caption::new(described.as_deref(), c.props.technology.as_deref()).scaled(scale);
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
                    // An asynchronous relationship is dotted, the others dashed.
                    dashed: c.props.kind != Some(RelationshipKind::Async),
                    dotted: c.props.kind == Some(RelationshipKind::Async),
                    caption: (!caption.is_empty()).then_some(caption),
                    geometry: bend.shown(),
                    label_position: eng.label_position_of(c, LabelPart::Label),
                    join: Some(ArrowJoin::new(
                        &c.id,
                        &c.source_id,
                        &c.target_id,
                        (c.props.kind == Some(RelationshipKind::Async)).to_string(),
                    )),
                    ..ArrowLook::default()
                },
                bend,
            })
        })
        .collect()
}

/// The diagram drawn from `layout`, such as the engine's, or one being dragged.
pub fn scene_of(eng: &Engine<C4>, layout: &[Laid<C4>]) -> Scene {
    let compact = is_compact(eng);
    let elements: Vec<LookElement> = layout.iter().map(|e| look_of(e, compact)).collect();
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
pub fn scene(eng: &Engine<C4>) -> Scene {
    scene_of(eng, eng.layout())
}

/// The diagram as a draw.io file, with `heading` above it.
pub fn to_drawio(eng: &Engine<C4>, title: &str, heading: Option<&Heading>) -> String {
    let compact = is_compact(eng);
    let elements: Vec<LookElement> = eng.layout().iter().map(|e| look_of(e, compact)).collect();
    let arrows: Vec<DrawioArrow> = drawn_arrows(eng, eng.layout())
        .into_iter()
        .map(|a| DrawioArrow {
            id: a.id,
            source_id: a.source_id,
            target_id: a.target_id,
            label_lines: Vec::new(),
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
    use crate::model::PERSON_SIZE;
    use hiero_core::export::svg::scene_to_svg;
    use hiero_core::model::NoColors;
    use hiero_core::text::EstimateText;

    static ESTIMATE: EstimateText = EstimateText;

    fn engine(elements: serde_json::Value, connections: serde_json::Value) -> Engine<C4> {
        Engine::<C4>::new(
            serde_json::from_value(elements).unwrap(),
            serde_json::from_value(connections).unwrap(),
            NoColors {},
        )
        .with_measure(&ESTIMATE)
    }

    #[test]
    fn a_relationships_caption_moves_along_its_line() {
        let mut e = engine(
            serde_json::json!([
                { "id": "a", "kind": "system", "label": "A", "x": 0, "y": 0 },
                { "id": "b", "kind": "system", "label": "B", "x": 600, "y": 0 },
                { "id": "c", "kind": "system", "label": "C", "x": 0, "y": 400 },
            ]),
            serde_json::json!([
                { "id": "r1", "sourceId": "a", "targetId": "b", "description": "Calls" },
                { "id": "r2", "sourceId": "a", "targetId": "c" },
            ]),
        );
        let caption = |e: &Engine<C4>| {
            let a = &drawn_arrows(e, e.layout())[0];
            (a.look.caption_at(), a.look.from, a.look.to)
        };
        let (middle, from, to) = caption(&e);
        assert_eq!(middle.x, f64::midpoint(from.x, to.x));
        let r1 = ConnectionId::from("r1");
        e.set_label_position(&r1, LabelPart::Label, Some(25));
        assert!(
            e.announcement.ends_with(": label moved to 25%."),
            "{}",
            e.announcement
        );
        let (at, ..) = caption(&e);
        assert_eq!(at.x, from.x + (to.x - from.x) / 4.0);
        // Put back on the middle, it's left out; while dragged, it's drawn where it's dragged.
        e.set_label_position(&r1, LabelPart::Label, Some(50));
        assert_eq!(e.connection(&r1).unwrap().props.label_position, None);
        e.set_label_preview(Some((r1.clone(), LabelPart::Label, 75)));
        assert_eq!(caption(&e).0.x, from.x + (to.x - from.x) * 0.75);
        assert_eq!(e.connection(&r1).unwrap().props.label_position, None);
        // One with no caption has nothing to move.
        let r2 = ConnectionId::from("r2");
        e.set_label_position(&r2, LabelPart::Label, Some(25));
        assert_eq!(e.connection(&r2).unwrap().props.label_position, None);
    }

    #[test]
    fn colours_elements_blue_green_orange_or_red() {
        let e = engine(
            serde_json::json!([
                { "id": "u", "kind": "person", "label": "Customer", "x": 40, "y": 0 },
                { "id": "v", "kind": "person", "label": "Clerk", "x": 400, "y": 0,
                  "color": "green" },
                { "id": "a", "kind": "system", "label": "Banking", "x": 0, "y": 200,
                  "description": "Lets customers bank online." },
                { "id": "b", "kind": "system", "label": "Mainframe", "x": 400, "y": 200,
                  "color": "orange" },
                { "id": "c", "kind": "system", "label": "E-mail", "x": 800, "y": 200,
                  "color": "red" },
                { "id": "d", "kind": "system", "label": "Ledger", "x": 1200, "y": 200,
                  "color": "green" },
                { "id": "x", "kind": "boundary", "label": "Shop", "x": 0, "y": 600,
                  "color": "red" },
            ]),
            serde_json::json!([
                { "id": "r1", "sourceId": "u", "targetId": "a", "description": "Views balances using" },
            ]),
        );
        let svg = scene_to_svg("Test", &scene(&e));
        for (fill, border) in [
            ("#dae8fc", "#2d5f9e"),
            ("#d5e8d4", "#356b24"),
            ("#ffe6cc", "#b46504"),
            ("#f8cecc", "#9c3530"),
        ] {
            assert!(
                svg.contains(&format!(r#"fill="{fill}" stroke="{border}""#)),
                "{fill}"
            );
        }
        assert!(svg.contains(">[Software System]</text>"));
        assert!(svg.contains(">Lets customers bank online.</text>"));
        // People's heads, in their colour, in a white circle centred on their box's top edge.
        assert!(svg.contains(r##"<circle cx="160" cy="0" r="30" fill="#ffffff""##));
        assert!(svg.contains(r##"<circle cx="160" cy="-4" r="10" fill="#dae8fc""##));
        assert!(svg.contains(r##"<circle cx="520" cy="-4" r="10" fill="#d5e8d4""##));
        // A boundary is only a line, in its colour.
        assert!(svg.contains(r##"fill="none" stroke="#9c3530""##));
        // The relationship is dashed and in the arrow colour, with its description on its middle.
        assert!(svg.contains(r##"stroke="#333333" stroke-width="2" stroke-dasharray="8 4""##));
        assert!(svg.contains(">Views balances using</text>"));
        // On a white box that hides the line under it, drawn before the text.
        let text = svg.find(">Views balances using</text>").unwrap();
        let before = &svg[..text];
        let box_at = before.rfind("<rect ").unwrap();
        assert!(before[box_at..].contains(r##"fill="#ffffff""##));
        assert!(!before[box_at..].contains("stroke="));
    }

    #[test]
    fn zoomed_out_draws_compact_without_changing_the_setting() {
        let mut e = engine(
            serde_json::json!([
                { "id": "a", "kind": "container", "label": "API", "x": 0, "y": 0 },
                { "id": "d", "kind": "container", "label": "Accounts", "x": 400, "y": 0,
                  "containerType": "database", "description": "Holds accounts." },
            ]),
            serde_json::json!([
                { "id": "r", "sourceId": "a", "targetId": "d", "description": "Reads from",
                  "technology": "SQL" },
            ]),
        );
        let caption_size = |e: &Engine<C4>| {
            drawn_arrows(e, e.layout())[0]
                .look
                .caption
                .as_ref()
                .unwrap()
                .scale
        };
        assert!(!is_compact(&e));
        assert!(scene_to_svg("Test", &scene(&e)).contains(">Holds accounts.</text>"));
        assert!((caption_size(&e) - 1.0).abs() < 1e-9);

        // Zoomed out, it's drawn compact, though the setting is off, and isn't a change.
        let changes = e.changes();
        e.set_zoomed_out(true);
        assert!(is_compact(&e));
        assert_eq!(e.changes(), changes);
        assert!(!e.settings().flag("compact"));
        let svg = scene_to_svg("Test", &scene(&e));
        assert!(!svg.contains(">Holds accounts.</text>"));
        assert!(svg.contains(">Accounts</text>"));
        assert!((caption_size(&e) - COMPACT_SCALE).abs() < 1e-9);

        // Zoomed back in, it's drawn as the setting says.
        e.set_zoomed_out(false);
        assert!(scene_to_svg("Test", &scene(&e)).contains(">Holds accounts.</text>"));
    }

    #[test]
    fn containers_are_drawn_in_their_types_shape() {
        let e = engine(
            serde_json::json!([
                { "id": "w", "kind": "container", "label": "UI", "x": 0, "y": 0,
                  "containerType": "web-application", "technology": "Angular" },
                { "id": "s", "kind": "container", "label": "Orders API", "x": 0, "y": 400,
                  "containerType": "service" },
                { "id": "q", "kind": "container", "label": "Queue X", "x": 400, "y": 420,
                  "containerType": "queue" },
                { "id": "p", "kind": "container", "label": "Plain", "x": 800, "y": 0 },
            ]),
            serde_json::json!([
                { "id": "r", "sourceId": "w", "targetId": "s", "description": "Calls",
                  "technology": "JSON/HTTPS" },
                { "id": "r2", "sourceId": "s", "targetId": "q" },
            ]),
        );
        let svg = scene_to_svg("Test", &scene(&e));
        assert!(svg.contains(">[Container: Angular]</text>"));
        assert!(svg.contains(">[JSON/HTTPS]</text>"));
        // The service's hexagon, 200 wide.
        assert!(
            svg.contains(r#"<path d="M0 480L50 400H150L200 480L150 560H50Z""#),
            "{svg}"
        );
        // The plain container is a rounded box.
        assert!(svg.contains(r#"<rect x="800" y="0" width="240" height="160" rx="8""#));
        let arrows = drawn_arrows(&e, e.layout());
        // Down the middle from the website to the service's top.
        assert_eq!(arrows[0].look.to.y, 400.0);
        // Out of the service's right point, level with its middle, into the queue's open end.
        assert_eq!(arrows[1].look.from, Point::new(200.0, 480.0));
        assert_eq!(arrows[1].look.to, Point::new(400.0, 480.0));
    }

    #[test]
    fn exports_boundaries_as_drawio_containers_with_their_elements_inside() {
        let e = engine(
            serde_json::json!([
                { "id": "s", "kind": "boundary", "label": "Banking", "x": 0, "y": 0 },
                { "id": "k", "kind": "boundary", "label": "API", "x": 20, "y": 40,
                  "parentId": "s", "boundaryType": "container" },
                { "id": "c", "kind": "component", "label": "Sign In", "x": 40, "y": 80,
                  "parentId": "k", "technology": "Spring MVC" },
                { "id": "d", "kind": "container", "label": "Accounts", "x": 1000, "y": 80,
                  "containerType": "database" },
            ]),
            serde_json::json!([
                { "id": "r", "sourceId": "c", "targetId": "d", "description": "Reads from",
                  "technology": "SQL" },
            ]),
        );
        let xml = to_drawio(&e, "Test", None);
        assert!(xml.contains(r#"id="s" value="&lt;b&gt;Banking&lt;/b&gt;"#));
        assert!(xml.contains("[Software System]"));
        assert!(xml.contains(r#"parent="s""#));
        assert!(xml.contains(r#"parent="k""#));
        assert!(xml.contains("id=\"c-tab-0\""));
        assert!(xml.contains("shape=cylinder3"));
        // The relationship's text on its middle, the technology smaller under it.
        assert!(xml.contains(
            r#"value="Reads from&lt;br&gt;&lt;span style=&quot;font-size: 11px&quot;&gt;[SQL]&lt;/span&gt;""#
        ));
        assert!(xml.contains("dashed=1"));
    }

    #[test]
    fn people_show_their_type_and_description_and_arrows_leave_their_box() {
        let e = engine(
            serde_json::json!([
                { "id": "u", "kind": "person", "label": "Customer", "x": 0, "y": 0,
                  "description": "Banks online." },
                { "id": "v", "kind": "person", "label": "Clerk", "x": 400, "y": 0,
                  "typeName": "Bank Staff" },
                { "id": "a", "kind": "system", "label": "Banking", "x": 0, "y": 400,
                  "typeName": "Core System" },
            ]),
            serde_json::json!([
                { "id": "r", "sourceId": "u", "targetId": "a" },
            ]),
        );
        let person = e.laid(&"u".into()).unwrap();
        assert_eq!(person.rect.size(), PERSON_SIZE);
        let svg = scene_to_svg("Test", &scene(&e));
        assert!(svg.contains(r#"font-size="11" font-weight="400">[Person]</text>"#));
        assert!(svg.contains(">[Bank Staff]</text>"));
        assert!(svg.contains(">[Core System]</text>"));
        assert!(svg.contains(r#"font-size="13" font-weight="400">Banks online.</text>"#));
        // The arrow down from the customer starts on the bottom of their box.
        let from = drawn_arrows(&e, e.layout())[0].look.from;
        assert_eq!(from.y, person.rect.bottom());
    }
}
