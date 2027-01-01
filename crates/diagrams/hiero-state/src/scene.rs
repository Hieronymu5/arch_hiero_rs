//! How a state diagram is drawn: states as rounded boxes, starts and ends as circles, forks
//! and joins as bars, groups as see-through areas, and transitions with their actions on them.

use std::collections::{HashMap, HashSet};

use hiero_core::arrow_path::{AnchorContext, Bendable, End, Routing, self_loop};
use hiero_core::drawn_arrow::{DrawnArrow, draw_with_arrows, ends_of};
use hiero_core::engine::{Conn, DiagramType, Engine, LabelPart, Laid};
use hiero_core::geometry::{Point, Rect};
use hiero_core::look::{
    ARROWS, ArrowJoin, ArrowLook, DiagramColors, Look, LookElement, NameAt, Shape,
};
use hiero_core::model::ElementId;
use hiero_core::name_align::NameAlign;
use hiero_core::routing::{Route, route_connections_centred};
use hiero_core::scene::Scene;
use hiero_core::state_shapes::{StateShape, circle_edge};

use crate::model::{State, description_size};

/// How round a state's and a group's corners are.
const RADIUS: f64 = 12.0;
/// How opaque a group's fill is, so what's under it shows.
const GROUP_OPACITY: f64 = 0.3;
/// The size of a transition's action: as large as a state's name, as it matters as much.
pub const ACTION_SIZE: f64 = 16.0;

/// The colours the shared drawing code takes. Elements set their own; these are for arrows.
pub fn colors() -> DiagramColors {
    DiagramColors {
        borders: ARROWS.into(),
        lines: ARROWS.into(),
        ..DiagramColors::default()
    }
}

/// Where a group's name sits.
fn name_at(element: &Laid<State>) -> NameAt {
    let props = &element.el.props;
    match (props.name_position, props.name_align) {
        (None, None) => NameAt::TopLeft,
        (None, Some(NameAlign::Center)) => NameAt::TopMiddle,
        (None, Some(NameAlign::Right)) => NameAt::TopRight,
        (Some(_), None) => NameAt::BottomLeft,
        (Some(_), Some(NameAlign::Center)) => NameAt::BottomCenter,
        (Some(_), Some(NameAlign::Right)) => NameAt::BottomRight,
    }
}

/// How an element looks.
pub fn look_of(element: &Laid<State>) -> LookElement {
    let kind = element.el.kind;
    let props = &element.el.props;
    let size = props.font_size();
    let look = match (props.shape_of(kind), props.color_of(kind)) {
        (Some(shape), _) => Look::new(Shape::State(shape)),
        (None, color) => {
            let colors = color.unwrap_or(crate::model::Color::Blue).colors();
            let group = kind == crate::model::StateKind::Group;
            Look {
                fill: Some(colors.fill.into()),
                border_color: Some(colors.border.into()),
                corner_radius: Some(RADIUS),
                name_size: Some(f64::from(size)),
                description_size: Some(description_size(size)),
                divider: !group,
                dashed: group,
                fill_opacity: group.then_some(GROUP_OPACITY),
                name_at: name_at(element),
                ..Look::new(if group { Shape::Container } else { Shape::Box })
            }
        }
    };
    let description = element.el.description.clone();
    LookElement {
        id: element.el.id.clone(),
        parent_id: None,
        label: element.el.label.clone(),
        description: description.filter(|d| element.info.has_description && !d.trim().is_empty()),
        look,
        rect: element.rect,
    }
}

/// What a transition joins at one end: where it's met, and its circle, if it's one.
#[derive(Clone, Copy)]
struct Met {
    rect: Rect,
    circle: bool,
}

impl Met {
    fn new(eng: &Engine<State>, element: &Laid<State>) -> Self {
        Self {
            rect: State::arrow_rect(eng, element),
            circle: element
                .el
                .props
                .shape_of(element.el.kind)
                .is_some_and(StateShape::is_circle),
        }
    }

    /// `point` on its border, on the line from its middle to `toward`: on its edge, for a
    /// circle.
    fn edge(self, point: Point, toward: Point) -> Point {
        if self.circle {
            circle_edge(self.rect, point, toward)
        } else {
            point
        }
    }
}

/// A transition between two elements, along `route` or through its own corners.
fn bend_between(
    eng: &Engine<State>,
    c: &Conn<State>,
    route: &Route,
    (source, target): (Met, Met),
) -> Bendable {
    let line = eng.route_of(c);
    // A straight or curved one points at a circle's middle; an elbowed one meets its side.
    let (from, to) = if line.routing == Routing::Elbow {
        (
            source.edge(route.from, route.from),
            target.edge(route.to, route.to),
        )
    } else {
        (
            source.edge(route.from, route.to),
            target.edge(route.to, route.from),
        )
    };
    let context =
        AnchorContext::new(source.rect, target.rect).resolving(move |end, _side, point| {
            let met = if end == End::From { source } else { target };
            met.edge(point, point)
        });
    Bendable::new(
        (from, route.from_side),
        (to, route.to_side),
        Some(context),
        &line,
    )
}

/// Every transition whose elements are laid out.
pub fn drawn_arrows(eng: &Engine<State>, layout: &[Laid<State>]) -> Vec<DrawnArrow> {
    let met: HashMap<&ElementId, Met> = layout.iter().map(|e| (e.id(), Met::new(eng, e))).collect();
    let rects: HashMap<ElementId, Rect> =
        met.iter().map(|(id, m)| ((*id).clone(), m.rect)).collect();
    let circles: HashSet<ElementId> = met
        .iter()
        .filter(|(_, m)| m.circle)
        .map(|(id, _)| (*id).clone())
        .collect();
    let routes = route_connections_centred(&rects, &ends_of(eng.connections()), &circles);
    let mut loops: HashMap<&ElementId, usize> = HashMap::new();
    eng.connections()
        .iter()
        .filter_map(|c| {
            let (source, target) = (*met.get(&c.source_id)?, *met.get(&c.target_id)?);
            let bend = if c.source_id == c.target_id {
                let index = loops.entry(&c.source_id).or_default();
                *index += 1;
                self_loop(&eng.route_of(c), source.rect, *index - 1).0
            } else {
                bend_between(eng, c, routes.get(&c.id)?, (source, target))
            };
            Some(DrawnArrow::new(
                c,
                bend,
                ArrowLook {
                    label: c.props.label.clone(),
                    label_size: Some(ACTION_SIZE),
                    label_position: Some(eng.label_position_of(c, LabelPart::Label).unwrap_or(50)),
                    join: Some(ArrowJoin::new(&c.id, &c.source_id, &c.target_id, "")),
                    ..ArrowLook::default()
                },
            ))
        })
        .collect()
}

/// The diagram drawn from `layout`, such as the engine's, or one being dragged.
pub fn scene_of(eng: &Engine<State>, layout: &[Laid<State>]) -> Scene {
    let elements: Vec<LookElement> = layout.iter().map(look_of).collect();
    let arrows = drawn_arrows(eng, layout)
        .into_iter()
        .map(|a| (a.id, a.look));
    draw_with_arrows(eng, &elements, arrows, &colors())
}

/// The diagram as it's stored, drawn.
pub fn scene(eng: &Engine<State>) -> Scene {
    scene_of(eng, eng.layout())
}
