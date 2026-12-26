//! The flowchart's rules: what a new diagram starts with, where arrows can go, the labels a
//! decision's arrows start with, how connectors are named, how pools and their lanes behave
//! (see `lanes`), and how elements are checked and read to screen readers.

use std::collections::HashMap;

use hiero_core::engine::{
    Conn, Created, DiagramType, Dir, El, Engine, Laid, Placement, ResizeLimits, validate_label,
    validate_length,
};
use hiero_core::file_check::{Field, FieldRule};
use hiero_core::geometry::{Point, Rect};
use hiero_core::layout::snap_to_grid_by;
use hiero_core::model::{DiagramTypeId, Element, ElementId, KindInfo, NoColors};

use crate::lanes::{
    constrain_lane, fill_pool, index_at, keep_inside, lane_step, lanes_in, move_in_pool,
    new_lane_rect, pool_of, starting_lanes, step_out_of_lane, turned,
};
use crate::model::{
    CONNECTOR_NAME_MAX, FlowColor, Flowchart, FlowchartArrow, FlowchartKind, FlowchartProps,
    LABEL_MAX, NameAlign, Orientation, PALETTE, TERMINAL_SIZE,
};

type FEngine = Engine<Flowchart>;
type FLaid = Laid<Flowchart>;

const NAME_ALIGN: Field = Field::new(
    "nameAlign",
    FieldRule::OneOf {
        values: &["center", "right"],
        default: Some("left"),
    },
)
.noted("how the title is aligned across its top");

/// A pool's fields: which way its lanes run, and how its title is aligned.
const POOL_FIELDS: &[Field] = &[
    Field::new(
        "orientation",
        FieldRule::OneOf {
            values: &["vertical"],
            default: Some("horizontal"),
        },
    )
    .noted("lanes are columns and the flow goes down")
    .unset("rows, the flow going right"),
    NAME_ALIGN,
];

/// A lane's field: how its title is aligned.
const LANE_FIELDS: &[Field] = &[NAME_ALIGN];

/// A step's `color` field: any flowchart colour but `default`, its kind's own, which is left
/// out.
macro_rules! color_field {
    ($default:literal, [$($value:literal),*]) => {
        const { &[Field::new("color", FieldRule::OneOf {
                values: &[$($value),*],
                default: Some($default),
            })] }
    };
}

/// The `color` field of a step whose kind is drawn in `default` unless set.
const fn color_fields(default: FlowColor) -> &'static [Field] {
    match default {
        FlowColor::Blue => color_field!(
            "blue",
            [
                "green", "red", "yellow", "orange", "purple", "teal", "cream", "grey", "white"
            ]
        ),
        FlowColor::Green => color_field!(
            "green",
            [
                "blue", "red", "yellow", "orange", "purple", "teal", "cream", "grey", "white"
            ]
        ),
        FlowColor::Red => color_field!(
            "red",
            [
                "blue", "green", "yellow", "orange", "purple", "teal", "cream", "grey", "white"
            ]
        ),
        FlowColor::Yellow => color_field!(
            "yellow",
            [
                "blue", "green", "red", "orange", "purple", "teal", "cream", "grey", "white"
            ]
        ),
        FlowColor::Orange => color_field!(
            "orange",
            [
                "blue", "green", "red", "yellow", "purple", "teal", "cream", "grey", "white"
            ]
        ),
        FlowColor::Purple => color_field!(
            "purple",
            [
                "blue", "green", "red", "yellow", "orange", "teal", "cream", "grey", "white"
            ]
        ),
        FlowColor::Teal => color_field!(
            "teal",
            [
                "blue", "green", "red", "yellow", "orange", "purple", "cream", "grey", "white"
            ]
        ),
        FlowColor::Cream => color_field!(
            "cream",
            [
                "blue", "green", "red", "yellow", "orange", "purple", "teal", "grey", "white"
            ]
        ),
        FlowColor::Grey => color_field!(
            "grey",
            [
                "blue", "green", "red", "yellow", "orange", "purple", "teal", "cream", "white"
            ]
        ),
        FlowColor::White => color_field!(
            "white",
            [
                "blue", "green", "red", "yellow", "orange", "purple", "teal", "cream", "grey"
            ]
        ),
    }
}

