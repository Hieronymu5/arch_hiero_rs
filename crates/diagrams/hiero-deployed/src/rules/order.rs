//! Moving layers and components one place with the arrow keys.

use hiero_core::engine::DiagramType;
use hiero_core::model::ElementId;

use super::DEngine;
use crate::layout::{components_in_order, in_order, layers_in_order};
use crate::model::DeployedComponent;

/// Moves a layer up or down one place.
pub(super) fn move_layer(eng: &mut DEngine, layer: &ElementId, step: i32) -> bool {
    let mut order: Vec<ElementId> = layers_in_order(eng.elements())
        .into_iter()
        .map(|l| l.id)
        .collect();
    let Some(index) = order.iter().position(|id| id == layer) else {
        return false;
    };
    let target = index as i64 + i64::from(step);
    if target < 0 || target as usize >= order.len() {
        return false;
    }
    let id = order.remove(index);
    order.insert(target as usize, id);
    let elements = in_order(eng.elements().to_vec(), &order, &[]);
    eng.set_elements(elements);
    if let Some(el) = eng.element(layer).cloned() {
        eng.announcement = format!("{}.", DeployedComponent::describe(eng, &el));
    }
    true
}

/// Swaps a component with the one beside it.
pub(super) fn move_in_layer(eng: &mut DEngine, component: &ElementId, step: i32) -> bool {
    let Some(layer) = eng.element(component).and_then(|c| c.parent_id.clone()) else {
        return false;
    };
    let mut order: Vec<ElementId> = components_in_order(eng.elements(), &layer)
        .into_iter()
        .map(|c| c.id)
        .collect();
    let Some(index) = order.iter().position(|id| id == component) else {
        return false;
    };
    let target = index as i64 + i64::from(step);
    if target < 0 || target as usize >= order.len() {
        return false;
    }
    let id = order.remove(index);
    order.insert(target as usize, id);
    let elements = in_order(eng.elements().to_vec(), &[], &[(layer, order)]);
    eng.set_elements(elements);
    if let Some(el) = eng.element(component).cloned() {
        eng.announcement = format!("{}.", DeployedComponent::describe(eng, &el));
    }
    true
}

/// Moves a component to the layer above or below, as near its place there as it can go.
pub(super) fn move_to_layer(eng: &mut DEngine, component: &ElementId, step: i32) -> bool {
    let layers: Vec<ElementId> = layers_in_order(eng.elements())
        .into_iter()
        .map(|l| l.id)
        .collect();
    let Some(from) = eng.element(component).and_then(|c| c.parent_id.clone()) else {
        return false;
    };
    let Some(from_index) = layers.iter().position(|l| *l == from) else {
        return false;
    };
    let to_index = from_index as i64 + i64::from(step);
    if to_index < 0 || to_index as usize >= layers.len() {
        return false;
    }
    let to = layers[to_index as usize].clone();
    let here = components_in_order(eng.elements(), &from);
    let index = here.iter().position(|c| c.id == *component).unwrap_or(0);
    let mut there: Vec<ElementId> = components_in_order(eng.elements(), &to)
        .into_iter()
        .map(|c| c.id)
        .collect();
    there.insert(index.min(there.len()), component.clone());
    let left: Vec<ElementId> = here
        .into_iter()
        .filter(|c| c.id != *component)
        .map(|c| c.id)
        .collect();
    let elements = in_order(eng.elements().to_vec(), &[], &[(from, left), (to, there)]);
    eng.set_elements(elements);
    if let Some(el) = eng.element(component).cloned() {
        eng.announcement = format!("{}.", DeployedComponent::describe(eng, &el));
    }
    true
}
