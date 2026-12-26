//! Applying an edit: what's kept of it, what it changes with it, and how it's checked.

use hiero_core::count::InstanceCount;
use hiero_core::engine::{El, Placement, validate_label, validate_length};
use hiero_core::geometry::Point;
use hiero_core::model::ElementId;

use super::DEngine;
use super::fields::technology_position;
use crate::layout::is_layer;
use crate::model::{
    CHARACTERISTICS_MAX, DESCRIPTION_MAX, DeployedComponent, MAX_DESCRIPTION_ROWS,
    MAX_INSTANCE_COUNT, MAX_PROTOCOLS, PROTOCOLS_MAX, cleaned_list,
};
use crate::tech_stack;

/// Adds or removes a technology from a component's tech stack, keeping the catalogue's order.
pub fn toggle_tech(eng: &mut DEngine, id: &ElementId, tech: &str) {
    eng.replace(id, |mut stored| {
        let mut ids: Vec<String> = stored.props.tech_stack.clone().unwrap_or_default();
        if let Some(i) = ids.iter().position(|t| t == tech) {
            ids.remove(i);
        } else {
            ids.push(tech.to_owned());
        }
        let ordered: Vec<String> = tech_stack::items(&ids)
            .iter()
            .map(|i| i.id.to_owned())
            .collect();
        stored.props.tech_stack = (!ordered.is_empty()).then_some(ordered);
        stored
    });
}

/// A layer keeps only its name and characteristics. A component moved to another layer
/// goes at its end.
pub(super) fn apply_element(
    eng: &mut DEngine,
    id: &ElementId,
    mut with: El<DeployedComponent>,
    parent_id: Option<ElementId>,
) {
    let Some(selected) = eng.element(id).cloned() else {
        return;
    };
    if is_layer(&selected) {
        let label = with.label.clone();
        let characteristics = cleaned_list(with.props.characteristics.clone());
        eng.replace(id, |mut layer| {
            layer.label = label;
            layer.props.characteristics = characteristics;
            layer
        });
        return;
    }
    with.props.characteristics = None;
    if with.props.instance_count.is_some_and(InstanceCount::is_one) {
        with.props.instance_count = None;
    }
    with.props.protocols = cleaned_list(with.props.protocols);
    // Each technology once, in the catalogue's order. Unknown ones stay, for the checks to
    // refuse.
    with.props.tech_stack = cleaned_list(with.props.tech_stack).map(|ids| {
        let mut seen = std::collections::BTreeSet::new();
        let mut ids: Vec<String> = ids
            .into_iter()
            .filter(|id| seen.insert(id.clone()))
            .collect();
        ids.sort_by_key(|id| technology_position(id).unwrap_or(usize::MAX));
        ids
    });
    if parent_id == selected.parent_id {
        eng.replace(id, |_| with);
    } else {
        let y = eng.laid(id).map_or(selected.y, |l| l.rect.y);
        eng.base_commit_move(
            id,
            Placement {
                position: Point::new(eng.canvas().right(), y),
                parent_id,
            },
            Some(with),
        );
    }
}

pub(super) fn validate_element(element: &El<DeployedComponent>) -> Result<(), String> {
    validate_label(&element.label)?;
    let characteristics = element
        .props
        .characteristics
        .clone()
        .unwrap_or_default()
        .join(", ");
    validate_length("Characteristics", &characteristics, CHARACTERISTICS_MAX)?;
    if let Some(unknown) = element
        .props
        .tech_stack
        .iter()
        .flatten()
        .find(|id| tech_stack::find(id).is_none())
    {
        return Err(format!("“{unknown}” isn't a known technology."));
    }
    let protocols = element.props.protocols.clone().unwrap_or_default();
    validate_length("Protocols", &protocols.join(", "), PROTOCOLS_MAX)?;
    if protocols.len() > MAX_PROTOCOLS {
        return Err(format!("Enter up to {MAX_PROTOCOLS}, separated by commas."));
    }
    let description = element.description.as_deref().unwrap_or_default();
    validate_length("Description", description, DESCRIPTION_MAX)?;
    if description.split('\n').count() > MAX_DESCRIPTION_ROWS {
        return Err(format!("Use {MAX_DESCRIPTION_ROWS} lines or fewer."));
    }
    match element.props.instance_count {
        Some(count) if !count.is_within(MAX_INSTANCE_COUNT) => {
            Err(InstanceCount::hint(MAX_INSTANCE_COUNT))
        }
        _ => Ok(()),
    }
}
