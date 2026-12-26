//! How a C4 diagram is drawn: people as the actor figure with their text underneath, everything
//! else in the C4 shapes, each in its colour, and relationships as dashed black arrows with
//! their description and technology on the middle of the line.

use std::collections::HashMap;

use hiero_core::arrow_path::{AnchorContext, Bendable, End};
use hiero_core::c4::{
    C4Shape, curved_edge_point, hexagon_edge_point, person_top_point, pipe_edge_point,
};
use hiero_core::engine::{Engine, LabelPart, Laid};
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

#[cfg(test)]
mod tests;
