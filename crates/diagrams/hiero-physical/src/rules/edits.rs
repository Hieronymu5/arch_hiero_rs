//! Applying an edit: what's kept of it, what it changes with it, and how it's checked.

use hiero_core::count::InstanceCount;
use hiero_core::engine::{El, validate_label, validate_length};
use hiero_core::icon::icon_problem;
use hiero_core::model::ElementId;
use hiero_core::name_size::validate_font_size;

use super::{PEngine, database_of};
use crate::model::{
    GENERIC_DATABASE, MAX_INSTANCE_COUNT, PORT_MAX, PROTOCOL_MAX, Physical, PhysicalArrow,
    ZONE_FONT_SIZE,
};

/// Moves the arrows to a database that use port `old`, its old type's, to `new`. Arrows given
/// another port keep it.
fn follow_database_port(eng: &mut PEngine, id: &ElementId, old: &str, new: &str) {
    let mut moved = 0;
    let connections = eng
        .connections()
        .iter()
        .cloned()
        .map(|mut c| {
            if c.target_id == *id && c.props.port == old {
                c.props.port = new.to_owned();
                moved += 1;
            }
            c
        })
        .collect();
    if moved == 0 {
        return;
    }
    eng.set_connections(connections);
    let said = if moved == 1 {
        format!("Its arrow now uses port {new}.")
    } else {
        format!("Its {moved} arrows now use port {new}.")
    };
    eng.announcement = if eng.announcement.is_empty() {
        said
    } else {
        format!("{} {said}", eng.announcement)
    };
}

/// Clears settings the element's kind doesn't have. A database that changes type moves the
/// arrows to it that use its old type's port to the new type's.
pub(super) fn apply_element(
    eng: &mut PEngine,
    id: &ElementId,
    mut with: El<Physical>,
    parent_id: Option<ElementId>,
) {
    let old_port = eng
        .element(id)
        .filter(|e| e.kind.has_database_type())
        .map(|e| database_of(e).unwrap_or(GENERIC_DATABASE).port);
    let kind = with.kind;
    if !kind.has_server_type() {
        with.props.server_type = None;
    }
    if kind.instances().is_none() {
        with.props.instance_count = None;
    }
    if with.props.instance_count.is_some_and(InstanceCount::is_one) {
        with.props.instance_count = None;
    }
    if !kind.has_database_type() {
        with.props.database_type = None;
    }
    if !kind.has_zone_color() {
        with.props.zone_color = None;
    }
    if !kind.has_firewall() {
        with.props.firewall = false;
    }
    if !kind.has_overlay() {
        with.props.overlay = false;
    }
    if !kind.has_icon() {
        with.props.icon = None;
    }
    let named = kind.has_name_format();
    with.props.font_size = with
        .props
        .font_size
        .filter(|s| named && *s != ZONE_FONT_SIZE);
    if !named {
        with.props.name_position = None;
        with.props.name_align = None;
    }
    with.description = None;
    let new_port = kind
        .has_database_type()
        .then(|| database_of(&with).unwrap_or(GENERIC_DATABASE).port);
    eng.apply_changes(id, with, parent_id);
    if let (Some(old), Some(new)) = (old_port, new_port)
        && old != new
    {
        follow_database_port(eng, id, old, new);
    }
}

pub(super) fn validate_element(element: &El<Physical>) -> Result<(), String> {
    validate_label(&element.label)?;
    validate_font_size(element.props.font_size())?;
    if let Some(message) = element.props.icon.as_deref().and_then(icon_problem) {
        return Err(message);
    }
    match element.props.instance_count {
        Some(count) if !count.is_within(MAX_INSTANCE_COUNT) => {
            Err(InstanceCount::hint(MAX_INSTANCE_COUNT))
        }
        _ => Ok(()),
    }
}

pub(super) fn validate_arrow(arrow: &PhysicalArrow) -> Result<(), String> {
    if arrow.protocol.trim().is_empty() {
        return Err("Enter a protocol.".into());
    }
    if arrow.port.trim().is_empty() {
        return Err("Enter a port.".into());
    }
    validate_length("Protocol", &arrow.protocol, PROTOCOL_MAX)?;
    validate_length("Port", &arrow.port, PORT_MAX)
}