/// A step's properties as stored: its colour left out at its kind's own, a pool's orientation
/// only on a pool, and a title's alignment only on a pool or lane, so every look has one
/// spelling.
pub fn kept(kind: FlowchartKind, props: FlowchartProps) -> FlowchartProps {
    FlowchartProps {
        orientation: props.orientation.filter(|_| kind == FlowchartKind::Pool),
        name_align: props.name_align.filter(|_| kind.is_swimlane()),
        color: props
            .color
            .filter(|c| kind.default_color().is_some_and(|d| d != *c)),
    }
}

const ARROW_FIELDS: &[Field] = &[Field::new(
    "label",
    FieldRule::Text {
        name: "Label",
        max: LABEL_MAX,
    },
)
.noted("such as \"Yes\" or \"No\"")];

/// Where a new diagram's Start and End go: a grid square and more from the corner, side by
/// side with room for a step between them.
const START_AT: (f64, f64) = (80.0, 80.0);
const END_AT: (f64, f64) = (480.0, 80.0);

/// The labels a decision's first arrows out start with.
const DECISION_LABELS: [&str; 2] = ["Yes", "No"];

/// An arrow as stored: its label trimmed, and left out when blank.
pub fn normalized_arrow(arrow: FlowchartArrow) -> FlowchartArrow {
    FlowchartArrow {
        label: arrow
            .label
            .map(|t| t.trim().to_owned())
            .filter(|t| !t.is_empty()),
        ..arrow
    }
}

/// Such as "To Ship order: Yes", for the list of an element's arrows.
pub fn arrow_title(arrow: &FlowchartArrow, outgoing: bool, other: &str) -> String {
    let mut out = format!("{} {other}", if outgoing { "To" } else { "From" });
    if let Some(label) = &arrow.label {
        out.push_str(&format!(": {label}"));
    }
    out
}

/// The name a new connector takes: the name of the first connector without its other end
/// yet, so the second of a pair matches the first, or else the first letter no connector has.
pub fn next_connector_name(elements: &[El<Flowchart>]) -> String {
    let names: Vec<&str> = elements
        .iter()
        .filter(|e| e.kind == FlowchartKind::Connector)
        .map(|e| e.label.as_str())
        .collect();
    if let Some(alone) = names
        .iter()
        .find(|n| names.iter().filter(|m| m == n).count() == 1)
    {
        return (*alone).to_owned();
    }
    ('A'..='Z')
        .map(String::from)
        .find(|letter| !names.contains(&letter.as_str()))
        .unwrap_or_else(|| "A".into())
}

fn new_element(eng: &mut Engine<Flowchart>, kind: FlowchartKind, at: (f64, f64)) -> El<Flowchart> {
    Element {
        id: ElementId(eng.new_id()),
        kind,
        label: Flowchart::info(kind).entry_label().to_owned(),
        description: None,
        parent_id: None,
        sub_diagram_id: None,
        tags: Vec::new(),
        props: FlowchartProps::default(),
        width: None,
        height: None,
        x: at.0,
        y: at.1,
    }
}

/// An element of `kind` named `label` in `parent`, at `rect`, its size kept.
fn placed(
    eng: &mut FEngine,
    kind: FlowchartKind,
    label: &str,
    parent: Option<ElementId>,
    rect: Rect,
) -> El<Flowchart> {
    Element {
        label: label.to_owned(),
        parent_id: parent,
        width: Some(rect.width),
        height: Some(rect.height),
        ..new_element(eng, kind, (rect.x, rect.y))
    }
}

/// A pool at `at`, with its two lanes.
fn new_pool(eng: &mut FEngine, at: Point) -> Created<Flowchart> {
    let at = snap_to_grid_by(at, hiero_core::geometry::MOVE_STEP);
    let pool = new_element(eng, FlowchartKind::Pool, (at.x, at.y));
    let mut added = vec![pool.clone()];
    for (label, rect) in starting_lanes(at) {
        added.push(placed(
            eng,
            FlowchartKind::Lane,
            label,
            Some(pool.id.clone()),
            rect,
        ));
    }
    Created {
        added,
        existing: None,
    }
}

