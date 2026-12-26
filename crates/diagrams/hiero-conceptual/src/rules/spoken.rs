//! How the diagram is read to screen readers, and named in lists of arrows.

use hiero_core::engine::{Conn, Engine, Laid};
use hiero_core::model::ElementId;

use super::figure::{Figure, figure_of, is_cloud, shown_attributes};
use super::joins_entities;
use crate::model::{Conceptual, ConceptualArrow};

/// Such as " via API with transformation Map fields carrying an e-mail labelled Orders".
fn saying(arrow: &ConceptualArrow) -> String {
    let mut out = String::new();
    if let Some(c) = &arrow.connector {
        out.push_str(&format!(" via {c}"));
    }
    if let Some(t) = &arrow.transformation {
        out.push_str(&format!(" with transformation {t}"));
    }
    if !arrow.payload.is_none() {
        out.push_str(&format!(" carrying {}", arrow.payload.spoken()));
    }
    if let Some(l) = &arrow.label {
        out.push_str(&format!(" labelled {l}"));
    }
    out
}

/// Such as "manual bi-directional arrow".
fn arrow_kind(arrow: &ConceptualArrow) -> String {
    format!(
        "{}{}arrow",
        if arrow.is_manual() { "manual " } else { "" },
        if arrow.bidirectional {
            "bi-directional "
        } else {
            ""
        }
    )
}

/// Such as "To CRM via API with transformation Map fields (manual): Orders", for the list of an
/// element's arrows, or "To Order (one to many)" for a relationship between two entities
/// (`entities`).
pub fn arrow_title(arrow: &ConceptualArrow, entities: bool, outgoing: bool, other: &str) -> String {
    let arrow = &arrow.for_ends(entities);
    let mut traits = Vec::new();
    // A relationship between two entities says only its cardinality.
    let relation = arrow.entity_relation.label().to_lowercase();
    if entities {
        traits.push(relation.as_str());
    }
    if arrow.is_manual() {
        traits.push("manual");
    }
    if arrow.bidirectional {
        traits.push("bi-directional");
    }
    let carries = format!("carries {}", arrow.payload.spoken());
    if !arrow.payload.is_none() {
        traits.push(&carries);
    }
    let mut out = format!("{} {other}", if outgoing { "To" } else { "From" });
    if let Some(c) = &arrow.connector {
        out.push_str(&format!(" via {c}"));
    }
    if let Some(t) = &arrow.transformation {
        out.push_str(&format!(" with transformation {t}"));
    }
    if !traits.is_empty() {
        out.push_str(&format!(" ({})", traits.join(", ")));
    }
    if let Some(l) = &arrow.label {
        out.push_str(&format!(": {l}"));
    }
    out
}

/// Such as "Actor (bot)", "Actor (group of people)", "Component (database)", or
/// "Application (cloud hosted)".
pub(super) fn kind_description(element: &Laid<Conceptual>) -> String {
    let variant = if is_cloud(&element.el) {
        Some("cloud hosted")
    } else if element.el.kind.can_be_group() && element.el.props.group {
        Some(if element.el.props.agent {
            "group of bots"
        } else {
            "group of people"
        })
    } else {
        match figure_of(&element.el) {
            Some(Figure::Bot) => Some("bot"),
            Some(Figure::Database) => Some("database"),
            Some(Figure::Storage) => Some("storage"),
            // A person or a file is what its kind always is.
            Some(Figure::Person | Figure::File) | None => None,
        }
    };
    match variant {
        Some(v) => format!("{} ({v})", element.info.label),
        None => element.info.label.to_owned(),
    }
}

/// The element's arrows.
pub(super) fn extra_details(eng: &Engine<Conceptual>, element: &Laid<Conceptual>) -> Vec<String> {
    eng.connections()
        .iter()
        .filter_map(|c| {
            let label = |id: &ElementId| eng.label_of(id).unwrap_or_default().to_owned();
            if c.source_id == *element.id() {
                Some(format!(
                    "{} to {}{}",
                    arrow_kind(&c.props),
                    label(&c.target_id),
                    saying(&c.props)
                ))
            } else if c.target_id == *element.id() {
                Some(format!(
                    "{} from {}{}",
                    arrow_kind(&c.props),
                    label(&c.source_id),
                    saying(&c.props)
                ))
            } else {
                None
            }
        })
        .collect()
}

/// An entity showing its attributes says how many.
pub(super) fn hidden_details(eng: &Engine<Conceptual>, element: &Laid<Conceptual>) -> String {
    let base = eng.base_hidden_details(element);
    match shown_attributes(eng.settings(), &element.el).len() {
        0 => base,
        1 => format!("{base}, 1 attribute"),
        n => format!("{base}, {n} attributes"),
    }
}

/// Such as "Relationship from Customer to Order" for one between two entities, and "Arrow
/// from Web to API" for the others.
pub(super) fn connection_name(eng: &Engine<Conceptual>, connection: &Conn<Conceptual>) -> String {
    let name = eng.arrow_name(&connection.source_id, &connection.target_id);
    if joins_entities(eng, &connection.source_id, &connection.target_id) {
        name.replacen("Arrow", "Relationship", 1)
    } else {
        name
    }
}

pub(super) fn arrow_added(eng: &Engine<Conceptual>, connection: &Conn<Conceptual>) -> String {
    let name = eng.arrow_name(&connection.source_id, &connection.target_id);
    if connection.props.is_manual() {
        format!("{name} added, as manual.")
    } else {
        format!("{name} added.")
    }
}
