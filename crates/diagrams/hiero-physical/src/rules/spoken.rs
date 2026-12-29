//! How the diagram is read to screen readers, and named in lists of arrows.

use super::{PEngine, PLaid, database_of, instance_count_of};
use crate::model::Physical;

/// Which database it is, how many run, and its arrows.
pub(super) fn extra_details(eng: &PEngine, element: &PLaid) -> Vec<String> {
    let mut parts = Vec::new();
    if let Some(database) = database_of(&element.el) {
        parts.push(database.label.to_owned());
    }
    let icon = element.el.props.icon();
    if let Some(icon) = icon.filter(|i| i.label != element.el.label) {
        parts.push(icon.label.to_owned());
    }
    if let (Some(count), Some((_, noun))) =
        (instance_count_of(&element.el), element.el.kind.instances())
    {
        parts.push(count.describe(noun));
    }
    for c in eng.connections() {
        let tag = c.props.tag();
        let over = if tag.is_empty() {
            String::new()
        } else {
            format!(" over {tag}")
        };
        if c.source_id == *element.id() {
            parts.push(format!(
                "arrow to {}{over}",
                eng.label_of(&c.target_id).unwrap_or_default()
            ));
        } else if c.target_id == *element.id() {
            parts.push(format!(
                "arrow from {}{over}",
                eng.label_of(&c.source_id).unwrap_or_default()
            ));
        }
    }
    parts
}

pub(super) fn arrow_added(
    eng: &PEngine,
    connection: &hiero_core::engine::Conn<Physical>,
) -> String {
    format!(
        "{} added, over {}:{}.",
        eng.arrow_name(&connection.source_id, &connection.target_id),
        connection.props.protocol,
        connection.props.port
    )
}
