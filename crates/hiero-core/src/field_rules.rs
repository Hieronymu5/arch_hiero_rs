//! Reusable field-schema types and file-validation message helpers.

use serde_json::{Map, Value};

pub(crate) mod fields;
pub(crate) mod messages;

pub(crate) type Object = Map<String, Value>;

/// The longest diagram name, element name, and diagram description.
pub(crate) const NAME_MAX: usize = 100;

pub use fields::{
    ARROW_ROUTING_FIELDS, DescriptionRule, Field, FieldRule, Fields, LABEL_POSITION_FIELD,
    ROUTING_FIELD, SOURCE_ANCHOR_FIELD, TARGET_ANCHOR_FIELD, URL_MAX, VERTICES_FIELD,
    first_unknown, is_web_address,
};
pub use messages::{chars, is_empty, left_out, must_be, one_of};
