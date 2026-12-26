//! How the diagram is read to screen readers, and named in lists of arrows.

use hiero_core::engine::{Conn, Engine, Laid};
use hiero_core::model::ElementId;

use super::FLaid;
use crate::lanes::lanes_in;
use crate::model::{Flowchart, FlowchartArrow, FlowchartKind, Orientation};

/// Such as "To Ship order: Yes", for the list of an element's arrows.
pub fn arrow_title(arrow: &FlowchartArrow, outgoing: bool, other: &str) -> String {
    let mut out = format!("{} {other}", if outgoing { "To" } else { "From" });
    if let Some(label) = &arrow.label {
        out.push_str(&format!(": {label}"));
    }
    out
}

/// Such as "arrow to Ship order, labelled Yes", for screen readers.
fn arrow_details(eng: &Engine<Flowchart>, element: &Laid<Flowchart>) -> Vec<String> {
    let label = |id: &ElementId| eng.label_of(id).unwrap_or_default().to_owned();
    let labelled = |c: &Conn<Flowchart>| {
        c.props
            .label
            .as_ref()
            .map(|l| format!(", labelled {l}"))
            .unwrap_or_default()
    };
    eng.connections()
        .iter()
        .filter_map(|c| {
            if c.source_id == *element.id() {
                Some(format!("arrow to {}{}", label(&c.target_id), labelled(c)))
            } else if c.target_id == *element.id() {
                Some(format!("arrow from {}{}", label(&c.source_id), labelled(c)))
            } else {
                None
            }
        })
        .collect()
}

/// Such as "Pool (vertical)" or "Process (green)": how it differs from the usual look.
pub(super) fn kind_description(element: &FLaid) -> String {
    let props = &element.el.props;
    match (props.orientation, props.color) {
        (Some(o), _) if element.el.kind == FlowchartKind::Pool => {
            format!("Pool ({})", Orientation::label(Some(o)).to_lowercase())
        }
        (_, Some(color)) if element.el.kind.default_color() != Some(color) => {
            format!("{} ({})", element.info.label, color.as_str())
        }
        _ => element.info.label.to_owned(),
    }
}

pub(super) fn extra_details(eng: &Engine<Flowchart>, element: &Laid<Flowchart>) -> Vec<String> {
    let mut details = arrow_details(eng, element);
    if element.el.kind == FlowchartKind::Pool {
        let lanes: Vec<String> = lanes_in(eng, element.id())
            .iter()
            .map(|l| l.el.label.clone())
            .collect();
        if !lanes.is_empty() {
            details.push(format!("lanes {}", hiero_core::engine::list_labels(&lanes)));
        }
    }
    details
}
