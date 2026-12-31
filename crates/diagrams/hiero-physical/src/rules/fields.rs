//! What a file or an edit can hold for each element and arrow.

use hiero_core::file_check::{Field, FieldRule, LABEL_POSITION_FIELD};

use crate::icons;
use crate::model::{MAX_INSTANCE_COUNT, PORT_MAX, PROTOCOL_MAX, PhysicalKind, ZONE_FONT_SIZE};

pub(super) const ARROW_FIELDS: &[Field] = &[
    Field::new(
        "protocol",
        FieldRule::RequiredText {
            name: "Protocol",
            max: PROTOCOL_MAX,
            blank: "Enter a protocol.",
        },
    ),
    Field::new(
        "port",
        FieldRule::RequiredText {
            name: "Port",
            max: PORT_MAX,
            blank: "Enter a port.",
        },
    ),
    LABEL_POSITION_FIELD
        .noted("how far along the line its protocol and port are, from its start to its end")
        .unset("the middle, moved off any firewall in the way"),
];

pub(super) fn file_fields(kind: PhysicalKind) -> &'static [Field] {
    const INSTANCES: Field = Field::new(
        "instanceCount",
        FieldRule::CountOrRange {
            max: MAX_INSTANCE_COUNT,
        },
    )
    .noted("how many there are, or a database's nodes");
    const ICON: Field = Field::new(
        "iconId",
        FieldRule::Known {
            problem: icons::problem,
            what: "an icon's id",
        },
    );
    const CORNER_ICON: Field = ICON.noted("in its top-left corner").unset("none");
    match kind {
        PhysicalKind::Database => {
            const {
                &[
                    Field::new(
                        "databaseType",
                        FieldRule::OneOf {
                            values: &[
                                "postgresql",
                                "mysql",
                                "oracle",
                                "mongodb",
                                "mssql",
                                "cassandra",
                            ],
                            default: None,
                        },
                    ),
                    INSTANCES,
                ]
            }
        }
        PhysicalKind::Server => {
            const {
                &[
                    Field::new(
                        "serverType",
                        FieldRule::OneOf {
                            values: &["virtual-machine", "container"],
                            default: Some("physical"),
                        },
                    ),
                    INSTANCES,
                ]
            }
        }
        PhysicalKind::Zone => {
            const {
                &[
                    Field::new(
                        "zoneColor",
                        FieldRule::OneOf {
                            values: &["red", "yellow", "green"],
                            default: Some("blue"),
                        },
                    ),
                    Field::new("firewall", FieldRule::True).noted("each arrow from outside the zone shows a firewall where it crosses the zone's edge").unset("none"),
                    Field::new("overlay", FieldRule::True).noted("its fill is see-through, 30% opaque, to go over other zones, and what's inside it isn't in it, so it holds nothing").unset("a solid zone"),
                    CORNER_ICON,
                    Field::new(
                        "fontSize",
                        FieldRule::FontSize {
                            default: ZONE_FONT_SIZE,
                        },
                    )
                    .noted("its name's size"),
                    Field::new(
                        "namePosition",
                        FieldRule::OneOf {
                            values: &["top", "bottom"],
                            default: None,
                        },
                    )
                    .noted("where its name sits")
                    .unset("the bottom in a network, or else the top"),
                    Field::new(
                        "nameAlign",
                        FieldRule::OneOf {
                            values: &["center", "right"],
                            default: Some("left"),
                        },
                    ),
                ]
            }
        }
        PhysicalKind::Network => const { &[CORNER_ICON] },
        PhysicalKind::Icon => {
            const {
                &[
                    ICON.noted("what it's drawn as").unset("an empty tile"),
                    INSTANCES,
                ]
            }
        }
        _ => &[],
    }
}
