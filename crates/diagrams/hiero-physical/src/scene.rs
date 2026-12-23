//! How a physical diagram is drawn: networks and zones as square regions with their names in
//! their corners, the figures with their names on the zones' colour, and arrows with their
//! protocol and port.

use std::collections::HashMap;

use hiero_core::arrow_path::{
    AnchorContext, Bendable, End, entry_into_polyline, fraction_along_polyline,
    point_along_polyline, polyline_length,
};
use hiero_core::color::{black_or_white, border_for, readable_text};
use hiero_core::engine::{Engine, LabelPart, Laid};
use hiero_core::figures::{PhysicalFigure, figure_rect};
use hiero_core::geometry::{Point, Rect, round2};
use hiero_core::look::{
    ArrowJoin, ArrowLook, ArrowTag, DiagramColors, Look, LookElement, NameAt, Shape, draw_diagram,
    draw_element, figure_badge_rect, figure_name_bottom, physical_figure_bounds,
};
use hiero_core::model::{ConnectionId, ElementId};
use hiero_core::routing::{
    CONNECTOR_BOX_FONT_SIZE, ConnectionEnds, PHYSICAL_TAG_BOX, Route, Side, box_placement_at,
    route_connections,
};
use hiero_core::scene::Scene;
use hiero_core::text::{MeasureText, Weight};

use crate::model::{BLUE_ZONE, GENERIC_DATABASE, Physical, PhysicalKind, ZoneColorInfo};
use crate::rules::{database_of, figure_of, holds_stack, instance_count_of, is_stacked};

/// How far under a figure's name an arrow at its bottom ends, so it almost touches it.
const NAME_CLEARANCE: f64 = 2.0;

/// The size of a network's name, and a zone's on its own, in their top-left corners.
const NETWORK_NAME_SIZE: f64 = 16.0;
/// The size of a zone's name in a network, along its bottom.
const ZONE_NAME_SIZE: f64 = 14.0;

/// How thick networks' outlines and the lines between their zones are: half a pixel thinner
/// than the diagram's lines, and at least 1.
pub fn network_line_width(weight: hiero_core::model::LineWeight) -> f64 {
    (weight.width() - 0.5).max(1.0)
}

/// The colours of a zone outside a network, in its own colour or blue. Unset otherwise.
fn zone_color_of(
    eng: &Engine<Physical>,
    element: &hiero_core::engine::El<Physical>,
) -> Option<ZoneColorInfo> {
    if !element.kind.has_zone_color() || is_stacked(eng, element) {
        return None;
    }
    Some(
        element
            .props
            .zone_color
            .map_or(BLUE_ZONE, crate::model::ZoneColor::info),
    )
}

