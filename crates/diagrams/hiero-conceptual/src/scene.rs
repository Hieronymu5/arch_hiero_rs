//! How a conceptual diagram is drawn: each element's look in the diagram's colours, and its
//! arrows with their text, connectors, and transformations.

use std::collections::{HashMap, HashSet};

use hiero_core::arrow_labels::{
    CONNECTOR_BOX_FONT_SIZE, ConnectorPlacement, connector_placement, transformation_placement,
    transformation_placement_at,
};
use hiero_core::arrow_path::{
    AnchorContext, ArrowRoute, BaseRoute, Bendable, End, build_arrow_geometry, entry_into_polyline,
    point_along_polyline,
};
use hiero_core::color::{border_for, readable_text};
use hiero_core::engine::{Engine, LabelPart, Laid};
use hiero_core::export::drawio::{Legend, LegendBeside, LegendLine, Stamp, Swatch};
use hiero_core::figures::cloud_edge_point;
use hiero_core::figures::component::{DataFigure, figure_edge_point, figure_rect};
use hiero_core::geometry::{Point, Rect};
use hiero_core::legend::{LEGEND_GAP, LEGEND_WIDTH};
use hiero_core::look::{
    ArrowJoin, ArrowLook, DiagramColors, Look, LookElement, NameAt, Shape, component_name_bottom,
    draw_diagram,
};
use hiero_core::model::{ConnectionId, ElementId};
use hiero_core::name_size::description_size;
use hiero_core::routing::{
    ConnectionEnds, Route, Side, entry_into, route_connections_centred, straight_range,
};
use hiero_core::scene::Scene;
use hiero_core::text::{MeasureText, Weight};

use crate::model::{Conceptual, ConceptualKind};
use crate::rules::{Figure, figure_of, is_cloud};

/// An element's fill from the diagram's colours, and text that reads on it.
fn fill_of(
    eng: &Engine<Conceptual>,
    element: &Laid<Conceptual>,
) -> (Option<String>, Option<String>) {
    let colors = eng.colors();
    let figure = figure_of(&element.el);
    if element.el.kind == ConceptualKind::Section {
        return (None, Some(colors.section_names.clone()));
    }
    match figure {
        Some(Figure::Database | Figure::Storage | Figure::File) => {
            return (Some(colors.data.clone()), None);
        }
        _ if element.is_region => {
            return (
                Some(colors.domains.clone()),
                Some(readable_text(&colors.domains).to_owned()),
            );
        }
        Some(Figure::Bot) => return (Some(colors.connectors.clone()), None),
        Some(Figure::Person) => return (Some(colors.applications.clone()), None),
        None => {}
    }
    match element.el.kind.fill() {
        Some(role) => {
            let fill = role.of(colors);
            let text = readable_text(&fill).to_owned();
            (Some(fill), Some(text))
        }
        None => (None, None),
    }
}

/// The colour of the stripe on `entry`'s palette button, as the prototype's: a section's is
/// the domains' border, and any other's the border its elements are drawn with, or a yellow
/// fill itself, such as data's, which would otherwise read as brown. One with no fill takes the
/// borders' colour.
pub fn palette_color(
    eng: &Engine<Conceptual>,
    entry: &'static hiero_core::model::KindInfo<ConceptualKind>,
) -> String {
    let colors = eng.colors();
    let fill = match entry.kind {
        ConceptualKind::Section => return border_for(&colors.domains),
        // Drawn as a person.
        ConceptualKind::Actor => Some(colors.applications.clone()),
        // The only region, drawn in the domains' colour.
        ConceptualKind::Domain => Some(colors.domains.clone()),
        // Databases and storage, which start as figures in the data colour.
        ConceptualKind::Component if entry.palette_label.is_some() => Some(colors.data.clone()),
        ConceptualKind::File => Some(colors.data.clone()),
        kind => kind.fill().map(|role| role.of(colors)),
    };
    match fill {
        Some(fill) if hiero_core::color::is_yellow_fill(&fill) => fill,
        Some(fill) => border_for(&fill),
        None => colors.borders.clone(),
    }
}

/// The shape of an element's figure, such as an actor for a person or a bot, if it's drawn as
/// one. A region or section is drawn as itself instead.
fn figure_shape(element: &Laid<Conceptual>) -> Option<Shape> {
    if element.is_region || element.el.kind == ConceptualKind::Section {
        return None;
    }
    match figure_of(&element.el)? {
        Figure::Person | Figure::Bot => Some(Shape::Actor),
        Figure::Database => Some(Shape::Database),
        Figure::Storage => Some(Shape::Storage),
        Figure::File => Some(Shape::File),
    }
}

