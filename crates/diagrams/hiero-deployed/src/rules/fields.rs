//! What a file or an edit can hold for each element and arrow.

use hiero_core::file_check::{Field, FieldRule};

use crate::model::{
    CHARACTERISTICS_MAX, DeployedKind, MAX_INSTANCE_COUNT, MAX_PROTOCOLS, PROTOCOLS_MAX,
};
use crate::tech_stack;

/// Where a technology comes in the catalogue, if it's in it.
pub(super) fn technology_position(id: &str) -> Option<usize> {
    tech_stack::TECH_STACK.iter().position(|item| item.id == id)
}

pub(super) fn file_fields(kind: DeployedKind) -> &'static [Field] {
    match kind {
        DeployedKind::Layer => {
            const {
                &[Field::new(
                    "characteristics",
                    FieldRule::List {
                        name: "Characteristics",
                        max: CHARACTERISTICS_MAX,
                        max_items: None,
                    },
                )]
            }
        }
        DeployedKind::Component => {
            const {
                &[
                    Field::new(
                        "instanceCount",
                        FieldRule::CountOrRange {
                            max: MAX_INSTANCE_COUNT,
                        },
                    ),
                    Field::new(
                        "protocols",
                        FieldRule::List {
                            name: "Protocols",
                            max: PROTOCOLS_MAX,
                            max_items: Some(MAX_PROTOCOLS),
                        },
                    ),
                    Field::new(
                        "techStack",
                        FieldRule::Ids {
                            position: technology_position,
                            noun: "technology",
                        },
                    ),
                    Field::new(
                        "dependency",
                        FieldRule::OneOf {
                            values: &["internal", "external"],
                            default: None,
                        },
                    )
                    .unset("a core component"),
                ]
            }
        }
    }
}