/// How an element looks.
pub fn look_of(eng: &Engine<Physical>, element: &Laid<Physical>) -> LookElement {
    let colors = eng.colors();
    let kind = element.el.kind;
    // Networks' outlines and the lines between their zones are thinner than other lines.
    let network_line = (holds_stack(eng, &element.el) || is_stacked(eng, &element.el))
        .then(|| network_line_width(eng.line_weight()));
    let look = if element.is_region {
        if let Some(zone) = zone_color_of(eng, &element.el) {
            // A zone on its own: a rounded box with a dashed border, named top-left.
            Look {
                fill: Some(zone.fill.into()),
                text_color: Some(zone.border.into()),
                border_color: Some(zone.border.into()),
                dashed: true,
                square: false,
                name_at: NameAt::TopLeft,
                name_size: Some(NETWORK_NAME_SIZE),
                outline_on_top: holds_stack(eng, &element.el),
                stroke_width: network_line,
                ..Look::new(Shape::Container)
            }
        } else {
            let fill = kind.fill().of(colors).to_owned();
            let text = match kind {
                PhysicalKind::Network => colors.network_names.clone(),
                PhysicalKind::Zone => colors.zone_names.clone(),
                _ => readable_text(&fill).to_owned(),
            };
            Look {
                border_color: Some(border_for(&fill)),
                fill: Some(fill),
                text_color: Some(text),
                square: true,
                name_at: if kind == PhysicalKind::Zone {
                    NameAt::BottomLeft
                } else {
                    NameAt::TopLeft
                },
                // A network's name in the middle of its header, above its zones.
                name_band: (kind == PhysicalKind::Network).then_some(element.header),
                name_size: Some(if kind == PhysicalKind::Zone {
                    ZONE_NAME_SIZE
                } else {
                    NETWORK_NAME_SIZE
                }),
                outline_on_top: holds_stack(eng, &element.el),
                stroke_width: network_line,
                ..Look::new(Shape::Container)
            }
        }
    } else {
        let fill = kind.fill().of(colors).to_owned();
        let figure = figure_of(&element.el);
        let database = kind
            .has_database_type()
            .then(|| database_of(&element.el).unwrap_or(GENERIC_DATABASE));
        // The instance count in a black box beside the figure's bottom-right corner.
        let badge = figure
            .zip(instance_count_of(&element.el))
            .map(|(figure, count)| {
                let label = count.to_string();
                let width = eng
                    .measure()
                    .width(&label, CONNECTOR_BOX_FONT_SIZE, Weight::SemiBold);
                ArrowTag {
                    rect: figure_badge_rect(element.rect, figure, width),
                    label,
                    fill: "#000000".into(),
                    text_color: "#ffffff".into(),
                    border: None,
                    font_size: None,
                    font_weight: None,
                    border_width: None,
                }
            });
        Look {
            detail_color: Some(black_or_white(&fill).to_owned()),
            // The name in the labels' colour with no background.
            text_color: Some(colors.labels.clone()),
            on_top: true,
            figure_text: database.map(|d| d.abbreviation.to_owned()),
            figure_badge: badge,
            // A shade of its fill, as the other types' borders are.
            border_color: Some(border_for(&fill)),
            fill: Some(fill),
            ..Look::new(figure.map_or(Shape::Box, Shape::Physical))
        }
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

/// The box a figure is selected and picked in: round it and its name, as drawn, rather than its
/// whole area. Anything else's area.
pub fn selection_box(eng: &Engine<Physical>, element: &Laid<Physical>) -> Rect {
    match figure_of(&element.el) {
        Some(figure) => {
            physical_figure_bounds(element.rect, &element.el.label, figure, eng.measure())
        }
        None => element.rect,
    }
}

/// An arrow as it's drawn.
#[derive(Debug, Clone)]
pub struct DrawnArrow {
    pub id: ConnectionId,
    pub source_id: ElementId,
    pub target_id: ElementId,
    /// The arrow back the other way, when this line draws it too.
    pub reverse: Option<ConnectionId>,
    pub look: ArrowLook,
    pub route: Route,
    /// Its line, and its ends as routed without corners, for bending it.
    pub bend: Bendable,
}

/// Where an arrow end at `point`, on `side` of `element`, is drawn: on a figure's outline, high
/// enough to keep clear of an instance count, or just under its name at its bottom.
fn figure_end(
    point: Point,
    side: Side,
    element: &Laid<Physical>,
    measure: &dyn MeasureText,
) -> Point {
    let Some(figure) = figure_of(&element.el) else {
        return point;
    };
    let rect = figure_rect(element.rect, figure);
    match side {
        Side::Bottom => Point::new(
            point.x,
            figure_name_bottom(element.rect, &element.el.label, figure, measure) + NAME_CLEARANCE,
        ),
        Side::Left => Point::new(rect.x + figure.side_inset(), point.y),
        Side::Right => Point::new(rect.right() - figure.side_inset(), point.y),
        Side::Top => point,
    }
}

/// For each arrow drawn as part of an earlier one, that one: an arrow back the other way over
/// the same protocol and port shares its line, which then points both ways.
fn reverses(eng: &Engine<Physical>) -> HashMap<ConnectionId, ConnectionId> {
    let mut drawn_by = HashMap::new();
    let connections = eng.connections();
    for (i, c) in connections.iter().enumerate() {
        let earlier = connections[..i].iter().find(|d| {
            d.source_id == c.target_id
                && d.target_id == c.source_id
                && d.props.protocol == c.props.protocol
                && d.props.port == c.props.port
                && !drawn_by.contains_key(&d.id)
        });
        if let Some(d) = earlier {
            drawn_by.insert(c.id.clone(), d.id.clone());
        }
    }
    drawn_by
}

/// The area arrows meet on an element: its figure, down to where arrows meet the figure's
/// sides, or else the element.
fn meet_rect(eng: &Engine<Physical>, element: &Laid<Physical>) -> Rect {
    let rect = <Physical as hiero_core::engine::DiagramType>::arrow_rect(eng, element);
    match figure_of(&element.el) {
        Some(figure) => {
            let (top, bottom) = figure.side_span();
            Rect::new(rect.x, rect.y + top, rect.width, bottom - top)
        }
        None => rect,
    }
}

/// Every arrow between evenly spread points on its elements' figures, with its protocol and
/// port in a box on the middle of the line. An end at a figure's side is on its outline, high
/// enough to keep clear of an instance count; an end at its bottom moves down to just under
/// its name. Two arrows between the same elements in opposite directions, over the same
/// protocol and port, are drawn as one line pointing both ways.
pub fn drawn_arrows(eng: &Engine<Physical>, layout: &[Laid<Physical>]) -> Vec<DrawnArrow> {
    let rects: HashMap<ElementId, _> = layout
        .iter()
        .map(|e| (e.el.id.clone(), meet_rect(eng, e)))
        .collect();
    let by_id: HashMap<&ElementId, &Laid<Physical>> =
        layout.iter().map(|e| (&e.el.id, e)).collect();
    let drawn_by = reverses(eng);
    let reverse_of: HashMap<&ConnectionId, &ConnectionId> =
        drawn_by.iter().map(|(c, d)| (d, c)).collect();
    let ends: Vec<ConnectionEnds> = eng
        .connections()
        .iter()
        .filter(|c| !drawn_by.contains_key(&c.id))
        .map(|c| ConnectionEnds {
            id: c.id.clone(),
            source_id: c.source_id.clone(),
            target_id: c.target_id.clone(),
            manual_offset: None,
        })
        .collect();
    let routes = route_connections(&rects, &ends);
    let colors = eng.colors();
    let measure = eng.measure();
    // An arrow with corners meets a figure's outline, or the area arrows meet on an element.
    let anchor = |element: &Laid<Physical>| match figure_of(&element.el) {
        Some(figure) => figure_rect(element.rect, figure),
        None => meet_rect(eng, element),
    };
    let mut arrows: Vec<DrawnArrow> = eng
        .connections()
        .iter()
        .filter_map(|c| {
            let route = *routes.get(&c.id)?;
            let source = by_id.get(&c.source_id)?;
            let target = by_id.get(&c.target_id)?;
            let context = {
                let (s, t) = ((*source).clone(), (*target).clone());
                AnchorContext::new(anchor(source), anchor(target)).resolving(
                    move |which, side, point| {
                        figure_end(
                            point,
                            side,
                            if which == End::From { &s } else { &t },
                            measure,
                        )
                    },
                )
            };
            let bend = Bendable::new(
                (
                    figure_end(route.from, route.from_side, source, measure),
                    route.from_side,
                ),
                (
                    figure_end(route.to, route.to_side, target, measure),
                    route.to_side,
                ),
                Some(context),
                &eng.route_of(c),
            );
            let (from, to) = (bend.geometry.from, bend.geometry.to);
            let geometry = bend.shown();
            let label = c.props.tag();
            let label_position = eng.label_position_of(c, LabelPart::Label);
            let tag = (!label.is_empty()).then(|| {
                let metrics = PHYSICAL_TAG_BOX;
                let width = measure.width(&label, metrics.font_size, Weight::Regular);
                // On the middle, or where it's been moved to along the line.
                let path = geometry
                    .as_ref()
                    .map_or_else(|| vec![from, to], |g| g.polyline.clone());
                let center = match label_position {
                    Some(p) => point_along_polyline(&path, f64::from(p) / 100.0),
                    None => geometry.as_ref().map_or_else(
                        || Point::new(f64::midpoint(from.x, to.x), f64::midpoint(from.y, to.y)),
                        |g| g.midpoint,
                    ),
                };
                ArrowTag {
                    rect: box_placement_at(center, width, metrics).0,
                    label,
                    fill: colors.protocols.clone(),
                    text_color: black_or_white(&colors.protocols).to_owned(),
                    border: Some(colors.lines.clone()),
                    font_size: Some(metrics.font_size),
                    // Regular text, its border half the diagram's line weight.
                    font_weight: Some(Weight::Regular),
                    border_width: Some(round2(eng.line_weight().width() / 2.0)),
                }
            });
            let reverse = reverse_of.get(&c.id).map(|r| (*r).clone());
            Some(DrawnArrow {
                id: c.id.clone(),
                source_id: c.source_id.clone(),
                target_id: c.target_id.clone(),
                look: ArrowLook {
                    from,
                    to,
                    tag,
                    two_heads: reverse.is_some(),
                    geometry,
                    // As thick as the diagram's lines, with smaller heads.
                    stroke_width: Some(eng.line_weight().width()),
                    label_position,
                    join: Some(ArrowJoin::new(
                        &c.id,
                        &c.source_id,
                        &c.target_id,
                        reverse.is_some().to_string(),
                    )),
                    ..ArrowLook::default()
                },
                reverse,
                route,
                bend,
            })
        })
        .collect();
    clear_tags(eng, layout, &mut arrows);
    arrows
}

/// The point `fraction` of the way along the line through `points`, unrounded, so a straight
/// line's is where it always was.
fn point_along_polyline_exact(points: &[Point], fraction: f64) -> Point {
    let total = polyline_length(points);
    let mut walked = 0.0;
    for w in points.windows(2) {
        let seg = w[0].distance(w[1]);
        if seg > 0.0 && walked + seg >= total * fraction {
            let t = (total * fraction - walked) / seg;
            return Point::new(
                w[0].x + (w[1].x - w[0].x) * t,
                w[0].y + (w[1].y - w[0].y) * t,
            );
        }
        walked += seg;
    }
    points.last().copied().unwrap_or_default()
}

/// Whether `id` is `zone` or inside it.
fn within(eng: &Engine<Physical>, id: &ElementId, zone: &ElementId) -> bool {
    let mut current = Some(id);
    while let Some(id) = current {
        if id == zone {
            return true;
        }
        current = eng.element(id).and_then(|e| e.parent_id.as_ref());
    }
    false
}

/// Where the line from `outside` to `inside` enters `rect`.
fn entry_point(rect: Rect, outside: Point, inside: Point) -> Option<Point> {
    if rect.contains_point(outside) || !rect.contains_point(inside) {
        return None;
    }
    let (dx, dy) = (inside.x - outside.x, inside.y - outside.y);
    // The latest of the times the line passes each pair of edges' lines going in.
    let enter = |from: f64, d: f64, low: f64, high: f64| {
        if d == 0.0 {
            0.0
        } else {
            ((low - from) / d).min((high - from) / d)
        }
    };
    let t = enter(outside.x, dx, rect.x, rect.right())
        .max(enter(outside.y, dy, rect.y, rect.bottom()))
        .clamp(0.0, 1.0);
    Some(Point::new(outside.x + dx * t, outside.y + dy * t))
}

/// Where arrows cross into zones that have a firewall: each arrow from outside such a zone,
/// including a line that points both ways, at the point it enters. A line from one such zone
/// into another crosses both at the same point.
fn firewall_points(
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
fn firewall_rect(at: Point) -> Rect {
    let size = PhysicalFigure::LowFirewall.size();
    Rect::new(
        at.x - size.width / 2.0,
        at.y - size.height / 2.0,
        size.width,
        size.height,
    )
}

/// Moves an arrow's protocol and port off a zone's firewall that would hide them, to the middle
/// of the longest stretch of the line between its ends and its firewalls, unless they've been
/// moved along the line by hand.
fn clear_tags(eng: &Engine<Physical>, layout: &[Laid<Physical>], arrows: &mut [DrawnArrow]) {
    let points = firewall_points(eng, layout, arrows);
    for arrow in arrows.iter_mut() {
        let on_line: Vec<Point> = points
            .iter()
            .filter(|(id, _)| *id == arrow.id)
            .map(|(_, p)| *p)
            .collect();
        let path = arrow.look.polyline();
        // One moved by hand stays where it was put.
        if arrow.look.label_position.is_some() {
            continue;
        }
        let Some(tag) = arrow.look.tag.as_mut() else {
            continue;
        };
        if !on_line
            .iter()
            .any(|p| firewall_rect(*p).overlaps(&tag.rect))
        {
            continue;
        }
        if polyline_length(&path) == 0.0 {
            continue;
        }
        let mut stops: Vec<f64> = on_line
            .iter()
            .map(|p| fraction_along_polyline(&path, *p))
            .collect();
        stops.extend([0.0, 1.0]);
        stops.sort_by(f64::total_cmp);
        let (a, b) = stops
            .windows(2)
            .map(|w| (w[0], w[1]))
            .max_by(|x, y| (x.1 - x.0).total_cmp(&(y.1 - y.0)))
            .expect("a line has a start and an end");
        let middle = point_along_polyline_exact(&path, (a + b) / 2.0);
        let center = tag.rect.center();
        tag.rect.x += middle.x - center.x;
        tag.rect.y += middle.y - center.y;
    }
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

/// The base colours the shared drawing uses: outlines in the lines colour, arrows in theirs.
pub fn base_colors(eng: &Engine<Physical>) -> DiagramColors {
    DiagramColors {
        borders: eng.colors().lines.clone(),
        lines: eng.colors().arrows.clone(),
        ..DiagramColors::default()
    }
}

/// The diagram drawn from `layout`. Zones' firewalls go over the arrows that pass them.
pub fn scene_of(eng: &Engine<Physical>, layout: &[Laid<Physical>]) -> Scene {
    let elements: Vec<LookElement> = layout.iter().map(|e| look_of(eng, e)).collect();
    let drawn = drawn_arrows(eng, layout);
    let firewalls = edge_firewalls(eng, layout, &drawn);
    let arrows: Vec<ArrowLook> = drawn
        .into_iter()
        .filter(|a| eng.draws_arrow(&a.id))
        .map(|a| a.look)
        .collect();
    let colors = base_colors(eng);
    let weight = eng.line_weight();
    let mut scene = draw_diagram(&elements, &arrows, eng.measure(), &colors, weight);
    for firewall in &firewalls {
        scene
            .nodes
            .extend(draw_element(firewall, eng.measure(), &colors, weight));
        let (b, r) = (scene.bounds, firewall.rect);
        let (x, y) = (b.x.min(r.x), b.y.min(r.y));
        scene.bounds = Rect::new(
            x,
            y,
            b.right().max(r.right()) - x,
            b.bottom().max(r.bottom()) - y,
        );
    }
    scene
}

pub fn scene(eng: &Engine<Physical>) -> Scene {
    scene_of(eng, eng.layout())
}

/// The diagram as a draw.io file, with `heading` above it.
pub fn to_drawio(
    eng: &Engine<Physical>,
    title: &str,
    heading: Option<&hiero_core::export::drawio::Heading>,
) -> String {
    let mut elements: Vec<LookElement> = eng.layout().iter().map(|e| look_of(eng, e)).collect();
    let drawn = drawn_arrows(eng, eng.layout());
    elements.extend(edge_firewalls(eng, eng.layout(), &drawn));
    let arrows: Vec<hiero_core::export::drawio::DrawioArrow> = drawn
        .into_iter()
        .map(|a| hiero_core::export::drawio::DrawioArrow {
            id: a.id,
            source_id: a.source_id,
            target_id: a.target_id,
            label_lines: Vec::new(),
            look: a.look,
        })
        .collect();
    hiero_core::export::drawio::diagram_to_drawio(
        title,
        &elements,
        &arrows,
        heading,
        None,
        &base_colors(eng),
        eng.line_weight(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::PhysicalColors;
    use hiero_core::export::svg::scene_to_svg;
    use hiero_core::text::EstimateText;

    static ESTIMATE: EstimateText = EstimateText;

    #[test]
    fn draws_zones_networks_and_figures() {
        let mut e =
            Engine::<Physical>::new_diagram(PhysicalColors::default()).with_measure(&ESTIMATE);
        let zone = e.elements()[2].id.clone();
        e.select(&zone);
        e.add_at_free_position(PhysicalKind::Database);
        let svg = scene_to_svg("Infra", &scene(&e));
        // The End User zone on its own: blue and dashed.
        assert!(svg.contains(
            r##"fill="#dae8fc" stroke="#2d5f9e" stroke-width="2" stroke-dasharray="8 4""##
        ));
        // The network's outline drawn over its zones, half a pixel thinner than other lines.
        assert!(svg.contains(r##"fill="none" stroke="#333333" stroke-width="1.5""##));
        // The database's abbreviation.
        assert!(svg.contains(">DB</text>"));
    }

    #[test]
    fn arrows_back_and_forth_over_one_port_share_a_line() {
        let mut e =
            Engine::<Physical>::new_diagram(PhysicalColors::default()).with_measure(&ESTIMATE);
        let zone = e.elements()[2].id.clone();
        let mut add = || {
            e.select(&zone);
            e.add_at_free_position(PhysicalKind::Server);
            e.selection[0].clone()
        };
        let (a, b) = (add(), add());
        let there = e.add_connection(&a, &b).unwrap();
        let back = e.add_connection(&b, &a).unwrap();
        let drawn = drawn_arrows(&e, e.layout());
        assert_eq!(drawn.len(), 1);
        assert_eq!(drawn[0].id, there);
        assert_eq!(drawn[0].reverse, Some(back.clone()));
        assert!(drawn[0].look.two_heads && !drawn[0].look.bidirectional);
        // In draw.io, one edge with a head at each end.
        let xml = to_drawio(&e, "Infra", None);
        assert_eq!(xml.matches("startArrow=block").count(), 1);
        assert!(!xml.contains("-return\""));

        // Over another port, they're two arrows again.
        let mut props = e.connection(&back).unwrap().props.clone();
        props.port = "8443".into();
        e.set_connection_props(&back, props);
        let drawn = drawn_arrows(&e, e.layout());
        assert_eq!(drawn.len(), 2);
        assert!(
            drawn
                .iter()
                .all(|d| !d.look.two_heads && d.reverse.is_none())
        );
    }

    #[test]
    fn a_protocol_and_port_tag_is_small_regular_text_in_a_fine_border() {
        let mut e =
            Engine::<Physical>::new_diagram(PhysicalColors::default()).with_measure(&ESTIMATE);
        let zone = e.elements()[2].id.clone();
        let mut add = || {
            e.select(&zone);
            e.add_at_free_position(PhysicalKind::Server);
            e.selection[0].clone()
        };
        let (a, b) = (add(), add());
        let arrow = e.add_connection(&a, &b).unwrap();
        let mut props = e.connection(&arrow).unwrap().props.clone();
        props.protocol = "HTTPS".into();
        props.port = "443".into();
        e.set_connection_props(&arrow, props);
        let drawn = drawn_arrows(&e, e.layout());
        let tag = drawn[0].look.tag.clone().unwrap();
        assert_eq!(tag.rect.height, 14.0);
        assert_eq!(tag.font_size, Some(8.0));
        assert_eq!(tag.font_weight, Some(Weight::Regular));
        // Half the medium line weight's 2 px.
        assert_eq!(tag.border_width, Some(1.0));
        let xml = to_drawio(&e, "Infra", None);
        let cell = xml.lines().find(|l| l.contains("-tag\"")).unwrap();
        assert!(cell.contains("strokeWidth=1;"), "{cell}");
        assert!(cell.contains("fontStyle=0;fontSize=8;"), "{cell}");
    }

    #[test]
    fn instance_counts_are_boxes_on_the_figure() {
        let mut e =
            Engine::<Physical>::new_diagram(PhysicalColors::default()).with_measure(&ESTIMATE);
        let zone = e.elements()[2].id.clone();
        e.select(&zone);
        e.add_at_free_position(PhysicalKind::Server);
        let server = e.selection[0].clone();
        e.replace(&server, |mut el| {
            el.props.instance_count = Some(hiero_core::count::InstanceCount::Between(50, 100));
            el
        });
        let laid = e.laid(&server).unwrap().clone();
        let look = look_of(&e, &laid);
        let badge = look.look.figure_badge.expect("a count over one has a box");
        assert_eq!(badge.label, "50-100");
        // Beside the figure's bottom-right corner, past the head of an arrow coming in at its
        // right, black with white text.
        let figure = hiero_core::figures::figure_rect(laid.rect, figure_of(&laid.el).unwrap());
        assert!(badge.rect.x > figure.right() + hiero_core::look::FIGURE_BADGE_GAP);
        assert_eq!(badge.rect.bottom(), figure.bottom());
        assert_eq!(
            (badge.fill.as_str(), badge.text_color.as_str()),
            ("#000000", "#ffffff")
        );
        let svg = scene_to_svg("Infra", &scene(&e));
        assert!(svg.contains(">50-100</text>"));
        // Its ends are round, so a single digit is a circle.
        e.replace(&server, |mut el| {
            el.props.instance_count = Some(hiero_core::count::InstanceCount::Exactly(3));
            el
        });
        let badge = look_of(&e, &e.laid(&server).unwrap().clone())
            .look
            .figure_badge
            .unwrap();
        assert_eq!(badge.rect.width, badge.rect.height);
        let svg = scene_to_svg("Infra", &scene(&e));
        assert!(
            svg.contains(&format!(r#"rx="{}""#, badge.rect.height / 2.0)),
            "{svg}"
        );
        assert!(!svg.contains('×'));
    }

    #[test]
    fn arrows_at_a_side_end_on_the_figure_clear_of_its_count() {
        use crate::model::ServerType;
        use hiero_core::count::InstanceCount;
        use hiero_core::scene::Marker;

        let kinds = [
            (PhysicalKind::Server, None),
            (PhysicalKind::Server, Some(ServerType::VirtualMachine)),
            (PhysicalKind::Server, Some(ServerType::Container)),
            (PhysicalKind::Database, None),
        ];
        for (kind, server_type) in kinds {
            let mut e =
                Engine::<Physical>::new_diagram(PhysicalColors::default()).with_measure(&ESTIMATE);
            let zone = e.elements()[2].id.clone();
            // A counted figure with an arrow coming in level at its right.
            e.select(&zone);
            e.add_at_free_position(kind);
            let target = e.selection[0].clone();
            e.replace(&target, |mut el| {
                el.props.instance_count = Some(InstanceCount::Exactly(3));
                el.props.server_type = server_type;
                el
            });
            e.select(&zone);
            e.add_at_free_position(PhysicalKind::Server);
            let source = e.selection[0].clone();
            let arrow = e.add_connection(&source, &target).unwrap();
            let drawn = drawn_arrows(&e, e.layout());
            let look = &drawn.iter().find(|a| a.id == arrow).unwrap().look;
            let laid = e.laid(&target).unwrap().clone();
            let figure = figure_of(&laid.el).unwrap();
            let rect = hiero_core::figures::figure_rect(laid.rect, figure);
            let badge = look_of(&e, &laid).look.figure_badge.unwrap().rect;
            assert!((look.from.y - look.to.y).abs() < 1e-6, "{figure:?} level");
            // The tip is on the figure's outline, not in the space beside it.
            let inset = figure.side_inset();
            assert!(
                (look.to.x - (rect.right() - inset)).abs() < 1e-6,
                "{figure:?}"
            );
            // Neither the line nor the head touches the count, which is level with the foot.
            let head = Marker::SmallArrowhead.size();
            let line = Rect::new(look.to.x, look.to.y - 1.0, look.from.x - look.to.x, 2.0);
            let tip = Rect::new(look.to.x, look.to.y - head / 2.0, head, head);
            assert!(!line.overlaps(&badge), "{figure:?}: {line:?} {badge:?}");
            assert!(!tip.overlaps(&badge), "{figure:?}: {tip:?} {badge:?}");
            assert_eq!(badge.bottom(), rect.bottom());
        }
    }

    #[test]
    fn a_zone_with_a_firewall_shows_one_where_each_arrow_comes_in() {
        let mut e =
            Engine::<Physical>::new_diagram(PhysicalColors::default()).with_measure(&ESTIMATE);
        let zone = |e: &Engine<Physical>, label: &str| {
            e.elements()
                .iter()
                .find(|z| z.label == label)
                .unwrap()
                .id
                .clone()
        };
        let (end_user, business) = (zone(&e, "End User"), zone(&e, "Business"));
        let add = |e: &mut Engine<Physical>, zone: &ElementId, kind| {
            e.select(zone);
            e.add_at_free_position(kind);
            e.selection[0].clone()
        };
        let user = add(&mut e, &end_user, PhysicalKind::User);
        let server = add(&mut e, &business, PhysicalKind::Server);
        let other = add(&mut e, &business, PhysicalKind::Server);
        let incoming = e.add_connection(&user, &server).unwrap();
        e.add_connection(&server, &other).unwrap();
        let outgoing = e.add_connection(&other, &user).unwrap();
        let firewalls = |e: &Engine<Physical>| {
            let drawn = drawn_arrows(e, e.layout());
            (edge_firewalls(e, e.layout(), &drawn), drawn)
        };
        // Without the flag there are none.
        assert!(firewalls(&e).0.is_empty());
        let plain = scene_to_svg("Infra", &scene(&e));

        e.replace(&business, |mut z| {
            z.props.firewall = true;
            z
        });
        // Only the arrow from outside gets one, not the one inside or the one going out.
        let (walls, drawn) = firewalls(&e);
        assert_eq!(walls.len(), 1);
        assert!(walls[0].id.to_string().starts_with(&incoming.to_string()));
        // Centred on the zone's edge, on the arrow's line.
        let rect = e.laid(&business).unwrap().rect;
        let arrow = drawn
            .iter()
            .find(|a| a.id == incoming)
            .unwrap()
            .look
            .clone();
        let at = walls[0].rect.center();
        assert!((at.y - rect.y).abs() < 1e-6, "{at:?} on {rect:?}");
        let cross = (arrow.to.x - arrow.from.x) * (at.y - arrow.from.y)
            - (arrow.to.y - arrow.from.y) * (at.x - arrow.from.x);
        assert!(cross.abs() < 1e-6);
        // Drawn in the SVG and the draw.io file.
        assert!(scene_to_svg("Infra", &scene(&e)).len() > plain.len());
        // Two bricks tall, rather than a firewall element's four, in draw.io too.
        assert_eq!(
            walls[0].look.shape,
            Shape::Physical(PhysicalFigure::LowFirewall)
        );
        assert_eq!(walls[0].rect.height, 21.0);
        let xml = to_drawio(&e, "Infra", None);
        assert!(xml.contains(&walls[0].id.to_string()));
        let cell = xml
            .lines()
            .skip_while(|l| !l.contains(&walls[0].id.to_string()))
            .nth(1)
            .unwrap();
        assert!(cell.contains(r#"width="58" height="21""#), "{cell}");

        // The arrow going out, drawn both ways, now comes in too.
        let props = e.connection(&outgoing).unwrap().props.clone();
        let back = e.add_connection(&user, &other).unwrap();
        e.set_connection_props(&back, props);
        assert_eq!(firewalls(&e).0.len(), 2);

        // A line both ways between two such zones that touch crosses both at one point, so it
        // gets one firewall.
        let perimeter = zone(&e, "Perimeter");
        e.replace(&perimeter, |mut z| {
            z.props.firewall = true;
            z
        });
        let front = add(&mut e, &perimeter, PhysicalKind::Server);
        e.add_connection(&front, &server).unwrap();
        e.add_connection(&server, &front).unwrap();
        let (walls, drawn) = firewalls(&e);
        assert_eq!(walls.len(), 3);
        // No protocol and port is hidden under a firewall.
        for tag in drawn.iter().filter_map(|a| a.look.tag.as_ref()) {
            assert!(walls.iter().all(|w| !w.rect.overlaps(&tag.rect)), "{tag:?}");
        }

        // Unless it's been moved there by hand: one moved along its line stays where it's put.
        let wall = &walls[0];
        let arrow = drawn
            .iter()
            .find(|a| wall.id.to_string().starts_with(&a.id.to_string()))
            .unwrap();
        let at = hiero_core::arrow_path::position_along_polyline(
            &arrow.look.polyline(),
            wall.rect.center(),
        );
        assert_ne!(at, 50);
        e.set_label_position(&arrow.id, LabelPart::Label, Some(at));
        let (walls, drawn) = firewalls(&e);
        let moved = drawn.iter().find(|a| a.id == arrow.id).unwrap();
        let tag = moved.look.tag.as_ref().unwrap();
        assert_eq!(tag.rect.center(), moved.look.point_at(at));
        assert!(walls.iter().any(|w| w.rect.overlaps(&tag.rect)), "{tag:?}");
    }
}
