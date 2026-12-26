//! How the diagram is read to screen readers, and named in lists of arrows.

use hiero_core::engine::{Engine, Laid, list_labels};
use hiero_core::model::ElementId;

use crate::model::{BoundaryType, C4, C4Arrow, C4Kind, Color, ContainerType};

/// Such as "Container (Database, MySQL, red)" or "Boundary (Container)": what sets it apart.
pub(super) fn kind_description(element: &Laid<C4>) -> String {
    let props = &element.el.props;
    let kind = element.el.kind;
    let details: Vec<String> = [
        (kind == C4Kind::Container && props.container_type.is_some())
            .then(|| ContainerType::label(props.container_type).to_owned()),
        (kind == C4Kind::Boundary).then(|| BoundaryType::label(props.boundary_type).to_owned()),
        props.type_name.clone().filter(|_| kind.has_custom_type()),
        props.technology.clone().filter(|_| kind.has_technology()),
        props.color.map(|c| Color::label(Some(c)).to_lowercase()),
    ]
    .into_iter()
    .flatten()
    .collect();
    let label = element.info.label;
    if details.is_empty() {
        label.to_owned()
    } else {
        format!("{label} ({})", details.join(", "))
    }
}

/// Such as " described as Makes API requests to, using JSON/HTTPS".
fn saying(arrow: &C4Arrow) -> String {
    let mut out = String::new();
    if let Some(d) = &arrow.description {
        out.push_str(&format!(" described as {d}"));
    }
    if let Some(t) = &arrow.technology {
        out.push_str(&format!(", using {t}"));
    }
    out
}

/// Such as "To Database [MySQL protocol]: Reads from and writes to", for the list of an
/// element's relationships.
pub fn arrow_title(arrow: &C4Arrow, outgoing: bool, other: &str) -> String {
    let mut out = format!("{} {other}", if outgoing { "To" } else { "From" });
    if let Some(t) = &arrow.technology {
        out.push_str(&format!(" [{t}]"));
    }
    if let Some(d) = &arrow.description {
        out.push_str(&format!(": {d}"));
    }
    out
}

/// The element's relationships, and what a boundary is round, for screen readers.
pub(super) fn extra_details(eng: &Engine<C4>, element: &Laid<C4>) -> Vec<String> {
    let label = |id: &ElementId| eng.label_of(id).unwrap_or_default().to_owned();
    let mut details: Vec<String> = eng
        .connections()
        .iter()
        .filter_map(|c| {
            if c.source_id == *element.id() {
                Some(format!(
                    "relationship to {}{}",
                    label(&c.target_id),
                    saying(&c.props)
                ))
            } else if c.target_id == *element.id() {
                Some(format!(
                    "relationship from {}{}",
                    label(&c.source_id),
                    saying(&c.props)
                ))
            } else {
                None
            }
        })
        .collect();
    if element.el.kind == C4Kind::Boundary {
        let held: Vec<String> = eng
            .elements()
            .iter()
            .filter(|e| e.parent_id.as_ref() == Some(element.id()))
            .map(|e| e.label.clone())
            .collect();
        if !held.is_empty() {
            details.push(format!("around {}", list_labels(&held)));
        }
    }
    details
}
