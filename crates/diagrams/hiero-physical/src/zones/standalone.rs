//! Zones outside a network: overlays, and which of them is drawn over which.

use hiero_core::engine::El;
use hiero_core::model::ElementId;

use super::PEngine;
use crate::model::Physical;

/// Whether `zone` is an overlay: outside a network, only a border, which holds nothing. One put
/// in a network fills its part of it as any other, until it's taken out.
pub fn is_overlay(zone: &El<Physical>) -> bool {
    zone.kind.has_overlay() && zone.props.overlay && zone.parent_id.is_none()
}

/// Whether a zone outside a network has others under it and over it to change places with.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ZoneOrder {
    pub backward: bool,
    pub forward: bool,
}

/// Where the zones outside a network are among the elements, from the one drawn first, and
/// where among them `id` is.
fn standalone(eng: &PEngine, id: &ElementId) -> Option<(Vec<usize>, usize)> {
    let elements = eng.elements();
    let zones: Vec<usize> = (0..elements.len())
        .filter(|&i| elements[i].kind.stacks() && elements[i].parent_id.is_none())
        .collect();
    let at = zones.iter().position(|&i| elements[i].id == *id)?;
    Some((zones, at))
}

/// Which ways the zone `id` can go among those outside a network; None for anything else.
pub fn zone_order(eng: &PEngine, id: &ElementId) -> Option<ZoneOrder> {
    let (zones, at) = standalone(eng, id)?;
    Some(ZoneOrder {
        backward: at > 0,
        forward: at + 1 < zones.len(),
    })
}

/// Changes the zone `id` with the next one over it, `forward`, or under it, among those outside
/// a network.
pub fn reorder_zone(eng: &mut PEngine, id: &ElementId, forward: bool) {
    let Some((zones, at)) = standalone(eng, id) else {
        return;
    };
    let other = if forward {
        zones.get(at + 1)
    } else {
        at.checked_sub(1).and_then(|i| zones.get(i))
    };
    let Some(&other) = other else {
        return;
    };
    let mut elements = eng.elements().to_vec();
    elements.swap(zones[at], other);
    eng.set_elements(elements);
    let name = eng.label_of(id).unwrap_or_default();
    eng.announcement = if forward {
        format!("{name} brought forward.")
    } else {
        format!("{name} sent backward.")
    };
}
