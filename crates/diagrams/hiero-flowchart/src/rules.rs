//! The flowchart's rules: what a new diagram starts with, where arrows can go, the labels a
//! decision's arrows start with, how connectors are named, and how steps and lanes move. What
//! files hold is in `fields`, adding and removing pools and lanes in `pools` (laying them out is
//! in the crate's `lanes`), applying and checking an edit in `edits`, and what screen readers hear
//! in `spoken`.

use std::collections::HashMap;

use hiero_core::engine::{Created, DiagramType, Dir, El, Engine, Laid, Placement, ResizeLimits};
use hiero_core::file_check::Field;
use hiero_core::geometry::{Point, Rect};
use hiero_core::layout::snap_to_grid_by;
use hiero_core::model::{DiagramTypeId, Element, ElementId, KindInfo, NoColors};

use crate::lanes::{
    constrain_lane, fill_pool, index_at, keep_inside, lane_step, lanes_in, move_in_pool, pool_of,
    step_out_of_lane,
};
use crate::model::{
    Flowchart, FlowchartArrow, FlowchartKind, FlowchartProps, PALETTE, TERMINAL_SIZE,
};

mod edits;
mod fields;
mod pools;
mod spoken;

use edits::{apply_element, validate_arrow, validate_element};
pub use edits::{kept, normalized_arrow};
use fields::{ARROW_FIELDS, file_fields};
use pools::{new_lane, new_pool, remove_lane, remove_pool};
pub use spoken::arrow_title;
use spoken::{extra_details, kind_description};

type FEngine = Engine<Flowchart>;
type FLaid = Laid<Flowchart>;

/// Where a new diagram's Start and End go: a grid square and more from the corner, side by
/// side with room for a step between them.
const START_AT: (f64, f64) = (80.0, 80.0);
const END_AT: (f64, f64) = (480.0, 80.0);

/// The labels a decision's first arrows out start with.
const DECISION_LABELS: [&str; 2] = ["Yes", "No"];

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
        file_fields(kind)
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

    fn apply_element(
        eng: &mut FEngine,
        id: &ElementId,
        with: El<Self>,
        parent_id: Option<ElementId>,
    ) {
        apply_element(eng, id, with, parent_id);
    }

    fn kind_description(_eng: &FEngine, element: &FLaid) -> String {
        kind_description(element)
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
        extra_details(eng, element)
    }

    fn validate_element(element: &El<Self>) -> Result<(), String> {
        validate_element(element)
    }

    fn validate_arrow(arrow: &FlowchartArrow) -> Result<(), String> {
        validate_arrow(arrow)
    }
}

#[cfg(test)]
pub(crate) mod tests;
