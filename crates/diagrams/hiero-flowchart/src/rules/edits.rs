//! Applying an edit: what's kept of it, what it changes with it, and how it's checked.

use hiero_core::engine::{El, validate_label, validate_length};
use hiero_core::model::ElementId;

use super::FEngine;
use crate::lanes::turned;
use crate::model::{
    CONNECTOR_NAME_MAX, Flowchart, FlowchartArrow, FlowchartKind, FlowchartProps, LABEL_MAX,
    NameAlign, Orientation,
};

/// A step's properties as stored: its colour left out at its kind's own, a pool's orientation
/// only on a pool, and a title's alignment only on a pool or lane, so every look has one
/// spelling.
pub fn kept(kind: FlowchartKind, props: FlowchartProps) -> FlowchartProps {
    FlowchartProps {
        orientation: props.orientation.filter(|_| kind == FlowchartKind::Pool),
        name_align: props.name_align.filter(|_| kind.is_swimlane()),
        color: props
            .color
            .filter(|c| kind.default_color().is_some_and(|d| d != *c)),
    }
}

/// An arrow as stored: its label trimmed, and left out when blank.
pub fn normalized_arrow(arrow: FlowchartArrow) -> FlowchartArrow {
    FlowchartArrow {
        label: arrow
            .label
            .map(|t| t.trim().to_owned())
            .filter(|t| !t.is_empty()),
        ..arrow
    }
}

/// Turning a pool's lanes the other way keeps each step's place along the flow.
pub(super) fn apply_element(
    eng: &mut FEngine,
    id: &ElementId,
    mut with: El<Flowchart>,
    parent_id: Option<ElementId>,
) {
    let Some(before) = eng.element(id).cloned() else {
        return;
    };
    with.props = kept(before.kind, with.props);
    let turn =
        before.kind == FlowchartKind::Pool && before.props.orientation != with.props.orientation;
    let label = with.label.clone();
    let orientation = with.props.orientation;
    let name_align = with.props.name_align;
    if !turn {
        let recoloured = (with.props.color != before.props.color)
            .then(|| with.props.color_of(before.kind))
            .flatten();
        let aligned =
            (with.props.name_align != before.props.name_align).then_some(with.props.name_align);
        eng.apply_changes(id, with, parent_id);
        if let Some(color) = recoloured {
            eng.announcement = format!("{label} set to {}.", color.as_str());
        } else if let Some(align) = aligned {
            eng.announcement = format!(
                "{label}'s title aligned {}.",
                NameAlign::label(align).to_lowercase()
            );
        }
        return;
    }
    // Turned as it was laid out, then given its new orientation.
    let elements = turned(eng, id)
        .into_iter()
        .map(|mut e| {
            if e.id == *id {
                e.label.clone_from(&label);
                e.props.orientation = orientation;
                e.props.name_align = name_align;
            }
            e
        })
        .collect();
    eng.set_elements(elements);
    eng.announcement = format!(
        "{label}'s lanes now run {}.",
        Orientation::label(orientation).to_lowercase()
    );
}

pub(super) fn validate_element(element: &El<Flowchart>) -> Result<(), String> {
    validate_label(&element.label)?;
    if element.kind == FlowchartKind::Connector {
        validate_length("A connector's name", &element.label, CONNECTOR_NAME_MAX)?;
    }
    Ok(())
}

pub(super) fn validate_arrow(arrow: &FlowchartArrow) -> Result<(), String> {
    validate_length(
        "Label",
        arrow.label.as_deref().unwrap_or_default(),
        LABEL_MAX,
    )
}
