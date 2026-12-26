//! What adding a layer or a component puts on the diagram, and where.

use hiero_core::engine::{Created, El, Laid, Placement};
use hiero_core::geometry::Point;
use hiero_core::model::{Element, ElementId, KindInfo};

use super::{DEngine, DLaid};
use crate::layout::{LAYERS_ORIGIN, component_size, empty_layer_height, is_layer};
use crate::model::{DeployedComponent, DeployedKind, DeployedProps};

fn new_element(eng: &mut DEngine, kind: DeployedKind, label: &str) -> El<DeployedComponent> {
    Element {
        id: ElementId(eng.new_id()),
        kind,
        label: label.to_owned(),
        description: None,
        parent_id: None,
        sub_diagram_id: None,
        tags: Vec::new(),
        props: DeployedProps::default(),
        width: None,
        height: None,
        x: 0.0,
        y: 0.0,
    }
}

/// A new layer, or a new component in the layer it's placed in. The first component on the
/// diagram comes with a layer to hold it.
pub(super) fn created(
    eng: &mut DEngine,
    kind: &'static KindInfo<DeployedKind>,
    placement: Placement,
) -> Created<DeployedComponent> {
    if kind.kind == DeployedKind::Layer {
        let mut layer = new_element(eng, DeployedKind::Layer, kind.label);
        layer.x = LAYERS_ORIGIN.x;
        layer.y = placement.position.y;
        return Created {
            added: vec![layer],
            existing: None,
        };
    }
    let mut component = new_element(eng, DeployedKind::Component, kind.label);
    component.x = placement.position.x;
    component.y = placement.position.y;
    if placement.parent_id.is_some() || eng.elements().iter().any(is_layer) {
        component.parent_id = placement.parent_id;
        return Created {
            added: vec![component],
            existing: None,
        };
    }
    let mut layer = new_element(eng, DeployedKind::Layer, "Layer");
    layer.x = LAYERS_ORIGIN.x;
    layer.y = LAYERS_ORIGIN.y;
    component.parent_id = Some(layer.id.clone());
    Created {
        added: vec![component, layer],
        existing: None,
    }
}

/// A layer goes under the selected one, or the selected component's, or the last. A
/// component goes after the selected one, or at the end of the selected layer, or the last.
pub(super) fn add_at_free_position(eng: &mut DEngine, kind: &'static KindInfo<DeployedKind>) {
    let selected = eng.selected().cloned();
    let layers: Vec<DLaid> = eng
        .layout()
        .iter()
        .filter(|e| is_layer(&e.el))
        .cloned()
        .collect();
    let layer = match &selected {
        Some(s) if is_layer(&s.el) => Some(s.clone()),
        Some(s) => layers
            .iter()
            .find(|l| Some(l.id()) == s.el.parent_id.as_ref())
            .cloned(),
        None => None,
    }
    .or_else(|| layers.last().cloned());
    if kind.kind == DeployedKind::Layer {
        let height = empty_layer_height(&[]);
        let y = layer.as_ref().map_or(LAYERS_ORIGIN.y, |l| {
            l.rect.y + l.rect.height / 2.0 - height / 2.0
        });
        eng.add(
            kind,
            Placement {
                position: Point::new(LAYERS_ORIGIN.x, y),
                parent_id: None,
            },
        );
        return;
    }
    let after = selected
        .filter(|s| !is_layer(&s.el) && s.el.parent_id.as_ref() == layer.as_ref().map(Laid::id));
    let width = component_size(Some("")).width;
    let x = after.as_ref().map_or(eng.canvas().right(), |a| {
        a.rect.x + a.rect.width / 2.0 - width / 2.0
    });
    eng.add(
        kind,
        Placement {
            position: Point::new(x, layer.as_ref().map_or(LAYERS_ORIGIN.y, |l| l.rect.y)),
            parent_id: layer.map(|l| l.id().clone()),
        },
    );
}
