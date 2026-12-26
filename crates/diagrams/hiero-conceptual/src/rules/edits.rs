//! Applying an edit: what's kept of it, what it changes with it, and how it's checked.

use hiero_core::engine::{El, Engine, validate_label, validate_length};
use hiero_core::model::ElementId;
use hiero_core::name_size::validate_font_size;

use super::figure::{described_box_height, figure_of, has_text, is_described_box};
use crate::model::{
    ARROW_LABEL_MAX, ArrowMode, CONNECTOR_MAX, ComponentType, Conceptual, ConceptualArrow,
    ConceptualKind, DESCRIPTION_MAX, TRANSFORMATION_MAX,
};

/// An arrow's properties with blank text cleared and the rest trimmed, as stored.
pub fn normalized_arrow(arrow: ConceptualArrow) -> ConceptualArrow {
    let clean = |s: Option<String>| s.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty());
    ConceptualArrow {
        mode: arrow.mode.filter(|m| *m == ArrowMode::Manual),
        label: clean(arrow.label),
        connector: clean(arrow.connector),
        transformation: clean(arrow.transformation),
        label_position: arrow.label_position.map(|p| p.min(100)),
        // The middle is left out.
        transformation_position: arrow
            .transformation_position
            .map(|p| p.min(100))
            .filter(|p| *p != 50),
        ..arrow
    }
}

/// Announces a change of bot, cloud, or component type. A component that becomes a
/// database or storage is drawn as a figure, which can't hold elements, so what it held is
/// put on the canvas.
pub(super) fn apply_element(
    eng: &mut Engine<Conceptual>,
    id: &ElementId,
    mut with: El<Conceptual>,
    parent_id: Option<ElementId>,
) {
    let Some(selected) = eng.laid(id).cloned() else {
        return;
    };
    let kind = selected.el.kind;
    // A figure keeps any description, unseen.
    if !selected.info.has_description || figure_of(&selected.el).is_some() {
        with.description.clone_from(&selected.el.description);
    }
    // A component box or process given a description grows, if it was sized too short for
    // it.
    if is_described_box(&with)
        && !has_text(&selected.el.description)
        && let Some(height) = with.height
    {
        let width = with.width.unwrap_or(selected.rect.width);
        let needed = described_box_height(&with, width, eng.measure());
        if height < needed {
            with.height = Some(needed);
        }
    }
    if !kind.can_be_agent() {
        with.props.agent = false;
    }
    if !kind.can_be_group() {
        with.props.group = false;
    }
    if !kind.can_be_cloud_hosted() {
        with.props.cloud_hosted = false;
    }
    if !kind.has_component_type() {
        with.props.component_type = None;
    }
    if !kind.has_name_position() {
        with.props.name_position = None;
    }
    // The kind's own size is the default, so it isn't stored.
    with.props.font_size = with
        .props
        .font_size
        .filter(|s| kind.has_font_size() && *s != kind.default_font_size());
    let label = with.label.clone();
    let mut announcement = None;
    if kind.can_be_agent() && with.props.agent != selected.el.props.agent {
        announcement = Some(if with.props.agent {
            format!("{label} marked as a bot.")
        } else {
            format!("{label} no longer marked as a bot.")
        });
    }
    if kind.can_be_group() && with.props.group != selected.el.props.group {
        announcement = Some(if with.props.group {
            format!("{label} marked as a group.")
        } else {
            format!("{label} no longer marked as a group.")
        });
    }
    if kind.can_be_cloud_hosted() && with.props.cloud_hosted != selected.el.props.cloud_hosted {
        announcement = Some(if with.props.cloud_hosted {
            format!("{label} marked as cloud hosted.")
        } else {
            format!("{label} no longer marked as cloud hosted.")
        });
    }
    if kind.has_name_position() && with.props.name_position != selected.el.props.name_position {
        let at = if with.props.name_at_bottom() {
            "bottom"
        } else {
            "top"
        };
        announcement = Some(format!("{label}'s name moved to the {at}."));
    }
    if kind.has_font_size() && with.props.font_size != selected.el.props.font_size {
        announcement = Some(format!(
            "{label}'s name set to {} pixels.",
            with.props.font_size_of(kind)
        ));
    }
    // A component inside another holds its place only as a database or storage, so one
    // that's neither now is put on the canvas.
    let mut parent_id = parent_id;
    if kind.has_component_type()
        && with.props.component_type.is_none()
        && parent_id
            .as_ref()
            .and_then(|p| eng.element(p))
            .is_some_and(|p| p.kind == ConceptualKind::Component)
    {
        parent_id = None;
    }
    if kind.has_component_type() {
        if with.props.component_type.is_some() && selected.child_count > 0 {
            let elements = eng
                .elements()
                .iter()
                .cloned()
                .map(|e| {
                    if e.parent_id.as_ref() == Some(id) {
                        e.with_parent(None)
                    } else {
                        e
                    }
                })
                .collect();
            eng.set_elements(elements);
        }
        if with.props.component_type != selected.el.props.component_type {
            let type_label = with
                .props
                .component_type
                .map_or("Default", ComponentType::label);
            announcement = Some(format!("{label} set to {}.", type_label.to_lowercase()));
        }
    }
    if let Some(text) = announcement {
        eng.announcement = text;
    }
    eng.apply_changes(id, with, parent_id);
}

pub(super) fn validate_element(element: &El<Conceptual>) -> Result<(), String> {
    validate_label(&element.label)?;
    validate_length(
        "Description",
        element.description.as_deref().unwrap_or_default(),
        DESCRIPTION_MAX,
    )?;
    validate_font_size(element.props.font_size_of(element.kind))?;
    let attributes = &element.props.attributes;
    if element.kind != ConceptualKind::Entity && !attributes.is_empty() {
        return Err("Only an entity has attributes.".into());
    }
    if attributes.iter().any(|a| a.name.trim().is_empty()) {
        return Err("Enter a name for every attribute.".into());
    }
    hiero_core::entity_attributes::problem(attributes).map_or(Ok(()), Err)
}

pub(super) fn validate_arrow(arrow: &ConceptualArrow) -> Result<(), String> {
    validate_length(
        "Text",
        arrow.label.as_deref().unwrap_or_default(),
        ARROW_LABEL_MAX,
    )?;
    validate_length(
        "Connector",
        arrow.connector.as_deref().unwrap_or_default(),
        CONNECTOR_MAX,
    )?;
    validate_length(
        "Transformation",
        arrow.transformation.as_deref().unwrap_or_default(),
        TRANSFORMATION_MAX,
    )
}
