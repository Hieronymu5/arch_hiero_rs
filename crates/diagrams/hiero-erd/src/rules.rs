//! The entity relationship type's rules: how large tables are, how relationships are stored,
//! and how both are checked and read out.

use hiero_core::engine::{
    Created, DiagramSettings, DiagramType, El, Engine, Laid, MovableLabel, Placement, ResizeLimits,
    validate_label, validate_length,
};
use hiero_core::entity_attributes::{EntityAttribute, check_attributes, problem, tidy};
use hiero_core::file_check::{Field, FieldRule, Fields, LABEL_POSITION_FIELD};
use hiero_core::geometry::{Rect, Size};
use hiero_core::model::{DiagramTypeId, ElementId, KindInfo, NoColors};
use hiero_core::table;
use hiero_core::text::MeasureText;

use crate::model::{Erd, ErdKind, ErdProps, LABEL_MAX, PALETTE, Relationship};

/// A relationship's own fields: what a file can have in them, and what agents are told.
const ARROW_FIELDS: &[Field] = &[
    Field::new(
        "label",
        FieldRule::Text {
            name: "Text",
            max: LABEL_MAX,
        },
    )
    .noted("shown along the line"),
    LABEL_POSITION_FIELD,
    Field::new(
        "sourceCardinality",
        FieldRule::OneOf {
            values: &["zero-or-one", "many", "one", "zero-or-many", "one-or-many"],
            default: Some("one-only"),
        },
    )
    .noted("how many of its source's rows it joins"),
    Field::new(
        "targetCardinality",
        FieldRule::OneOf {
            values: &["zero-or-one", "many", "one", "one-only", "one-or-many"],
            default: Some("zero-or-many"),
        },
    )
    .noted("how many of its target's rows it joins"),
];

/// The attribute a new table starts with.
fn new_table_key() -> EntityAttribute {
    EntityAttribute {
        data_type: Some("int".into()),
        primary_key: true,
        ..EntityAttribute::named("id")
    }
}

/// A relationship as stored: its text trimmed, and left out when blank.
pub fn normalized_arrow(arrow: Relationship) -> Relationship {
    Relationship {
        label: arrow
            .label
            .map(|t| t.trim().to_owned())
            .filter(|t| !t.is_empty()),
        ..arrow
    }
}

/// Such as "One (and only one) to zero or many, to Order (places)", in a table's list of its
/// relationships.
pub fn arrow_title(arrow: &Relationship, outgoing: bool, other: &str) -> String {
    let title = format!(
        "{} to {}, {} {other}",
        arrow.source_cardinality.label(),
        arrow.target_cardinality.label().to_lowercase(),
        if outgoing { "to" } else { "from" }
    );
    match &arrow.label {
        Some(label) => format!("{title} ({label})"),
        None => title,
    }
}

/// Such as "referred_by int foreign key optional", as it's read out.
fn spoken(attribute: &EntityAttribute) -> String {
    let mut words = vec![attribute.name.as_str()];
    words.extend(attribute.data_type.as_deref());
    if attribute.primary_key {
        words.push("primary key");
    }
    if attribute.foreign_key {
        words.push("foreign key");
    }
    if !attribute.is_required() {
        words.push("optional");
    }
    words.join(" ")
}

fn size_of(element: &El<Erd>, measure: &dyn MeasureText) -> Size {
    table::size(&element.label, &element.props.attributes, measure)
}

impl DiagramType for Erd {
    const PROPS_DOC: &'static str = crate::model::PROPS_DOC;
    const ID: DiagramTypeId = DiagramTypeId::Erd;
    type Kind = ErdKind;
    type Props = ErdProps;
    type Arrow = Relationship;
    type Colors = NoColors;

    const ARROW_FIELDS: &'static [Field] = ARROW_FIELDS;
    /// Such as from an address to an order, for billing and for shipping.
    const REPEATED_ARROWS: bool = true;
    const SELF_ARROWS: bool = true;
    const SELF_ARROWS_BY_DRAG: bool = false;

    hiero_core::arrow_route_methods!(Relationship);

    hiero_core::arrow_label_position_methods!(Relationship);

