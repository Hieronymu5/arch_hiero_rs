//! An arrow's properties: a relationship's cardinality, or any other arrow's type, direction,
//! payload, and texts.

use egui::Ui;
use hiero_core::engine::{Conn, DiagramType, validate_length};
use hiero_core::model::{ArrowPayload, ConnectionId};
use hiero_editor::PropsCx;
use hiero_editor::theme::page_button;
use hiero_editor::widgets::{self, text_field};

use super::is_relation;
use crate::arrows::{self, place_automatically, straighten};
use crate::model::{
    ARROW_LABEL_MAX, ArrowMode, CONNECTOR_MAX, Conceptual, ConceptualArrow, EntityRelation,
    TRANSFORMATION_MAX,
};
use crate::rules::normalized_arrow;

/// The selected arrow's properties, and what straightens it or places it again.
pub(super) fn arrow_properties(
    ui: &mut Ui,
    cx: &mut PropsCx<'_, Conceptual>,
    connection: &Conn<Conceptual>,
) {
    let id = &connection.id;
    let current = &connection.props;
    let mut arrow = current.clone();
    let mut field = None;
    let text = current.label.as_deref();
    // The text over several lines, as it's drawn.
    if let Some(v) = arrow_text(ui, cx, (id, "label"), "Text", text, ARROW_LABEL_MAX) {
        arrow.label = Some(v);
        field = Some("label");
    }
    // A relationship between two entities has its cardinality in place of the rest.
    let relation = is_relation(cx.eng, connection);
    field = if relation {
        relation_fields(ui, &mut arrow)
    } else {
        flow_fields(ui, cx, connection, &mut arrow)
    }
    .or(field);
    if let Some(field) = field {
        commit_arrow(cx, connection, arrow, field);
    }
    cx.routing_field(ui, connection);
    if !relation {
        route_buttons(ui, cx, connection);
    }
}

/// The text field `key` of an arrow. Returns what's typed, when it isn't longer than `max`.
fn arrow_text(
    ui: &mut Ui,
    cx: &PropsCx<'_, Conceptual>,
    (id, key): (&ConnectionId, &str),
    label: &str,
    current: Option<&str>,
    max: usize,
) -> Option<String> {
    text_field(
        ui,
        cx.arrow_field_id(id, key),
        label,
        current.unwrap_or_default(),
        key == "label",
        |t| validate_length(label, t, max),
    )
}

/// The cardinality of a relationship between two entities. Changes `arrow` and returns the field
/// changed.
fn relation_fields(ui: &mut Ui, arrow: &mut ConceptualArrow) -> Option<&'static str> {
    let mut field = None;
    widgets::label(ui, "Relationship", false);
    ui.horizontal_wrapped(|ui| {
        for relation in EntityRelation::ALL {
            if ui
                .radio_value(&mut arrow.entity_relation, relation, relation.label())
                .changed()
            {
                field = Some("entityRelation");
            }
        }
    });
    field
}

/// Any other arrow's type, direction, payload, connector, and transformation. Changes `arrow`
/// and returns the field changed.
fn flow_fields(
    ui: &mut Ui,
    cx: &PropsCx<'_, Conceptual>,
    connection: &Conn<Conceptual>,
    arrow: &mut ConceptualArrow,
) -> Option<&'static str> {
    let id = &connection.id;
    let current = &connection.props;
    let mut field = None;
    widgets::label(ui, "Type", false);
    let mut manual = current.is_manual();
    ui.horizontal(|ui| {
        if ui.radio_value(&mut manual, false, "Automated").changed()
            || ui.radio_value(&mut manual, true, "Manual").changed()
        {
            field = Some("mode");
        }
    });
    arrow.mode = manual.then_some(ArrowMode::Manual);
    if widgets::checkbox(ui, &mut arrow.bidirectional, "Bi-directional").changed() {
        field = Some("bidirectional");
    }
    widgets::label(ui, "Payload", false);
    ui.horizontal(|ui| {
        for payload in ArrowPayload::ALL {
            if ui
                .radio_value(&mut arrow.payload, payload, payload.label())
                .changed()
            {
                field = Some("payload");
            }
        }
    });
    if let Some(v) = arrow_text(
        ui,
        cx,
        (id, "connector"),
        "Connector",
        current.connector.as_deref(),
        CONNECTOR_MAX,
    ) {
        arrow.connector = Some(v);
        field = Some("connector");
    }
    if let Some(v) = arrow_text(
        ui,
        cx,
        (id, "transformation"),
        "Transformation",
        current.transformation.as_deref(),
        TRANSFORMATION_MAX,
    ) {
        arrow.transformation = Some(v);
        field = Some("transformation");
    }
    field
}

/// Gives the arrow what was typed or chosen in `field`, when it's valid, and says what changed.
fn commit_arrow(
    cx: &mut PropsCx<'_, Conceptual>,
    connection: &Conn<Conceptual>,
    arrow: ConceptualArrow,
    field: &str,
) {
    let arrow = normalized_arrow(arrow);
    if Conceptual::validate_arrow(&arrow).is_err() || arrow == connection.props {
        return;
    }
    let relation = is_relation(cx.eng, connection);
    let before = connection.clone();
    cx.apply(Some(format!("{}:{field}", connection.id)), move |eng| {
        eng.set_connection_props(&before.id, arrow.clone());
        let name = eng.arrow_name(&before.source_id, &before.target_id);
        let said = if relation {
            relation_change(&name, &before.props, &arrow)
        } else {
            flow_change(&name, &before.props, &arrow)
        };
        if let Some(said) = said {
            eng.announcement = said;
        }
    });
}

/// What to say of the relationship `name`, changed from `was` to `arrow`.
fn relation_change(name: &str, was: &ConceptualArrow, arrow: &ConceptualArrow) -> Option<String> {
    (arrow.entity_relation != was.entity_relation).then(|| {
        format!(
            "{name} set to {}.",
            arrow.entity_relation.label().to_lowercase()
        )
    })
}

/// What to say of the arrow `name`, changed from `was` to `arrow`.
fn flow_change(name: &str, was: &ConceptualArrow, arrow: &ConceptualArrow) -> Option<String> {
    if arrow.is_manual() != was.is_manual() {
        let mode = if arrow.is_manual() {
            "manual"
        } else {
            "automated"
        };
        Some(format!("{name} set to {mode}."))
    } else if arrow.bidirectional != was.bidirectional {
        let way = if arrow.bidirectional {
            "bi-directional"
        } else {
            "one way"
        };
        Some(format!("{name} set to {way}."))
    } else if arrow.payload != was.payload {
        Some(if arrow.payload.is_none() {
            format!("{name} carries nothing shown.")
        } else {
            format!("{name} set to carry {}.", arrow.payload.spoken())
        })
    } else {
        None
    }
}

/// Straighten, for an arrow that can be, and Place automatically, for one moved by hand.
fn route_buttons(ui: &mut Ui, cx: &mut PropsCx<'_, Conceptual>, connection: &Conn<Conceptual>) {
    ui.add_space(6.0);
    let straightenable = arrows::range_for(cx.eng, &connection.id).is_some();
    ui.horizontal(|ui| {
        if straightenable && page_button(ui, "Straighten", false).clicked() {
            let id = connection.id.clone();
            cx.apply(None, move |eng| straighten(eng, &id));
        }
        if connection.props.manual_offset.is_some()
            && page_button(ui, "Place automatically", false).clicked()
        {
            let id = connection.id.clone();
            cx.apply(None, move |eng| place_automatically(eng, &id));
        }
    });
}