/// How an element looks.
pub fn look_of(eng: &Engine<Conceptual>, element: &Laid<Conceptual>) -> LookElement {
    let shape = if element.is_region {
        Shape::Container
    } else if element.el.kind == ConceptualKind::Section {
        Shape::Section
    } else {
        figure_shape(element).unwrap_or(if is_cloud(&element.el) {
            Shape::Cloud
        } else {
            Shape::Box
        })
    };
    let (fill, text_color) = fill_of(eng, element);
    let kind = element.el.kind;
    // A figure's name keeps its usual size.
    let name_size = (kind.has_font_size() && figure_shape(element).is_none())
        .then(|| f64::from(element.el.props.font_size_of(kind)));
    LookElement {
        id: element.el.id.clone(),
        parent_id: element.el.parent_id.clone(),
        label: element.el.label.clone(),
        // A figure shows none.
        description: if element.info.has_description && figure_shape(element).is_none() {
            element.el.description.clone()
        } else {
            None
        },
        look: Look {
            agent: element.el.props.agent,
            group: element.el.kind.can_be_group() && element.el.props.group,
            text_at_top: element.text_at_top,
            name_at: if kind.has_name_position() && element.el.props.name_at_bottom() {
                NameAt::BottomCenter
            } else {
                NameAt::TopCenter
            },
            name_size,
            // Scaled from its name's, so it stays smaller.
            description_size: name_size
                .filter(|_| element.info.has_description)
                .map(description_size),
            // A shade of its fill, as the other types' borders are; a section's lines take its
            // name's colour.
            border_color: if kind == ConceptualKind::Section {
                text_color.clone()
            } else {
                fill.as_deref().map(border_for)
            },
            fill,
            text_color,
            // An entity's rows, while the diagram shows them.
            attributes: if shape == Shape::Box {
                crate::rules::shown_attributes(eng.settings(), &element.el).to_vec()
            } else {
                Vec::new()
            },
            ..Look::new(shape)
        },
        rect: element.rect,
    }
}

/// An arrow as it's drawn.
#[derive(Debug, Clone)]
pub struct DrawnArrow {
    pub id: ConnectionId,
    pub source_id: ElementId,
    pub target_id: ElementId,
    pub look: ArrowLook,
    pub route: Route,
    /// Its line, and its ends as routed without corners, for bending it.
    pub bend: Bendable,
    /// Whether the arrow joins left and right sides, so it slides up and down.
    pub across_y: bool,
    /// Whether it can run straight between its elements.
    pub straightenable: bool,
}

/// How far under a figure's name an arrow at its bottom ends, so it almost touches it.
const NAME_CLEARANCE: f64 = 2.0;

/// How far a connector box on an arrow into a cloud overlaps the cloud, in pixels.
const CLOUD_CONNECTOR_INSET: f64 = 6.0;

/// `point` moved `distance` pixels into the element whose `side` it's on.
fn inward(point: Point, side: Side, distance: f64) -> Point {
    match side {
        Side::Top => Point::new(point.x, point.y + distance),
        Side::Bottom => Point::new(point.x, point.y - distance),
        Side::Left => Point::new(point.x + distance, point.y),
        Side::Right => Point::new(point.x - distance, point.y),
    }
}

/// The application or component `element` is in, the nearest if they're nested, or nothing.
/// One drawn as a figure, such as a database, has no border to cross, so it doesn't count.
fn holder_of<'a>(
    element: &Laid<Conceptual>,
    by_id: &HashMap<&ElementId, &'a Laid<Conceptual>>,
) -> Option<&'a Laid<Conceptual>> {
    let mut seen = HashSet::new();
    let mut parent = by_id.get(element.el.parent_id.as_ref()?).copied();
    while let Some(p) = parent {
        if !seen.insert(&p.el.id) {
            return None;
        }
        if matches!(
            p.el.kind,
            ConceptualKind::Application | ConceptualKind::Component
        ) && figure_of(&p.el).is_none()
        {
            return Some(p);
        }
        parent =
            p.el.parent_id
                .as_ref()
                .and_then(|id| by_id.get(id).copied());
    }
    None
}

