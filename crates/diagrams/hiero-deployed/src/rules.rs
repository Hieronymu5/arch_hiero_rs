//! The deployed component diagram's rules: layers stacked from top to bottom, components side
//! by side in them. What files hold is in `fields`, adding to the diagram in `adding`, moving by
//! swapping places in `order`, applying and checking an edit in `edits`, and what screen readers
//! hear in `spoken`.

use hiero_core::engine::{Created, DiagramType, Dir, El, Engine, Laid, Placement};
use hiero_core::file_check::{DescriptionRule, Field};
use hiero_core::geometry::{Point, Size};
use hiero_core::model::{DiagramTypeId, ElementId, KindInfo, NoColors, NoProps};

use crate::layout::{
    MIN_LAYER_WIDTH, arrange_layers, characteristics, component_size, empty_layer_height, is_layer,
};
use crate::model::{
    DESCRIPTION_MAX, DeployedComponent, DeployedKind, DeployedProps, MAX_DESCRIPTION_ROWS, PALETTE,
};

mod adding;
mod edits;
mod fields;
mod order;
mod spoken;

use adding::{add_at_free_position, created};
pub use edits::toggle_tech;
use edits::{apply_element, validate_element};
use fields::file_fields;
use order::{move_in_layer, move_layer, move_to_layer};
use spoken::hidden_details;
pub use spoken::place_of;

type DEngine = Engine<DeployedComponent>;

type DLaid = Laid<DeployedComponent>;

impl DiagramType for DeployedComponent {
    const PROPS_DOC: &'static str = crate::model::PROPS_DOC;
    const ID: DiagramTypeId = DiagramTypeId::DeployedComponent;
    type Kind = DeployedKind;
    type Props = DeployedProps;
    type Arrow = NoProps;
    type Colors = NoColors;

    const DESCRIPTION: DescriptionRule = DescriptionRule {
        max: DESCRIPTION_MAX,
        max_lines: Some(MAX_DESCRIPTION_ROWS),
    };

    fn file_fields(kind: DeployedKind) -> &'static [Field] {
        file_fields(kind)
    }

    fn palette() -> &'static [KindInfo<DeployedKind>] {
        &PALETTE
    }

    fn arrange(_eng: &DEngine, elements: Vec<El<Self>>) -> Vec<El<Self>> {
        arrange_layers(elements)
    }

    /// A component takes the size its description needs; a layer, the size of an empty one.
    fn natural_size(
        element: &El<Self>,
        _info: &'static KindInfo<DeployedKind>,
        _measure: &dyn hiero_core::text::MeasureText,
    ) -> Size {
        if is_layer(element) {
            Size::new(
                MIN_LAYER_WIDTH,
                empty_layer_height(characteristics(element)),
            )
        } else {
            component_size(element.description.as_deref())
        }
    }

    /// A layer moves only up and down. A component lands in the layer its middle is over, or
    /// the nearest one.
    fn constrain_move(eng: &DEngine, element: &DLaid, placement: Placement) -> Placement {
        if is_layer(&element.el) {
            return Placement {
                position: Point::new(element.rect.x, placement.position.y),
                parent_id: None,
            };
        }
        let layers: Vec<&DLaid> = eng.layout().iter().filter(|e| is_layer(&e.el)).collect();
        if layers.is_empty() {
            return placement;
        }
        let middle = placement.position.y + element.rect.height / 2.0;
        let distance = |l: &DLaid| {
            if middle < l.rect.y {
                l.rect.y - middle
            } else {
                (middle - l.rect.y - l.rect.height).max(0.0)
            }
        };
        let layer = layers
            .iter()
            .copied()
            .reduce(|nearest, each| {
                if distance(each) < distance(nearest) {
                    each
                } else {
                    nearest
                }
            })
            .expect("there's at least one layer");
        Placement {
            parent_id: Some(layer.id().clone()),
            ..placement
        }
    }

    fn created(
        eng: &mut DEngine,
        kind: &'static KindInfo<DeployedKind>,
        placement: Placement,
    ) -> Created<Self> {
        created(eng, kind, placement)
    }

    fn add_at_free_position(eng: &mut DEngine, kind: &'static KindInfo<DeployedKind>) {
        add_at_free_position(eng, kind);
    }

    /// The arrow keys swap a component with the one beside it, move it to the layer above or
    /// below, and swap a layer with the one above or below.
    fn element_key(eng: &mut DEngine, id: &ElementId, dir: Dir, _shift: bool) -> bool {
        if eng.in_group(id) {
            eng.announcement = "Select just one element to move it with the arrow keys.".into();
            return true;
        }
        let Some(element) = eng.element(id).cloned() else {
            return true;
        };
        let step = dir.sign();
        if is_layer(&element) {
            if !dir.is_across() {
                move_layer(eng, id, step);
            }
        } else if dir.is_across() {
            move_in_layer(eng, id, step);
        } else {
            move_to_layer(eng, id, step);
        }
        true
    }

    /// Removing a layer removes its components too.
    fn remove(eng: &mut DEngine, id: &ElementId) {
        let Some(element) = eng.element(id).cloned() else {
            return;
        };
        if !is_layer(&element) {
            eng.base_remove(id);
            return;
        }
        let held: Vec<ElementId> = eng
            .elements()
            .iter()
            .filter(|e| e.parent_id.as_ref() == Some(id))
            .map(|e| e.id.clone())
            .collect();
        let remaining = eng
            .elements()
            .iter()
            .filter(|e| e.parent_id.as_ref() != Some(id))
            .cloned()
            .collect();
        eng.set_elements(remaining);
        eng.base_remove(id);
        if !held.is_empty() {
            eng.announcement = format!(
                "{} and its {} {} removed.",
                element.label,
                held.len(),
                if held.len() == 1 {
                    "component"
                } else {
                    "components"
                }
            );
        }
    }

    /// Such as "API, 2 of 3 in Web", or "Web, layer 1 of 2", where it is once arranged.
    fn describe(eng: &DEngine, element: &El<Self>) -> String {
        let place = place_of(eng, element);
        if place.is_empty() {
            element.label.clone()
        } else {
            format!("{}, {place}", element.label)
        }
    }

    fn hidden_details(eng: &DEngine, element: &DLaid) -> String {
        hidden_details(eng, element)
    }

    fn apply_element(
        eng: &mut DEngine,
        id: &ElementId,
        with: El<Self>,
        parent_id: Option<ElementId>,
    ) {
        apply_element(eng, id, with, parent_id);
    }

    fn validate_element(element: &El<Self>) -> Result<(), String> {
        validate_element(element)
    }
}

#[cfg(test)]
mod tests;
