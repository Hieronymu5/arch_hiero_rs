//! What a file or an edit can hold for each element and arrow.

use hiero_core::file_check::{Field, FieldRule, LABEL_POSITION_FIELD};
use serde_json::{Map, Value};

use crate::model::{
    ARROW_DESCRIPTION_MAX, ARROW_TECHNOLOGY_MAX, C4Kind, MAX_INSTANCE_COUNT, TECHNOLOGY_MAX,
    TYPE_NAME_MAX,
};

const COLOR_FIELD: Field = Field::new(
    "color",
    FieldRule::OneOf {
        values: &["green", "orange", "red"],
        default: Some("blue"),
    },
);

const TECHNOLOGY_FIELD: Field = Field::new(
    "technology",
    FieldRule::Text {
        name: "Technology",
        max: TECHNOLOGY_MAX,
    },
);

const TYPE_NAME_FIELD: Field = Field::new(
    "typeName",
    FieldRule::Text {
        name: "Type",
        max: TYPE_NAME_MAX,
    },
).noted("shown in square brackets in place of [Person], [Software System], or [Element], e.g. \"Customer\"").unset("the usual type");

const CONTAINER_TYPE_FIELD: Field = Field::new(
    "containerType",
    FieldRule::OneOf {
        values: &[
            "web-application",
            "static-content",
            "backend",
            "service",
            "queue",
            "topic",
            "store",
            "database",
        ],
        default: Some("default"),
    },
).noted("web-application is a browser window; static-content a folder; backend a box with a prompt; service a hexagon, 200 × 160: a microservice; queue and topic a cylinder on its side, 240 × 120: model each queue or topic as its own container, which publishers and subscribers point to; store a bucket; database a cylinder").unset("a plain box");

const BOUNDARY_TYPE_FIELD: Field = Field::new(
    "boundaryType",
    FieldRule::OneOf {
        values: &["container", "group", "deployment-node", "enterprise"],
        default: Some("system"),
    },
);

/// A deployment node's boundary also names its technology and how many there are.
pub(super) const DEPLOYMENT_NODE_FIELDS: &[Field] = &[
    TECHNOLOGY_FIELD,
    Field::new(
        "instanceCount",
        FieldRule::CountOrRange {
            max: MAX_INSTANCE_COUNT,
        },
    ),
];

/// Every element has a colour. People and systems can name their own type; containers have a
/// type that sets their shape, and a technology, as components do; boundaries say what
/// they're round.
const PERSON_FIELDS: &[Field] = &[COLOR_FIELD, TYPE_NAME_FIELD];

const CONTAINER_FIELDS: &[Field] = &[COLOR_FIELD, CONTAINER_TYPE_FIELD, TECHNOLOGY_FIELD];

const COMPONENT_FIELDS: &[Field] = &[COLOR_FIELD, TECHNOLOGY_FIELD];

const BOUNDARY_FIELDS: &[Field] = &[COLOR_FIELD, BOUNDARY_TYPE_FIELD];

pub(super) const ARROW_FIELDS: &[Field] = &[
    Field::new(
        "description",
        FieldRule::Text {
            name: "Description",
            max: ARROW_DESCRIPTION_MAX,
        },
    )
    .noted("e.g. \"Makes API requests to\""),
    Field::new(
        "technology",
        FieldRule::Text {
            name: "Technology",
            max: ARROW_TECHNOLOGY_MAX,
        },
    )
    .noted("e.g. \"JSON/HTTPS\", shown in square brackets"),
    LABEL_POSITION_FIELD.noted(
        "how far along the line its description and technology are, from its start to its end",
    ),
];

pub(super) fn file_fields(kind: C4Kind) -> &'static [Field] {
    match kind {
        C4Kind::Person | C4Kind::System | C4Kind::Element => PERSON_FIELDS,
        C4Kind::Container => CONTAINER_FIELDS,
        C4Kind::Component | C4Kind::InfrastructureNode => COMPONENT_FIELDS,
        C4Kind::Boundary => BOUNDARY_FIELDS,
    }
}

pub(super) fn more_file_fields(kind: C4Kind, element: &Map<String, Value>) -> &'static [Field] {
    let deployment_node = kind == C4Kind::Boundary
        && element.get("boundaryType").and_then(Value::as_str) == Some("deployment-node");
    if deployment_node {
        DEPLOYMENT_NODE_FIELDS
    } else {
        &[]
    }
}
