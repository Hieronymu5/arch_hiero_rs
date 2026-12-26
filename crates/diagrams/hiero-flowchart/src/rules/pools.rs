//! Adding and removing pools and their lanes. How they're laid out is in `lanes`.

use hiero_core::engine::{Created, El};
use hiero_core::geometry::{Point, Rect};
use hiero_core::layout::snap_to_grid_by;
use hiero_core::model::{Element, ElementId};

use super::{FEngine, FLaid, new_element};
use crate::lanes::{lanes_in, new_lane_rect, pool_of, starting_lanes};
use crate::model::{Flowchart, FlowchartKind};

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
pub(super) fn new_pool(eng: &mut FEngine, at: Point) -> Created<Flowchart> {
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
pub(super) fn new_lane(eng: &mut FEngine, pool: &FLaid) -> Created<Flowchart> {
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
pub(super) fn remove_lane(eng: &mut FEngine, lane: &FLaid) {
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
pub(super) fn remove_pool(eng: &mut FEngine, pool: &FLaid) {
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
