//! The participants' row: how wide each is, the order they stand in, and changing places.

use hiero_core::engine::DiagramType;
use hiero_core::engine::{Dir, El};
use hiero_core::geometry::Size;
use hiero_core::model::{ElementId, KindInfo};

use super::SEngine;
use crate::model::{FIGURE, Sequence, SequenceKind};
use crate::timeline::{GAP, LEFT, TOP, box_height, left_overhang, room_for_text};

/// A component drawn as a database or storage is a figure, as an actor is.
pub(super) fn natural_size(element: &El<Sequence>, info: &'static KindInfo<SequenceKind>) -> Size {
    if element.kind == SequenceKind::Component && element.props.component_type.is_some() {
        FIGURE
    } else {
        info.size()
    }
}

/// The width an element takes: as resized, or its kind's.
pub(super) fn width_of(element: &El<Sequence>) -> f64 {
    element
        .width
        .unwrap_or_else(|| natural_size(element, Sequence::info(element.kind)).width)
}

fn center_of(element: &El<Sequence>) -> f64 {
    element.x + width_of(element) / 2.0
}

/// The participants from left to right, as indexes into `elements`.
pub(crate) fn left_to_right(elements: &[El<Sequence>]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..elements.len()).collect();
    order.sort_by(|&a, &b| {
        center_of(&elements[a])
            .total_cmp(&center_of(&elements[b]))
            .then(a.cmp(&b))
    });
    order
}

/// Where a participant stands in the row, from 1, and how many there are.
pub(super) fn place_in_row(eng: &SEngine, id: &ElementId) -> (usize, usize) {
    let elements = eng.elements();
    let order = left_to_right(elements);
    let place = order
        .iter()
        .position(|&i| elements[i].id == *id)
        .map_or(0, |p| p + 1);
    (place, elements.len())
}

/// The participants in a row along the top, in the order of their centres, each far enough
/// from the one before for the messages between them to fit their text, and each box as tall
/// as its name and description need.
pub fn arrange(eng: &SEngine, elements: Vec<El<Sequence>>) -> Vec<El<Sequence>> {
    let order = left_to_right(&elements);
    let mut out = elements.clone();
    let mut previous: Option<(&ElementId, f64, f64)> = None;
    for i in order {
        let element = &elements[i];
        let width = width_of(element);
        let center = match previous {
            // Far enough in for the notes left of it to fit.
            None => LEFT + (width / 2.0).max(left_overhang(eng, &element.id)),
            Some((left, left_center, left_width)) => {
                left_center
                    + (left_width / 2.0 + GAP + width / 2.0)
                        .max(room_for_text(eng, left, &element.id))
                        .ceil()
            }
        };
        out[i].x = center - width / 2.0;
        out[i].y = TOP;
        out[i].height = box_height(element, width, eng.measure());
        out[i].parent_id = None;
        previous = Some((&element.id, center, width));
    }
    out
}

/// Moves a participant one place left or right in the row.
pub(super) fn step_in_row(eng: &mut SEngine, id: &ElementId, dir: Dir) {
    let elements = eng.elements().to_vec();
    let order = left_to_right(&elements);
    let Some(at) = order.iter().position(|&i| elements[i].id == *id) else {
        return;
    };
    let neighbour = match dir {
        Dir::Left if at > 0 => order[at - 1],
        Dir::Right if at + 1 < order.len() => order[at + 1],
        _ => {
            let name = &elements[order[at]].label;
            eng.announcement = format!(
                "{name} is already {}.",
                if dir == Dir::Left { "first" } else { "last" }
            );
            return;
        }
    };
    // Just past the neighbour's centre, so the row puts it on the other side.
    let past = center_of(&elements[neighbour]) + if dir == Dir::Left { -1.0 } else { 1.0 };
    eng.replace(id, |mut e| {
        e.x = past - width_of(&e) / 2.0;
        e
    });
    let (place, count) = place_in_row(eng, id);
    let name = eng.label_of(id).unwrap_or_default().to_owned();
    eng.announcement = format!("{name} moved to {place} of {count}.");
}
