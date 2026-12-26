//! What the toolbar offers of the open diagram's own look.

use hiero_core::model::DiagramTypeId;
use hiero_core::stored::StoredDiagram;

use super::{DOMAIN_LETTERS, OpenDiagram, SHOW_ENTITY_ATTRIBUTES};

/// Whether `record` is a conceptual diagram with an entity that has attributes.
pub fn has_entity_attributes(record: &StoredDiagram) -> bool {
    record.meta.diagram_type == DiagramTypeId::Conceptual
        && record.content.elements.iter().any(|e| {
            e.kind == "entity"
                && e.props
                    .get("attributes")
                    .and_then(serde_json::Value::as_array)
                    .is_some_and(|a| !a.is_empty())
        })
}

/// Whether `open`'s entities' attributes are drawn, while it's a conceptual diagram with
/// some; None otherwise.
pub fn shown_entity_attributes(open: &OpenDiagram) -> Option<bool> {
    has_entity_attributes(&open.record).then(|| open.shown_settings().flag(SHOW_ENTITY_ATTRIBUTES))
}

/// What the toolbar offers of `record`'s own look while nothing is selected: its line
/// thickness, a C4 model's from its workspace, and a conceptual diagram's every colour; and
/// `entity_attributes`, whether its entities' attributes are shown (see
/// [`shown_entity_attributes`]).
pub fn diagram_look(
    record: &StoredDiagram,
    entity_attributes: Option<bool>,
) -> crate::format_bar::DiagramLook {
    let line_weight = if record.meta.diagram_type == DiagramTypeId::C4Model {
        let workspace = hiero_registry::c4_model::workspace_of(record);
        hiero_structurizr::model::display::display_of(&workspace).line_weight
    } else {
        record.line_weight()
    };
    crate::format_bar::DiagramLook {
        line_weight,
        colors: (record.meta.diagram_type == DiagramTypeId::Conceptual)
            .then(|| hiero_core::color_schemes::colors_with(&record.colors)),
        domain_letters: (record.meta.diagram_type == DiagramTypeId::Archimate)
            .then(|| record.fields.get(DOMAIN_LETTERS) == Some(&serde_json::Value::Bool(true))),
        entity_attributes,
    }
}