/// A lane after the last of `pool`'s, named after its place, such as "Lane 3".
fn new_lane(eng: &mut FEngine, pool: &FLaid) -> Created<Flowchart> {
    let rect = new_lane_rect(eng, pool);
    let label = format!("Lane {}", lanes_in(eng, pool.id()).len() + 1);
    let lane = placed(
        eng,
        FlowchartKind::Lane,
        &label,
        Some(pool.id().clone()),
        rect,
    );
    Created {
        added: vec![lane],
        existing: None,
    }
}

/// Removes a lane, giving its steps to the lane before it (or after it), where they keep
/// their place in the lane. Removing a pool's last lane removes the pool, and its steps stay.
fn remove_lane(eng: &mut FEngine, lane: &FLaid) {
    let Some(pool) = pool_of(eng, lane).cloned() else {
        eng.base_remove(lane.id());
        return;
    };
    let lanes: Vec<FLaid> = lanes_in(eng, pool.id()).into_iter().cloned().collect();
    let index = lanes.iter().position(|l| l.id() == lane.id()).unwrap_or(0);
    let heir = if index > 0 {
        lanes.get(index - 1)
    } else {
        lanes.get(1)
    }
    .cloned();
    let Some(heir) = heir else {
        remove_pool(eng, &pool);
        return;
    };
    let (dx, dy) = (heir.rect.x - lane.rect.x, heir.rect.y - lane.rect.y);
    let vertical = crate::lanes::is_vertical(&pool.el);
    let elements = eng
        .elements()
        .iter()
        .filter(|e| e.id != *lane.id())
        .cloned()
        .map(|mut e| {
            if e.parent_id.as_ref() == Some(lane.id()) {
                e.parent_id = Some(heir.id().clone());
                // Along the pool the step moves into the heir; across it, it stays put.
                if vertical {
                    e.x += dx;
                } else {
                    e.y += dy;
                }
            }
            e
        })
        .collect();
    eng.set_elements(elements);
    eng.remove_connections_of(lane.id());
    eng.clear_selection();
    eng.announcement = format!(
        "{} removed; its steps moved to {}.",
        lane.el.label, heir.el.label
    );
}

/// Removes a pool and its lanes. Their steps stay on the diagram, free-form, with their
/// arrows.
fn remove_pool(eng: &mut FEngine, pool: &FLaid) {
    let lanes: Vec<ElementId> = eng
        .elements()
        .iter()
        .filter(|e| e.parent_id.as_ref() == Some(pool.id()))
        .map(|e| e.id.clone())
        .collect();
    let gone = |id: &ElementId| id == pool.id() || lanes.contains(id);
    let elements = eng
        .elements()
        .iter()
        .filter(|e| !gone(&e.id))
        .cloned()
        .map(|e| {
            if e.parent_id.as_ref().is_some_and(gone) {
                e.with_parent(None)
            } else {
                e
            }
        })
        .collect();
    eng.set_elements(elements);
    eng.remove_connections_of(pool.id());
    eng.clear_selection();
    eng.announcement = format!("{} and its lanes removed.", pool.el.label);
}

/// Such as "arrow to Ship order, labelled Yes", for screen readers.
fn arrow_details(eng: &Engine<Flowchart>, element: &Laid<Flowchart>) -> Vec<String> {
    let label = |id: &ElementId| eng.label_of(id).unwrap_or_default().to_owned();
    let labelled = |c: &Conn<Flowchart>| {
        c.props
            .label
            .as_ref()
            .map(|l| format!(", labelled {l}"))
            .unwrap_or_default()
    };
    eng.connections()
        .iter()
        .filter_map(|c| {
            if c.source_id == *element.id() {
                Some(format!("arrow to {}{}", label(&c.target_id), labelled(c)))
            } else if c.target_id == *element.id() {
                Some(format!("arrow from {}{}", label(&c.source_id), labelled(c)))
            } else {
                None
            }
        })
        .collect()
}