/// Where an arrow's connector box, such as "API", goes: against the side of its target where
/// the arrow meets it, between the two. An actor's or application's arrow to a process in
/// another application or a component has it where the arrow crosses into that instead, with
/// how far along the arrow that is, and the arrow runs on through it. On a cloud it sits a little way in, so its
/// corners don't stand off the cloud's curves.
fn place_connector(
    route: &Route,
    polyline: &[Point],
    source: Option<&Laid<Conceptual>>,
    target: Option<&Laid<Conceptual>>,
    by_id: &HashMap<&ElementId, &Laid<Conceptual>>,
    width: f64,
) -> (ConnectorPlacement, Option<f64>) {
    let holder = match (source, target) {
        (Some(s), Some(t))
            if matches!(
                s.el.kind,
                ConceptualKind::Actor | ConceptualKind::Application
            ) && t.el.kind == ConceptualKind::Process =>
        {
            // Not the application the process is in: its arrow starts inside it.
            holder_of(t, by_id).filter(|h| h.el.id != s.el.id)
        }
        _ => None,
    };
    let entry = |rect| match polyline {
        [_, _, _, ..] => entry_into_polyline(polyline, rect),
        _ => entry_into(route.from, route.to, rect),
    };
    if let Some((holder, entry)) = holder.and_then(|h| Some((h, entry(h.rect)?))) {
        let at = if is_cloud(&holder.el) {
            inward(
                on_cloud(Some(holder), entry.side, entry.point),
                entry.side,
                CLOUD_CONNECTOR_INSET,
            )
        } else {
            entry.point
        };
        return (
            connector_placement(at, entry.side, width),
            Some(entry.along),
        );
    }
    let at = if target.is_some_and(|t| is_cloud(&t.el)) {
        inward(route.to, route.to_side, CLOUD_CONNECTOR_INSET)
    } else {
        route.to
    };
    (connector_placement(at, route.to_side, width), None)
}

/// The area an element is drawn in: a figure's, such as an actor's, reaches down to the end of
/// its name, which goes below its area on two lines.
pub fn drawn_rect(eng: &Engine<Conceptual>, element: &Laid<Conceptual>) -> Rect {
    let rect = element.rect;
    match figure_shape(element) {
        Some(shape) => {
            let bottom = component_name_bottom(rect, &element.el.label, shape, eng.measure());
            Rect {
                height: rect.height.max(bottom - rect.y),
                ..rect
            }
        }
        None => rect,
    }
}

/// Where an arrow end at `point`, on `side` of `element`, is drawn: on the cloud for an
/// element hosted in the cloud, which is drawn inset by half its 2px line, else where it is.
fn on_cloud(element: Option<&Laid<Conceptual>>, side: Side, point: Point) -> Point {
    match element {
        Some(e) if is_cloud(&e.el) => {
            let Rect {
                x,
                y,
                width,
                height,
            } = e.rect;
            cloud_edge_point(
                Rect::new(x + 1.0, y + 1.0, width - 2.0, height - 2.0),
                side,
                point,
            )
        }
        _ => point,
    }
}

/// The data figure an element is drawn as, if any: a database, storage, or file, which arrows
/// meet on its outline.
fn data_figure_of(element: &Laid<Conceptual>) -> Option<DataFigure> {
    match figure_shape(element)? {
        Shape::Database => Some(DataFigure::Database),
        Shape::Storage => Some(DataFigure::Storage),
        Shape::File => Some(DataFigure::File),
        _ => None,
    }
}

/// What arrows to an element are routed against: what's drawn of a database, storage, or file,
/// so they meet it on its top, left, and right; otherwise its area.
pub fn meet_rect(element: &Laid<Conceptual>) -> Rect {
    data_figure_of(element).map_or(element.rect, |figure| figure_rect(element.rect, figure))
}

/// Where an arrow end at `point`, on `side` of `element`, is drawn: at a figure's bottom, below
/// its area and just under its name when the name reaches below it, such as on two lines, so the
/// line is shortened rather than crossing the name; on the top, left, or right of a database,
/// storage, or file, on its outline.
fn figure_end(
    element: Option<&Laid<Conceptual>>,
    side: Side,
    point: Point,
    measure: &dyn MeasureText,
) -> Point {
    match element.and_then(|e| figure_shape(e).map(|shape| (e, shape))) {
        Some((e, shape)) if side == Side::Bottom => {
            let name_bottom = component_name_bottom(e.rect, &e.el.label, shape, measure);
            Point::new(
                point.x,
                point
                    .y
                    .max(e.rect.bottom())
                    .max(name_bottom + NAME_CLEARANCE),
            )
        }
        Some((e, _)) => data_figure_of(e).map_or(point, |figure| {
            figure_edge_point(e.rect, figure, side, point)
        }),
        None => point,
    }
}

