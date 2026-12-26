//! What a file or an edit can hold for each element and arrow.

use hiero_core::file_check::{Field, FieldRule};

use crate::model::{FlowColor, FlowchartKind, LABEL_MAX};

const NAME_ALIGN: Field = Field::new(
    "nameAlign",
    FieldRule::OneOf {
        values: &["center", "right"],
        default: Some("left"),
    },
)
.noted("how the title is aligned across its top");

/// A pool's fields: which way its lanes run, and how its title is aligned.
const POOL_FIELDS: &[Field] = &[
    Field::new(
        "orientation",
        FieldRule::OneOf {
            values: &["vertical"],
            default: Some("horizontal"),
        },
    )
    .noted("lanes are columns and the flow goes down")
    .unset("rows, the flow going right"),
    NAME_ALIGN,
];

/// A lane's field: how its title is aligned.
const LANE_FIELDS: &[Field] = &[NAME_ALIGN];

/// A step's `color` field: any flowchart colour but `default`, its kind's own, which is left
/// out.
macro_rules! color_field {
    ($default:literal, [$($value:literal),*]) => {
        const { &[Field::new("color", FieldRule::OneOf {
                values: &[$($value),*],
                default: Some($default),
            })] }
    };
}

/// The `color` field of a step whose kind is drawn in `default` unless set.
const fn color_fields(default: FlowColor) -> &'static [Field] {
    match default {
        FlowColor::Blue => color_field!(
            "blue",
            [
                "green", "red", "yellow", "orange", "purple", "teal", "cream", "grey", "white"
            ]
        ),
        FlowColor::Green => color_field!(
            "green",
            [
                "blue", "red", "yellow", "orange", "purple", "teal", "cream", "grey", "white"
            ]
        ),
        FlowColor::Red => color_field!(
            "red",
            [
                "blue", "green", "yellow", "orange", "purple", "teal", "cream", "grey", "white"
            ]
        ),
        FlowColor::Yellow => color_field!(
            "yellow",
            [
                "blue", "green", "red", "orange", "purple", "teal", "cream", "grey", "white"
            ]
        ),
        FlowColor::Orange => color_field!(
            "orange",
            [
                "blue", "green", "red", "yellow", "purple", "teal", "cream", "grey", "white"
            ]
        ),
        FlowColor::Purple => color_field!(
            "purple",
            [
                "blue", "green", "red", "yellow", "orange", "teal", "cream", "grey", "white"
            ]
        ),
        FlowColor::Teal => color_field!(
            "teal",
            [
                "blue", "green", "red", "yellow", "orange", "purple", "cream", "grey", "white"
            ]
        ),
        FlowColor::Cream => color_field!(
            "cream",
            [
                "blue", "green", "red", "yellow", "orange", "purple", "teal", "grey", "white"
            ]
        ),
        FlowColor::Grey => color_field!(
            "grey",
            [
                "blue", "green", "red", "yellow", "orange", "purple", "teal", "cream", "white"
            ]
        ),
        FlowColor::White => color_field!(
            "white",
            [
                "blue", "green", "red", "yellow", "orange", "purple", "teal", "cream", "grey"
            ]
        ),
    }
}

pub(super) const ARROW_FIELDS: &[Field] = &[Field::new(
    "label",
    FieldRule::Text {
        name: "Label",
        max: LABEL_MAX,
    },
)
.noted("such as \"Yes\" or \"No\"")];

pub(super) fn file_fields(kind: FlowchartKind) -> &'static [Field] {
    match kind.default_color() {
        Some(default) => color_fields(default),
        None if kind == FlowchartKind::Pool => POOL_FIELDS,
        None => LANE_FIELDS,
    }
}