impl DiagramType for Flowchart {
    const PROPS_DOC: &'static str = crate::model::PROPS_DOC;
    const ID: DiagramTypeId = DiagramTypeId::Flowchart;
    type Kind = FlowchartKind;
    type Props = FlowchartProps;
    type Arrow = FlowchartArrow;
    type Colors = NoColors;

    const ARROW_FIELDS: &'static [Field] = ARROW_FIELDS;

    hiero_core::arrow_route_methods!(FlowchartArrow);

    fn normalized_arrow(arrow: FlowchartArrow) -> FlowchartArrow {
        normalized_arrow(arrow)
    }

    fn palette() -> &'static [KindInfo<FlowchartKind>] {
        &PALETTE
    }

    /// A Start and an End, side by side, with nothing between them yet.
    fn starting_elements(eng: &mut Engine<Self>) -> Vec<El<Self>> {
        let start = new_element(eng, FlowchartKind::Start, START_AT);
        let end = new_element(eng, FlowchartKind::End, END_AT);
        debug_assert!(START_AT.0 + TERMINAL_SIZE.width < END_AT.0);
        vec![start, end]
    }

    fn file_fields(kind: FlowchartKind) -> &'static [Field] {
        match kind.default_color() {
            Some(default) => color_fields(default),
            None if kind == FlowchartKind::Pool => POOL_FIELDS,
            None => LANE_FIELDS,
        }
    }

    /// A pool starts with two lanes. A lane goes after the last lane of the pool it's dropped
    /// on, or of the first pool; with no pool, a new pool is added with its two lanes. A
    /// connector is named to pair up with the last one, or with a new letter.
    fn created(
        eng: &mut Engine<Self>,
        kind: &'static KindInfo<FlowchartKind>,
        placement: Placement,
    ) -> Created<Self> {
        match kind.kind {
            FlowchartKind::Pool => new_pool(eng, placement.position),
            FlowchartKind::Lane => {
                let pool = placement
                    .parent_id
                    .as_ref()
                    .and_then(|p| eng.laid(p))
                    .filter(|p| p.el.kind == FlowchartKind::Pool)
                    .or_else(|| {
                        eng.layout()
                            .iter()
                            .find(|e| e.el.kind == FlowchartKind::Pool)
                    })
                    .cloned();
                match pool {
                    Some(pool) => new_lane(eng, &pool),
                    None => new_pool(eng, placement.position),
                }
            }
            _ => {
                let name = next_connector_name(eng.elements());
                let mut created = eng.base_created(kind, placement);
                if let Some(first) = created
                    .added
                    .first_mut()
                    .filter(|e| e.kind == FlowchartKind::Connector)
                {
                    first.label = name;
                }
                created
            }
        }
    }

    /// An element in a container its kind can't be in, such as a step saved in a pool rather
    /// than a lane, is shown on its own. Lanes fill their pools.
    fn arrange(_eng: &FEngine, elements: Vec<El<Self>>) -> Vec<El<Self>> {
        let kinds: HashMap<ElementId, FlowchartKind> =
            elements.iter().map(|e| (e.id.clone(), e.kind)).collect();
        let held: Vec<El<Self>> = elements
            .into_iter()
            .map(|e| {
                let can_hold = e
                    .parent_id
                    .as_ref()
                    .and_then(|p| kinds.get(p))
                    .is_none_or(|parent| Self::info(*parent).can_contain.contains(&e.kind));
                if can_hold { e } else { e.with_parent(None) }
            })
            .collect();
        let pools: Vec<ElementId> = held
            .iter()
            .filter(|e| e.kind == FlowchartKind::Pool)
            .map(|e| e.id.clone())
            .collect();
        pools.iter().fold(held, fill_pool)
    }

    /// Resizing a pool shares its new size among its lanes, in proportion; resizing a lane
    /// resizes its pool to match.
    fn resized(
        eng: &FEngine,
        elements: Vec<El<Self>>,
        id: &ElementId,
        rect: Rect,
    ) -> Vec<El<Self>> {
        match crate::lanes::resized(eng, &elements, id, rect) {
            Some(resized) => resized,
            None => eng.base_resized(elements, id, rect),
        }
    }

    /// A pool can't shrink past what its lanes need to hold their steps.
    fn resize_limits(eng: &FEngine, element: &FLaid) -> ResizeLimits {
        (element.el.kind == FlowchartKind::Pool)
            .then(|| crate::lanes::resize_limits(eng, element))
            .flatten()
            .unwrap_or_else(|| eng.base_resize_limits(element))
    }

    /// A lane stays in its pool, moving only along it. A step in a lane stays within it.
    fn constrain_move(eng: &FEngine, element: &FLaid, placement: Placement) -> Placement {
        if let Some(pool) = pool_of(eng, element) {
            return constrain_lane(pool, element, &placement);
        }
        match placement.parent_id.as_ref().and_then(|p| eng.laid(p)) {
            Some(parent) => Placement {
                position: keep_inside(placement.position, element.rect.size(), parent),
                ..placement
            },
            None => placement,
        }
    }

    /// A lane dragged in its pool takes the place where its middle lands.
    fn commit_move(
        eng: &mut FEngine,
        id: &ElementId,
        placement: Placement,
        with: Option<El<Self>>,
    ) {
        let lane = eng.laid(id).cloned();
        let pool = lane.as_ref().and_then(|l| pool_of(eng, l)).cloned();
        match (lane, pool) {
            (Some(lane), Some(pool))
                if placement.parent_id.as_ref() == Some(pool.id()) && with.is_none() =>
            {
                let index = index_at(eng, &pool, &lane, placement.position);
                move_in_pool(eng, id, pool.id(), index);
            }
            _ => eng.base_commit_move(id, placement, with),
        }
    }

    /// The arrow keys along a pool swap a lane with its neighbour; the others leave it. A step
    /// against its lane's edge steps across it. Groups move as usual.
    fn element_key(eng: &mut FEngine, id: &ElementId, dir: Dir, _shift: bool) -> bool {
        if eng.in_group(id) {
            return false;
        }
        let Some(element) = eng.laid(id).cloned() else {
            return false;
        };
        let Some(pool) = pool_of(eng, &element).cloned() else {
            return step_out_of_lane(eng, &element, dir);
        };
        let lanes = lanes_in(eng, pool.id());
        let Some(position) = lanes.iter().position(|e| e.id() == id) else {
            return true;
        };
        let step = lane_step(&pool, dir);
        let index = position as i64 + step;
        if step != 0 && index >= 0 && (index as usize) < lanes.len() {
            move_in_pool(eng, id, pool.id(), index as usize);
        }
        true
    }

    /// A removed lane's steps go to the lane before it, or the one after; removing a pool's
    /// last lane removes the pool. A removed pool's steps stay on the diagram, free-form.
    fn remove(eng: &mut FEngine, id: &ElementId) {
        let Some(element) = eng.laid(id).cloned() else {
            return;
        };
        match element.el.kind {
            FlowchartKind::Lane => remove_lane(eng, &element),
            FlowchartKind::Pool => remove_pool(eng, &element),
            _ => eng.base_remove(id),
        }
    }

    /// A step dropped in a lane sits within it.
    fn drop_position(
        eng: &FEngine,
        kind: &'static KindInfo<FlowchartKind>,
        position: Point,
        parent: &FLaid,
    ) -> Point {
        let size = Self::new_size_of(eng, kind);
        keep_inside(
            snap_to_grid_by(
                keep_inside(position, size, parent),
                hiero_core::geometry::MOVE_STEP,
            ),
            size,
            parent,
        )
    }

    /// Turning a pool's lanes the other way keeps each step's place along the flow.
    fn apply_element(
        eng: &mut FEngine,
        id: &ElementId,
        mut with: El<Self>,
        parent_id: Option<ElementId>,
    ) {
        let Some(before) = eng.element(id).cloned() else {
            return;
        };
        with.props = kept(before.kind, with.props);
        let turn = before.kind == FlowchartKind::Pool
            && before.props.orientation != with.props.orientation;
        let label = with.label.clone();
        let orientation = with.props.orientation;
        let name_align = with.props.name_align;
        if !turn {
            let recoloured = (with.props.color != before.props.color)
                .then(|| with.props.color_of(before.kind))
                .flatten();
            let aligned =
                (with.props.name_align != before.props.name_align).then_some(with.props.name_align);
            eng.apply_changes(id, with, parent_id);
            if let Some(color) = recoloured {
                eng.announcement = format!("{label} set to {}.", color.as_str());
            } else if let Some(align) = aligned {
                eng.announcement = format!(
                    "{label}'s title aligned {}.",
                    NameAlign::label(align).to_lowercase()
                );
            }
            return;
        }
        // Turned as it was laid out, then given its new orientation.
        let elements = turned(eng, id)
            .into_iter()
            .map(|mut e| {
                if e.id == *id {
                    e.label.clone_from(&label);
                    e.props.orientation = orientation;
                    e.props.name_align = name_align;
                }
                e
            })
            .collect();
        eng.set_elements(elements);
        eng.announcement = format!(
            "{label}'s lanes now run {}.",
            Orientation::label(orientation).to_lowercase()
        );
    }

    /// Such as "Pool (vertical)" or "Process (green)": how it differs from the usual look.
    fn kind_description(_eng: &FEngine, element: &FLaid) -> String {
        let props = &element.el.props;
        match (props.orientation, props.color) {
            (Some(o), _) if element.el.kind == FlowchartKind::Pool => {
                format!("Pool ({})", Orientation::label(Some(o)).to_lowercase())
            }
            (_, Some(color)) if element.el.kind.default_color() != Some(color) => {
                format!("{} ({})", element.info.label, color.as_str())
            }
            _ => element.info.label.to_owned(),
        }
    }

    /// Nothing leads into a start or out of an end, and a note is about one element only.
    fn can_connect(eng: &Engine<Self>, source: &Laid<Self>, target: &Laid<Self>) -> bool {
        let note_taken = source.el.kind == FlowchartKind::Note
            && eng
                .connections()
                .iter()
                .any(|c| c.source_id == *source.id() && c.target_id != *target.id());
        source.id() != target.id()
            && source.info.connects_to.contains(&target.el.kind)
            && !note_taken
    }

    /// A decision's first two arrows out of it are labelled Yes and No.
    fn new_arrow(eng: &Engine<Self>, source: &ElementId, target: &ElementId) -> FlowchartArrow {
        let is =
            |id: &ElementId, kind: FlowchartKind| eng.element(id).is_some_and(|e| e.kind == kind);
        if !is(source, FlowchartKind::Decision)
            || eng.element(target).is_some_and(|e| e.kind.is_data())
        {
            return FlowchartArrow::default();
        }
        let out = eng
            .connections()
            .iter()
            .filter(|c| c.source_id == *source)
            .filter(|c| eng.element(&c.target_id).is_some_and(|e| !e.kind.is_data()))
            .count();
        FlowchartArrow {
            label: DECISION_LABELS.get(out).map(|l| (*l).to_owned()),
            ..FlowchartArrow::default()
        }
    }

    fn extra_details(eng: &Engine<Self>, element: &Laid<Self>) -> Vec<String> {
        let mut details = arrow_details(eng, element);
        if element.el.kind == FlowchartKind::Pool {
            let lanes: Vec<String> = lanes_in(eng, element.id())
                .iter()
                .map(|l| l.el.label.clone())
                .collect();
            if !lanes.is_empty() {
                details.push(format!("lanes {}", hiero_core::engine::list_labels(&lanes)));
            }
        }
        details
    }

    fn validate_element(element: &El<Self>) -> Result<(), String> {
        validate_label(&element.label)?;
        if element.kind == FlowchartKind::Connector {
            validate_length("A connector's name", &element.label, CONNECTOR_NAME_MAX)?;
        }
        Ok(())
    }

    fn validate_arrow(arrow: &FlowchartArrow) -> Result<(), String> {
        validate_length(
            "Label",
            arrow.label.as_deref().unwrap_or_default(),
            LABEL_MAX,
        )
    }
}

#[cfg(test)]
pub(crate) mod tests;