/// Every arrow as a line between its elements' facing sides: straight where they overlap,
/// otherwise between evenly spread points on them. An arrow to or from an application in the
/// cloud ends on the cloud, not its box. `moving` shows an arrow being slid at its in-progress offset.
pub fn drawn_arrows(
    eng: &Engine<Conceptual>,
    layout: &[Laid<Conceptual>],
    moving: Option<(&ConnectionId, f64)>,
) -> Vec<DrawnArrow> {
    let rects: HashMap<ElementId, _> = layout
        .iter()
        .map(|e| (e.el.id.clone(), meet_rect(e)))
        .collect();
    let ends: Vec<ConnectionEnds> = eng
        .connections()
        .iter()
        .map(|c| ConnectionEnds {
            id: c.id.clone(),
            source_id: c.source_id.clone(),
            target_id: c.target_id.clone(),
            // An arrow bent or shaped otherwise isn't slid along its sides.
            manual_offset: match moving {
                _ if eng.route_of(c) != ArrowRoute::default() => None,
                Some((id, offset)) if *id == c.id => Some(offset),
                _ => c.props.manual_offset,
            },
        })
        .collect();
    // Arrows meet an actor in the middle of its side, so they don't slide along it as it moves.
    let centred: HashSet<ElementId> = layout
        .iter()
        .filter(|e| e.el.kind == ConceptualKind::Actor)
        .map(|e| e.el.id.clone())
        .collect();
    let routes = route_connections_centred(&rects, &ends, &centred);
    let by_id: HashMap<&ElementId, &Laid<Conceptual>> =
        layout.iter().map(|e| (&e.el.id, e)).collect();
    let measure = eng.measure();
    eng.connections()
        .iter()
        .filter_map(|c| {
            let routed = *routes.get(&c.id)?;
            let source = by_id.get(&c.source_id).copied();
            let target = by_id.get(&c.target_id).copied();
            // One at a figure's bottom ends under its name, which may reach below the area, and
            // one on a database, storage, or file on its outline.
            let end = |element, side, point| {
                figure_end(element, side, on_cloud(element, side, point), measure)
            };
            let routed = Route {
                from: end(source, routed.from_side, routed.from),
                to: end(target, routed.to_side, routed.to),
                ..routed
            };
            let arrow_route = eng.route_of(c);
            let context = match (source, target) {
                (Some(s), Some(t)) => {
                    let (s, t) = ((*s).clone(), (*t).clone());
                    let context =
                        AnchorContext::new(meet_rect(&s), meet_rect(&t)).pinned(&arrow_route);
                    Some(context.resolving(move |which, side, point| {
                        let element = if which == End::From { &s } else { &t };
                        figure_end(
                            Some(element),
                            side,
                            on_cloud(Some(element), side, point),
                            measure,
                        )
                    }))
                }
                _ => None,
            };
            let base = BaseRoute {
                from: routed.from,
                from_side: routed.from_side,
                to: routed.to,
                to_side: routed.to_side,
                context,
            };
            let first = base.geometry(arrow_route.routing, &arrow_route.vertices);
            let route = Route {
                from: first.from,
                to: first.to,
                from_side: first.from_side,
                to_side: first.to_side,
                ..routed
            };
            // Only what its ends allow is drawn: a relationship between two entities has dots for
            // its cardinality in place of a head, and other arrows have none.
            let entities = matches!(
                (source, target),
                (Some(s), Some(t))
                    if s.el.kind == ConceptualKind::Entity && t.el.kind == ConceptualKind::Entity
            );
            let shown = c.props.for_ends(entities);
            let props = &shown;
            let connector = props.connector.as_ref().map(|text| {
                let width = measure.width(text, CONNECTOR_BOX_FONT_SIZE, Weight::SemiBold);
                let (placement, along) =
                    place_connector(&route, &first.polyline, source, target, &by_id, width);
                (text.clone(), placement, along)
            });
            let along = connector.as_ref().and_then(|(_, _, along)| *along);
            // An arrow ends at a connector box at its target, and runs on through one on its
            // way.
            let to = match &connector {
                Some((_, p, None)) => p.arrow_end,
                _ => route.to,
            };
            let geometry = if to == route.to {
                first
            } else {
                build_arrow_geometry(
                    route.from,
                    route.from_side,
                    to,
                    route.to_side,
                    arrow_route.routing,
                    &arrow_route.vertices,
                    None,
                )
            };
            let plain = geometry.is_plain();
            let transformation_position = eng.label_position_of(c, LabelPart::Transformation);
            let transformation = props.transformation.as_ref().map(|text| {
                let width = measure.width(text, CONNECTOR_BOX_FONT_SIZE, Weight::SemiBold);
                // On the middle, or where it's been moved to along the line.
                let placed = match transformation_position {
                    Some(p) => transformation_placement_at(
                        point_along_polyline(&geometry.polyline, f64::from(p) / 100.0),
                        width,
                    ),
                    None if plain => transformation_placement(route.from, to, width),
                    None => transformation_placement_at(geometry.midpoint, width),
                };
                (text.clone(), placed.0)
            });
            let straightenable = arrow_route == ArrowRoute::default()
                && matches!(
                    (rects.get(&c.source_id), rects.get(&c.target_id)),
                    (Some(s), Some(t)) if straight_range(s, t).is_some()
                );
            Some(DrawnArrow {
                id: c.id.clone(),
                source_id: c.source_id.clone(),
                target_id: c.target_id.clone(),
                look: ArrowLook {
                    from: route.from,
                    to,
                    dashed: props.is_manual(),
                    label: props.label.clone(),
                    bidirectional: props.bidirectional,
                    payload: props.payload,
                    two_heads: false,
                    connector: connector.map(|(text, p, _)| (text, p.rect)),
                    connector_along: along,
                    transformation,
                    tag: None,
                    caption: None,
                    annotation: false,
                    dotted: false,
                    geometry: (!plain).then(|| geometry.clone()),
                    stroke_width: None,
                    label_position: eng.label_position_of(c, LabelPart::Label),
                    transformation_position,
                    ends: entities.then(|| props.entity_relation.ends()),
                    end_texts: (None, None),
                    join: Some(ArrowJoin::new(
                        &c.id,
                        &c.source_id,
                        &c.target_id,
                        format!(
                            "{} {} {}",
                            props.is_manual(),
                            props.bidirectional,
                            props.entity_relation.key()
                        ),
                    )),
                },
                route,
                bend: Bendable { geometry, base },
                across_y: route.from_side.is_vertical(),
                straightenable,
            })
        })
        .collect()
}

