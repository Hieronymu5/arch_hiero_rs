//! How a physical diagram is drawn: networks and zones as square regions with their names in
//! their corners, the figures with their names on the zones' colour, and arrows with their
//! protocol and port.

use std::collections::HashMap;

use hiero_core::arrow_labels::{CONNECTOR_BOX_FONT_SIZE, PHYSICAL_TAG_BOX, box_placement_at};
use hiero_core::arrow_path::{
    AnchorContext, Bendable, End, fraction_along_polyline, point_along_polyline, polyline_length,
};
use hiero_core::color::{black_or_white, border_for, readable_text};
use hiero_core::drawn_arrow::{draw_with_arrows, ends_of};
use hiero_core::engine::{El, Engine, LabelPart, Laid};
use hiero_core::figures::figure_rect;
use hiero_core::geometry::{Point, Rect, round2};
use hiero_core::look::{
    ArrowJoin, ArrowLook, ArrowTag, DiagramColors, Look, LookElement, NameAt, Shape, draw_element,
    figure_badge_rect, figure_name_bottom, physical_figure_bounds,
};
use hiero_core::model::{ConnectionId, ElementId};
use hiero_core::name_align::NameAlign;
use hiero_core::routing::{Route, Side, route_connections};
use hiero_core::scene::{Scene, placed_texts};
use hiero_core::text::{MeasureText, Weight};

use crate::icons::Icon;
use crate::model::{
    BLUE_ZONE, GENERIC_DATABASE, NamePosition, Physical, PhysicalKind, PhysicalProps, ZoneColorInfo,
};
use crate::rules::{database_of, figure_of, instance_count_of};
use crate::zones::{holds_stack, is_overlay, is_stacked};

mod firewalls;

pub use firewalls::edge_firewalls;
use firewalls::{firewall_points, firewall_rect};

/// How far under a figure's name an arrow at its bottom ends, so it almost touches it.
const NAME_CLEARANCE: f64 = 2.0;

/// The size of a network's name, in its top-left corner.
const NETWORK_NAME_SIZE: f64 = 16.0;

/// How thick networks' outlines and the lines between their zones are: half a pixel thinner
/// than the diagram's lines, and at least 1.
pub fn network_line_width(weight: hiero_core::model::LineWeight) -> f64 {
    (weight.width() - 0.5).max(1.0)
}

/// The colours of a zone outside a network, in its own colour or blue. Unset otherwise.
fn zone_color_of(eng: &Engine<Physical>, element: &El<Physical>) -> Option<ZoneColorInfo> {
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

/// Where a zone's name is drawn, at `position`, aligned as it says.
fn zone_name_at(props: &PhysicalProps, position: NamePosition) -> NameAt {
    match (position, props.name_align) {
        (NamePosition::Top, None) => NameAt::TopLeft,
        (NamePosition::Top, Some(NameAlign::Center)) => NameAt::TopMiddle,
        (NamePosition::Top, Some(NameAlign::Right)) => NameAt::TopRight,
        (NamePosition::Bottom, None) => NameAt::BottomLeft,
        (NamePosition::Bottom, Some(NameAlign::Center)) => NameAt::BottomCenter,
        (NamePosition::Bottom, Some(NameAlign::Right)) => NameAt::BottomRight,
    }
}

/// Where a zone's name sits: at the top on its own, or at the bottom in a network, unless it
/// says otherwise.
pub fn zone_name_position(eng: &Engine<Physical>, zone: &El<Physical>) -> NamePosition {
    let usual = if is_stacked(eng, zone) {
        NamePosition::Bottom
    } else {
        NamePosition::Top
    };
    zone.props.name_position.unwrap_or(usual)
}

/// How an element looks.
pub fn look_of(eng: &Engine<Physical>, element: &Laid<Physical>) -> LookElement {
    let colors = eng.colors();
    let kind = element.el.kind;
    let props = &element.el.props;
    let icon = props.icon().filter(|_| kind.has_icon()).map(Icon::uri);
    // Networks' outlines and the lines between their zones are thinner than other lines.
    let network_line = (holds_stack(eng, &element.el) || is_stacked(eng, &element.el))
        .then(|| network_line_width(eng.line_weight()));
    let look = if element.is_region {
        if let Some(zone) = zone_color_of(eng, &element.el) {
            // A zone on its own: a rounded box with a dashed border, named top-left unless
            // it says otherwise.
            Look {
                fill: Some(zone.fill.into()),
                fill_opacity: is_overlay(&element.el).then_some(OVERLAY_FILL_OPACITY),
                text_color: Some(zone.border.into()),
                border_color: Some(zone.border.into()),
                dashed: true,
                square: false,
                name_at: zone_name_at(props, zone_name_position(eng, &element.el)),
                name_size: Some(f64::from(props.font_size())),
                icon,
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
                icon,
                name_at: if kind == PhysicalKind::Zone {
                    zone_name_at(props, zone_name_position(eng, &element.el))
                } else {
                    NameAt::TopLeft
                },
                // A network's name in the middle of its header, above its zones.
                name_band: (kind == PhysicalKind::Network).then_some(element.header),
                name_size: Some(if kind == PhysicalKind::Zone {
                    f64::from(props.font_size())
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
            icon,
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

/// How opaque an overlay's fill is, so what's under it shows through.
const OVERLAY_FILL_OPACITY: f64 = 0.3;

/// How far either side of an overlay's border it can be picked.
const OVERLAY_EDGE: f64 = 5.0;

/// Whether `p` is on `element`, to pick it with the pointer: in the box it's selected in, or for
/// an overlay, on its border or its name, so what's under it can be picked through it.
pub fn is_at(eng: &Engine<Physical>, element: &Laid<Physical>, p: Point) -> bool {
    if !is_overlay(&element.el) {
        return selection_box(eng, element).contains_point(p);
    }
    let rect = element.rect;
    if !rect.expand(OVERLAY_EDGE).contains_point(p) {
        return false;
    }
    if !rect.expand(-OVERLAY_EDGE).contains_point(p) {
        return true;
    }
    let drawn = draw_element(
        &look_of(eng, element),
        eng.measure(),
        &base_colors(eng),
        eng.line_weight(),
    );
    placed_texts(&drawn)
        .iter()
        .any(|text| text.rect(eng.measure()).contains_point(p))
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
    let ends = ends_of(
        eng.connections()
            .iter()
            .filter(|c| !drawn_by.contains_key(&c.id)),
    );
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
    let arrows = drawn.into_iter().map(|a| (a.id, a.look));
    let colors = base_colors(eng);
    let weight = eng.line_weight();
    let mut scene = draw_with_arrows(eng, &elements, arrows, &colors);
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

#[cfg(test)]
mod tests;
