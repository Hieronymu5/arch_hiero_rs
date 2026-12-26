//! What a file or an edit can hold for each element and arrow.

use hiero_core::file_check::{Field, FieldRule};

use crate::model::{
    ARROW_LABEL_MAX, CONNECTOR_MAX, ConceptualKind, DOMAIN_FONT_SIZE, NAME_FONT_SIZE,
    TRANSFORMATION_MAX,
};

/// A box's font size, left out at the usual 16, and a domain's, left out at its 20.
const FONT_SIZE: Field = Field::new(
    "fontSize",
    FieldRule::FontSize {
        default: NAME_FONT_SIZE,
    },
);

const DOMAIN_FONT_SIZE_FIELD: Field = Field::new(
    "fontSize",
    FieldRule::FontSize {
        default: DOMAIN_FONT_SIZE,
    },
);

const NAME_POSITION: Field = Field::new(
    "namePosition",
    FieldRule::OneOf {
        values: &["bottom"],
        default: Some("top"),
    },
)
.noted("its name centred along its bottom, under the applications it holds");

pub(super) const ARROW_FIELDS: &[Field] = &[
    Field::new(
        "mode",
        FieldRule::OneOf {
            values: &["manual"],
            default: Some("automated"),
        },
    ).noted("dashed; \"automated\" is solid; an arrow from an actor that's a person, not an agent, starts manual, and any other starts automated").unset("the one it starts as"),
    Field::new("bidirectional", FieldRule::True),
    Field::new(
        "payload",
        FieldRule::OneOf {
            values: &["email", "file"],
            default: Some("none"),
        },
    ).noted("what it carries, shown as an icon beside its start, opposite its text: an envelope or a page").unset("none, or give \"none\""),
    Field::new(
        "entityRelation",
        FieldRule::OneOf {
            values: &["one-to-many", "many-to-many"],
            default: Some("one-to-one"),
        },
    ).noted("a solid dot at its target for one-to-many, and at each end for many-to-many").unset("a plain line with no head, or give \"one-to-one\""),
    Field::new(
        "label",
        FieldRule::Text {
            name: "Text",
            max: ARROW_LABEL_MAX,
        },
    ),
    Field::new(
        "connector",
        FieldRule::Text {
            name: "Connector",
            max: CONNECTOR_MAX,
        },
    ).noted("e.g. \"API\"; on an actor's arrow to a process in an application or component, it's drawn where the arrow crosses into that application or component, and the arrow runs on to the process"),
    Field::new(
        "transformation",
        FieldRule::Text {
            name: "Transformation",
            max: TRANSFORMATION_MAX,
        },
    ),
    Field::new("manualOffset", FieldRule::Number).noted("pins it straight there; arrows run straight where their sides overlap anyway; ignored on an arrow to or from an actor, which always meets the actor in the middle of its side, and on one with routing, vertices, or an anchor"),
    // Its text has no position of its own, beside the start, so any can be kept.
    Field::new("labelPosition", FieldRule::Percent { default: None }).noted("how far along the line its label is, from its start to its end").unset("beside the start"),
    Field::new(
        "transformationPosition",
        FieldRule::Percent { default: Some(50) },
    ).noted("where its transformation box is along the line").unset("the middle"),
];

pub(super) fn file_fields(kind: ConceptualKind) -> &'static [Field] {
    match kind {
        ConceptualKind::Actor => {
            const {
                &[
                    Field::new("agent", FieldRule::True).noted("a bot"),
                    Field::new("group", FieldRule::True).noted("a team or a group, such as a sales team or a swarm of agents: three people, or bots, one in front of two, in the same 120 × 80 area, so its arrows attach as one actor's do"),
                ]
            }
        }
        ConceptualKind::Domain => &[DOMAIN_FONT_SIZE_FIELD, NAME_POSITION],
        ConceptualKind::Component => {
            const {
                &[
                    Field::new(
                        "componentType",
                        FieldRule::OneOf {
                            values: &["database", "storage"],
                            default: Some("default"),
                        },
                    ).noted("drawn as that figure, which holds nothing; a component holds another component only as a database or storage, such as the database a service keeps its data in").unset("a box"),
                    FONT_SIZE,
                ]
            }
        }
        ConceptualKind::Application => {
            const { &[Field::new("cloudHosted", FieldRule::True), FONT_SIZE] }
        }
        ConceptualKind::Process | ConceptualKind::Job | ConceptualKind::Entity => &[FONT_SIZE],
        ConceptualKind::File | ConceptualKind::Section => &[],
    }
}