    fn palette() -> &'static [KindInfo<ErdKind>] {
        &PALETTE
    }

    fn file_fields(_kind: ErdKind) -> &'static [Field] {
        &[]
    }

    const ELEMENT_CHECKED_KEYS: &'static [&'static str] = &["attributes"];

    /// Its attributes, which can be keys.
    fn check_file_element(
        _kind: ErdKind,
        element: &serde_json::Map<String, serde_json::Value>,
        at: &str,
    ) -> Result<(), String> {
        check_attributes(&Fields::new(at, element), true)
    }

    /// A table starts with its primary key; a view with no attributes.
    fn created(
        eng: &mut Engine<Self>,
        kind: &'static KindInfo<ErdKind>,
        placement: Placement,
    ) -> Created<Self> {
        let mut created = eng.base_created(kind, placement);
        if kind.kind == ErdKind::Table {
            for element in &mut created.added {
                element.props.attributes = vec![new_table_key()];
            }
        }
        created
    }

    /// As large as its name and attributes need.
    fn natural_size(
        element: &El<Self>,
        info: &'static KindInfo<ErdKind>,
        measure: &dyn MeasureText,
    ) -> Size {
        let least = size_of(element, measure);
        Size::new(least.width.max(info.size().width), least.height)
    }

    fn minimum_size(
        _settings: &DiagramSettings,
        element: &El<Self>,
        _info: &'static KindInfo<ErdKind>,
        measure: &dyn MeasureText,
    ) -> Option<Size> {
        Some(size_of(element, measure))
    }

    fn resize_limits(eng: &Engine<Self>, element: &Laid<Self>) -> ResizeLimits {
        ResizeLimits {
            min_size: size_of(&element.el, eng.measure()),
            ..eng.base_resize_limits(element)
        }
    }

    /// Keeps only the width: the height always follows the attributes.
    fn resized(
        eng: &Engine<Self>,
        elements: Vec<El<Self>>,
        id: &ElementId,
        rect: Rect,
    ) -> Vec<El<Self>> {
        let mut resized = eng.base_resized(elements, id, rect);
        for element in resized.iter_mut().filter(|e| e.id == *id) {
            element.height = None;
        }
        resized
    }

    /// Any table or view, itself too, as a table can refer to its own rows.
    fn can_connect(_eng: &Engine<Self>, source: &Laid<Self>, target: &Laid<Self>) -> bool {
        source.info.connects_to.contains(&target.el.kind)
    }

    fn arrow_target_label(source: &Laid<Self>, target: &Laid<Self>) -> String {
        if source.id() == target.id() {
            format!("{} (itself)", target.el.label)
        } else {
            target.el.label.clone()
        }
    }

    /// Elbowed, as entity relationship diagrams are usually drawn.
    fn new_arrow(_eng: &Engine<Self>, _source: &ElementId, _target: &ElementId) -> Relationship {
        Relationship {
            routing: hiero_core::arrow_path::Routing::Elbow,
            ..Relationship::default()
        }
    }

    fn normalized_arrow(arrow: Relationship) -> Relationship {
        normalized_arrow(arrow)
    }

    fn movable_labels(arrow: &Relationship) -> Vec<MovableLabel> {
        MovableLabel::caption(arrow.label.is_some())
    }

    /// Each attribute, as the drawing itself isn't read out.
    fn extra_details(_eng: &Engine<Self>, element: &Laid<Self>) -> Vec<String> {
        element.el.props.attributes.iter().map(spoken).collect()
    }

    /// Keeps the attributes tidy, such as a primary key not said to be required too.
    fn apply_element(
        eng: &mut Engine<Self>,
        id: &ElementId,
        with: El<Self>,
        parent_id: Option<ElementId>,
    ) {
        let props = ErdProps {
            attributes: tidy(with.props.attributes.clone()),
        };
        eng.apply_changes(id, El::<Self> { props, ..with }, parent_id);
    }

    fn validate_element(element: &El<Self>) -> Result<(), String> {
        validate_label(&element.label)?;
        problem(&element.props.attributes).map_or(Ok(()), Err)
    }

    fn validate_arrow(arrow: &Relationship) -> Result<(), String> {
        validate_length(
            "Text",
            arrow.label.as_deref().unwrap_or_default(),
            LABEL_MAX,
        )
    }
}

#[cfg(test)]
mod tests;
