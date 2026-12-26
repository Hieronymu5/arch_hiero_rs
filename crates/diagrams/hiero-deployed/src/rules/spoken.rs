//! How the diagram is read to screen readers.

use hiero_core::engine::{El, list_labels};

use super::{DEngine, DLaid};
use crate::layout::{components_in_order, description_rows, is_layer, layers_in_order};
use crate::model::{DeployedComponent, component_colors};
use crate::tech_stack;

/// Such as "2 of 3 in Web", or "layer 1 of 2". Empty for a component outside any layer.
pub fn place_of(eng: &DEngine, element: &El<DeployedComponent>) -> String {
    let elements = eng.elements();
    if is_layer(element) {
        let layers = layers_in_order(elements);
        let index = layers
            .iter()
            .position(|l| l.id == element.id)
            .map_or(0, |i| i + 1);
        return format!("layer {index} of {}", layers.len());
    }
    let current = eng.element(&element.id).unwrap_or(element);
    let Some(layer) = current.parent_id.as_ref().and_then(|p| eng.element(p)) else {
        return String::new();
    };
    let siblings = components_in_order(elements, &layer.id);
    let index = siblings
        .iter()
        .position(|c| c.id == element.id)
        .map_or(0, |i| i + 1);
    format!("{index} of {} in {}", siblings.len(), layer.label)
}

/// Where it is, then a layer's characteristics, or a component's protocols, description,
/// tech stack, and instances.
pub(super) fn hidden_details(eng: &DEngine, element: &DLaid) -> String {
    let el = &element.el;
    let mut parts: Vec<String> = Vec::new();
    if is_layer(el) {
        parts.push("Layer".into());
        parts.push(place_of(eng, el));
        if let Some(c) = el.props.characteristics.as_ref().filter(|c| !c.is_empty()) {
            parts.push(format!("characteristics {}", list_labels(c)));
        }
    } else {
        parts.push(component_colors(el.props.dependency).label.into());
        parts.push(place_of(eng, el));
        if let Some(p) = el.props.protocols.as_ref().filter(|p| !p.is_empty()) {
            parts.push(format!("protocols {}", list_labels(p)));
        }
        let rows = description_rows(el.description.as_deref());
        if !rows.is_empty() {
            parts.push(format!("description: {}", rows.join("; ")));
        }
        let tech = tech_stack::items(el.props.tech_stack.as_deref().unwrap_or_default());
        if !tech.is_empty() {
            let labels: Vec<String> = tech.iter().map(|t| t.label.to_owned()).collect();
            parts.push(format!("built with {}", list_labels(&labels)));
        }
        if let Some(count) = el.props.instance_count.filter(|c| !c.is_one()) {
            parts.push(count.describe("instance"));
        }
    }
    parts.retain(|p| !p.is_empty());
    format!(", {}", parts.join(", "))
}
