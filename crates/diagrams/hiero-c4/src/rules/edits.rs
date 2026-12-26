//! Applying an edit: what's kept of it, what it changes with it, and how it's checked.

use hiero_core::engine::{El, Engine, validate_label, validate_length};
use hiero_core::model::ElementId;

use crate::model::{
    ARROW_DESCRIPTION_MAX, ARROW_TECHNOLOGY_MAX, BoundaryType, C4, C4Arrow, C4Kind, C4Props, Color,
    ContainerType, DESCRIPTION_MAX, ModelDetails, Perspective, TECHNOLOGY_MAX, TYPE_NAME_MAX,
};

/// Text as stored: trimmed, and unset when blank.
fn clean(text: Option<String>) -> Option<String> {
    text.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty())
}

/// Model details as stored: their text trimmed, and blank text, tags, properties, and
/// perspective fields left out.
pub fn normalized_details(details: ModelDetails) -> ModelDetails {
    ModelDetails {
        model_id: clean(details.model_id),
        labels: details
            .labels
            .into_iter()
            .filter_map(|l| clean(Some(l)))
            .collect(),
        url: clean(details.url),
        properties: details
            .properties
            .into_iter()
            .filter_map(|(k, v)| Some((clean(Some(k))?, clean(Some(v))?)))
            .collect(),
        perspectives: details
            .perspectives
            .into_iter()
            .filter_map(|p| {
                Some(Perspective {
                    name: clean(Some(p.name))?,
                    description: clean(p.description),
                    value: clean(p.value),
                    url: clean(p.url),
                    ..p
                })
            })
            .collect(),
    }
}

/// A relationship as stored: its text trimmed and blank text left out.
pub fn normalized_arrow(arrow: C4Arrow) -> C4Arrow {
    C4Arrow {
        description: clean(arrow.description),
        technology: clean(arrow.technology),
        kind: arrow.kind,
        order: clean(arrow.order),
        routing: arrow.routing,
        vertices: arrow.vertices,
        source_anchor: arrow.source_anchor,
        target_anchor: arrow.target_anchor,
        // The middle is left out.
        label_position: arrow
            .label_position
            .map(|p| p.min(100))
            .filter(|p| *p != 50),
        details: normalized_details(arrow.details),
    }
}

/// The element's properties with only those its kind has, and its text trimmed.
fn kept(kind: C4Kind, props: C4Props) -> C4Props {
    let boundary_type = props.boundary_type.filter(|_| kind == C4Kind::Boundary);
    let deployment_node = boundary_type == Some(BoundaryType::DeploymentNode);
    C4Props {
        color: props.color,
        container_type: props.container_type.filter(|_| kind == C4Kind::Container),
        boundary_type,
        technology: clean(props.technology).filter(|_| kind.has_technology() || deployment_node),
        type_name: clean(props.type_name).filter(|_| kind.has_custom_type()),
        instance_count: props
            .instance_count
            .filter(|c| deployment_node && !c.is_one()),
        c4_shape: props.c4_shape.filter(|_| kind != C4Kind::Boundary),
        fill_color: clean(props.fill_color),
        stroke_color: clean(props.stroke_color),
        font_color: clean(props.font_color),
        border_style: props.border_style,
        opacity: props.opacity.filter(|o| *o < 100),
        icon: clean(props.icon),
        details: normalized_details(props.details),
    }
}

/// Applies an edited element, keeping only the properties its kind has, and saying when its
/// colour or type changed.
pub(super) fn apply_element(
    eng: &mut Engine<C4>,
    id: &ElementId,
    mut with: El<C4>,
    parent_id: Option<ElementId>,
) {
    let Some(selected) = eng.laid(id).cloned() else {
        return;
    };
    let kind = selected.el.kind;
    with.props = kept(kind, with.props);
    let before = &selected.el.props;
    let set_to = if with.props.container_type != before.container_type {
        Some(ContainerType::label(with.props.container_type).to_lowercase())
    } else if with.props.boundary_type != before.boundary_type {
        Some(format!(
            "a {} boundary",
            BoundaryType::label(with.props.boundary_type).to_lowercase()
        ))
    } else if with.props.color != before.color {
        Some(Color::label(with.props.color).to_lowercase())
    } else {
        None
    };
    if let Some(what) = set_to {
        eng.announcement = format!("{} set to {what}.", with.label);
    }
    eng.apply_changes(id, with, parent_id);
}

pub(super) fn validate_element(element: &El<C4>) -> Result<(), String> {
    validate_label(&element.label)?;
    validate_length(
        "Description",
        element.description.as_deref().unwrap_or_default(),
        DESCRIPTION_MAX,
    )?;
    validate_length(
        "Technology",
        element.props.technology.as_deref().unwrap_or_default(),
        TECHNOLOGY_MAX,
    )?;
    validate_length(
        "Type",
        element.props.type_name.as_deref().unwrap_or_default(),
        TYPE_NAME_MAX,
    )
}

pub(super) fn validate_arrow(arrow: &C4Arrow) -> Result<(), String> {
    validate_length(
        "Description",
        arrow.description.as_deref().unwrap_or_default(),
        ARROW_DESCRIPTION_MAX,
    )?;
    validate_length(
        "Technology",
        arrow.technology.as_deref().unwrap_or_default(),
        ARROW_TECHNOLOGY_MAX,
    )
}