/// The diagram drawn from `layout`, such as the engine's, or one being dragged.
pub fn scene_of(
    eng: &Engine<Conceptual>,
    layout: &[Laid<Conceptual>],
    moving: Option<(&ConnectionId, f64)>,
) -> Scene {
    let elements: Vec<LookElement> = layout.iter().map(|e| look_of(eng, e)).collect();
    let arrows: Vec<ArrowLook> = drawn_arrows(eng, layout, moving)
        .into_iter()
        .filter(|a| eng.draws_arrow(&a.id))
        .map(|a| a.look)
        .collect();
    draw_diagram(
        &elements,
        &arrows,
        eng.measure(),
        eng.colors(),
        eng.line_weight(),
    )
}

/// The diagram as it's stored, drawn.
pub fn scene(eng: &Engine<Conceptual>) -> Scene {
    scene_of(eng, eng.layout(), None)
}

/// The legend beside a conceptual diagram: its automated and manual lines, and the colours of
/// its domains, applications, components, interfaces (connectors), entities, and processes,
/// two to a row.
pub fn legend(colors: &DiagramColors, stamp: Stamp) -> Legend {
    let line = |label: &str, dashed| LegendLine {
        label: label.into(),
        dashed,
    };
    Legend {
        lines: vec![line("Automated", false), line("Manual", true)],
        swatches: [
            ("Domain", &colors.domains),
            ("Application", &colors.applications),
            ("Component", &colors.components),
            ("Interface", &colors.connectors),
            ("Entity", &colors.data),
            ("Process", &colors.processes),
        ]
        .into_iter()
        .map(|(label, fill)| Swatch::new(label, fill.clone()))
        .collect(),
        swatch_columns: 2,
        icons: Vec::new(),
        icons_title: None,
        width: LEGEND_WIDTH,
        stamp,
    }
}

/// The diagram's legend, stamped with `stamp`, and how it goes beside the drawing: its lines
/// in the arrows' colour, and its border as wide as the elements' lines.
pub fn legend_beside(eng: &Engine<Conceptual>, stamp: Stamp) -> LegendBeside {
    let colors = eng.colors();
    LegendBeside {
        legend: legend(colors, stamp),
        gap: LEGEND_GAP,
        line_color: colors.lines.clone(),
        border_width: eng.line_weight().width(),
    }
}

#[cfg(test)]
mod tests;
