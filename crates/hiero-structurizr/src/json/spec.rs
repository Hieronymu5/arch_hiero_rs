//! What a workspace's JSON can hold: each object's fields, and what their values can be.

use std::sync::LazyLock;

use crate::workspace::{
    ColorScheme, DocumentFormat, FilterMode, IconPosition, InteractionStyle, LineStyle, Location,
    MetadataSymbols, PaperSize, RankDirection, Role, Routing, Scope, Shape, ViewSortOrder,
    Visibility,
};

/// What a value can be: `Text` (also read from a number), a `Number`, a `Boolean`, `TextMap`
/// (name and text pairs, such as properties), one of some values, a list of something, an
/// object with fields, of which some are required, or, for a deployment node, which nests,
/// the deployment node's own.
pub(super) enum Spec {
    Text,
    Number,
    Boolean,
    TextMap,
    OneOf(&'static [&'static str]),
    List(Box<Spec>),
    Object(ObjectSpec),
    DeploymentNode,
}

pub(super) struct ObjectSpec {
    fields: Vec<(&'static str, Spec)>,
    pub(super) required: &'static [&'static str],
}

impl ObjectSpec {
    pub(super) fn field(&self, key: &str) -> Option<&Spec> {
        self.fields.iter().find(|(k, _)| *k == key).map(|(_, s)| s)
    }
}

fn list(spec: Spec) -> Spec {
    Spec::List(Box::new(spec))
}

fn object(fields: Vec<(&'static str, Spec)>, required: &'static [&'static str]) -> Spec {
    Spec::Object(ObjectSpec { fields, required })
}

/// `base`'s fields, then `more`.
fn with(
    base: fn() -> Vec<(&'static str, Spec)>,
    more: Vec<(&'static str, Spec)>,
) -> Vec<(&'static str, Spec)> {
    let mut fields = base();
    fields.extend(more);
    fields
}

fn perspective() -> Spec {
    object(
        vec![
            ("name", Spec::Text),
            ("description", Spec::Text),
            ("value", Spec::Text),
            ("url", Spec::Text),
        ],
        &["name"],
    )
}

/// What every element and relationship has.
fn model_item() -> Vec<(&'static str, Spec)> {
    vec![
        ("id", Spec::Text),
        ("tags", Spec::Text),
        ("url", Spec::Text),
        ("properties", Spec::TextMap),
        ("perspectives", list(perspective())),
    ]
}

fn relationship() -> Spec {
    object(
        with(
            model_item,
            vec![
                ("sourceId", Spec::Text),
                ("destinationId", Spec::Text),
                ("description", Spec::Text),
                ("technology", Spec::Text),
                ("interactionStyle", Spec::OneOf(InteractionStyle::VALUES)),
                ("linkedRelationshipId", Spec::Text),
            ],
        ),
        &["id", "sourceId", "destinationId"],
    )
}

/// What every element has.
fn element() -> Vec<(&'static str, Spec)> {
    with(
        model_item,
        vec![
            ("name", Spec::Text),
            ("description", Spec::Text),
            ("relationships", list(relationship())),
        ],
    )
}

fn documentation() -> Spec {
    let format = || Spec::OneOf(DocumentFormat::VALUES);
    object(
        vec![
            (
                "sections",
                list(object(
                    vec![
                        ("filename", Spec::Text),
                        ("title", Spec::Text),
                        ("elementId", Spec::Text),
                        ("order", Spec::Number),
                        ("format", format()),
                        ("content", Spec::Text),
                    ],
                    &[],
                )),
            ),
            (
                "decisions",
                list(object(
                    vec![
                        ("id", Spec::Text),
                        ("elementId", Spec::Text),
                        ("title", Spec::Text),
                        ("date", Spec::Text),
                        ("status", Spec::Text),
                        ("format", format()),
                        ("content", Spec::Text),
                        (
                            "links",
                            list(object(
                                vec![("id", Spec::Text), ("description", Spec::Text)],
                                &["id"],
                            )),
                        ),
                    ],
                    &["id"],
                )),
            ),
            (
                "images",
                list(object(
                    vec![
                        ("name", Spec::Text),
                        ("content", Spec::Text),
                        ("type", Spec::Text),
                    ],
                    &["name", "content"],
                )),
            ),
        ],
        &[],
    )
}

/// What a deployed instance has. It has no name of its own: it's named after what it is.
fn instance() -> Vec<(&'static str, Spec)> {
    with(
        element,
        vec![
            ("environment", Spec::Text),
            ("group", Spec::Text),
            ("instanceId", Spec::Number),
            ("deploymentGroups", list(Spec::Text)),
            (
                "healthChecks",
                list(object(
                    vec![
                        ("name", Spec::Text),
                        ("url", Spec::Text),
                        ("interval", Spec::Number),
                        ("timeout", Spec::Number),
                        ("headers", Spec::TextMap),
                    ],
                    &["name", "url"],
                )),
            ),
        ],
    )
}

fn deployment_node() -> Spec {
    let mut system_instance = instance();
    system_instance.push(("softwareSystemId", Spec::Text));
    let mut container_instance = instance();
    container_instance.push(("containerId", Spec::Text));
    object(
        with(
            element,
            vec![
                ("environment", Spec::Text),
                ("group", Spec::Text),
                ("technology", Spec::Text),
                ("instances", Spec::Text),
                ("children", list(Spec::DeploymentNode)),
                (
                    "infrastructureNodes",
                    list(object(
                        with(
                            element,
                            vec![
                                ("environment", Spec::Text),
                                ("group", Spec::Text),
                                ("technology", Spec::Text),
                            ],
                        ),
                        &["id", "name"],
                    )),
                ),
                (
                    "softwareSystemInstances",
                    list(object(system_instance, &["id", "softwareSystemId"])),
                ),
                (
                    "containerInstances",
                    list(object(container_instance, &["id", "containerId"])),
                ),
                ("deploymentGroups", list(Spec::Text)),
            ],
        ),
        &["id", "name"],
    )
}

fn model() -> Spec {
    let groupable = |more: Vec<(&'static str, Spec)>| {
        let mut fields = element();
        fields.push(("group", Spec::Text));
        fields.extend(more);
        object(fields, &["id", "name"])
    };
    let component = groupable(vec![
        ("technology", Spec::Text),
        ("documentation", documentation()),
    ]);
    let container = groupable(vec![
        ("technology", Spec::Text),
        ("components", list(component)),
        ("documentation", documentation()),
    ]);
    object(
        vec![
            ("properties", Spec::TextMap),
            ("enterprise", object(vec![("name", Spec::Text)], &["name"])),
            (
                "people",
                list(groupable(vec![("location", Spec::OneOf(Location::VALUES))])),
            ),
            (
                "softwareSystems",
                list(groupable(vec![
                    ("location", Spec::OneOf(Location::VALUES)),
                    ("containers", list(container)),
                    ("documentation", documentation()),
                ])),
            ),
            (
                "customElements",
                list(groupable(vec![("metadata", Spec::Text)])),
            ),
            ("deploymentNodes", list(Spec::DeploymentNode)),
        ],
        &[],
    )
}

/// What every view has.
fn view() -> Vec<(&'static str, Spec)> {
    vec![
        ("key", Spec::Text),
        ("generatedKey", Spec::Boolean),
        ("order", Spec::Number),
        ("name", Spec::Text),
        ("title", Spec::Text),
        ("description", Spec::Text),
        ("properties", Spec::TextMap),
    ]
}

/// What every view of the model's elements has.
fn model_view() -> Vec<(&'static str, Spec)> {
    with(
        view,
        vec![
            ("softwareSystemId", Spec::Text),
            ("paperSize", Spec::OneOf(PaperSize::VALUES)),
            (
                "dimensions",
                object(
                    vec![("width", Spec::Number), ("height", Spec::Number)],
                    &["width", "height"],
                ),
            ),
            (
                "automaticLayout",
                object(
                    vec![
                        ("rankDirection", Spec::OneOf(RankDirection::VALUES)),
                        ("rankSeparation", Spec::Number),
                        ("nodeSeparation", Spec::Number),
                        ("edgeSeparation", Spec::Number),
                        ("vertices", Spec::Boolean),
                    ],
                    &[],
                ),
            ),
            (
                "elements",
                list(object(
                    vec![("id", Spec::Text), ("x", Spec::Number), ("y", Spec::Number)],
                    &["id"],
                )),
            ),
            (
                "relationships",
                list(object(
                    vec![
                        ("id", Spec::Text),
                        ("description", Spec::Text),
                        ("order", Spec::Text),
                        ("response", Spec::Boolean),
                        (
                            "vertices",
                            list(object(
                                vec![("x", Spec::Number), ("y", Spec::Number)],
                                &["x", "y"],
                            )),
                        ),
                        ("routing", Spec::OneOf(Routing::VALUES)),
                        ("jump", Spec::Boolean),
                        ("position", Spec::Number),
                        ("url", Spec::Text),
                        ("properties", Spec::TextMap),
                    ],
                    &["id"],
                )),
            ),
            (
                "animations",
                list(object(
                    vec![
                        ("order", Spec::Number),
                        ("elements", list(Spec::Text)),
                        ("relationships", list(Spec::Text)),
                    ],
                    &["order"],
                )),
            ),
        ],
    )
}

fn style() -> Vec<(&'static str, Spec)> {
    vec![
        ("tag", Spec::Text),
        ("colorScheme", Spec::OneOf(ColorScheme::VALUES)),
        ("properties", Spec::TextMap),
    ]
}

fn views() -> Spec {
    let model_view_with = |more: Vec<(&'static str, Spec)>, required: &'static [&'static str]| {
        list(object(with(model_view, more), required))
    };
    let element_style = object(
        with(
            style,
            vec![
                ("shape", Spec::OneOf(Shape::VALUES)),
                ("background", Spec::Text),
                ("stroke", Spec::Text),
                ("strokeWidth", Spec::Number),
                ("color", Spec::Text),
                ("border", Spec::OneOf(LineStyle::VALUES)),
                ("opacity", Spec::Number),
                ("width", Spec::Number),
                ("height", Spec::Number),
                ("fontSize", Spec::Number),
                ("icon", Spec::Text),
                ("iconPosition", Spec::OneOf(IconPosition::VALUES)),
                ("metadata", Spec::Boolean),
                ("description", Spec::Boolean),
            ],
        ),
        &["tag"],
    );
    let relationship_style = object(
        with(
            style,
            vec![
                ("thickness", Spec::Number),
                ("color", Spec::Text),
                ("dashed", Spec::Boolean),
                ("style", Spec::OneOf(LineStyle::VALUES)),
                ("routing", Spec::OneOf(Routing::VALUES)),
                ("jump", Spec::Boolean),
                ("fontSize", Spec::Number),
                ("width", Spec::Number),
                ("position", Spec::Number),
                ("opacity", Spec::Number),
                ("metadata", Spec::Boolean),
                ("description", Spec::Boolean),
            ],
        ),
        &["tag"],
    );
    let terminology = object(
        [
            "enterprise",
            "person",
            "softwareSystem",
            "container",
            "component",
            "code",
            "deploymentNode",
            "infrastructureNode",
            "relationship",
        ]
        .into_iter()
        .map(|k| (k, Spec::Text))
        .collect(),
        &[],
    );
    object(
        vec![
            (
                "systemLandscapeViews",
                model_view_with(vec![("enterpriseBoundaryVisible", Spec::Boolean)], &["key"]),
            ),
            (
                "systemContextViews",
                model_view_with(
                    vec![("enterpriseBoundaryVisible", Spec::Boolean)],
                    &["key", "softwareSystemId"],
                ),
            ),
            (
                "containerViews",
                model_view_with(
                    vec![("externalSoftwareSystemBoundariesVisible", Spec::Boolean)],
                    &["key", "softwareSystemId"],
                ),
            ),
            (
                "componentViews",
                model_view_with(
                    vec![
                        ("containerId", Spec::Text),
                        ("externalContainerBoundariesVisible", Spec::Boolean),
                    ],
                    &["key", "containerId"],
                ),
            ),
            (
                "dynamicViews",
                model_view_with(
                    vec![
                        ("elementId", Spec::Text),
                        ("externalBoundariesVisible", Spec::Boolean),
                    ],
                    &["key"],
                ),
            ),
            (
                "deploymentViews",
                model_view_with(vec![("environment", Spec::Text)], &["key", "environment"]),
            ),
            (
                "filteredViews",
                list(object(
                    with(
                        view,
                        vec![
                            ("baseViewKey", Spec::Text),
                            ("mode", Spec::OneOf(FilterMode::VALUES)),
                            ("tags", list(Spec::Text)),
                        ],
                    ),
                    &["key", "baseViewKey", "mode"],
                )),
            ),
            ("customViews", model_view_with(vec![], &["key"])),
            (
                "imageViews",
                list(object(
                    with(
                        view,
                        vec![
                            ("elementId", Spec::Text),
                            ("content", Spec::Text),
                            ("contentLight", Spec::Text),
                            ("contentDark", Spec::Text),
                            ("contentType", Spec::Text),
                        ],
                    ),
                    &["key"],
                )),
            ),
            (
                "configuration",
                object(
                    vec![
                        (
                            "styles",
                            object(
                                vec![
                                    ("elements", list(element_style)),
                                    ("relationships", list(relationship_style)),
                                ],
                                &[],
                            ),
                        ),
                        ("themes", list(Spec::Text)),
                        ("terminology", terminology),
                        ("metadataSymbols", Spec::OneOf(MetadataSymbols::VALUES)),
                        ("defaultView", Spec::Text),
                        ("lastSavedView", Spec::Text),
                        ("viewSortOrder", Spec::OneOf(ViewSortOrder::VALUES)),
                        ("properties", Spec::TextMap),
                    ],
                    &[],
                ),
            ),
        ],
        &[],
    )
}

fn workspace() -> Spec {
    object(
        vec![
            ("id", Spec::Number),
            ("name", Spec::Text),
            ("description", Spec::Text),
            ("version", Spec::Text),
            ("thumbnail", Spec::Text),
            ("lastModifiedDate", Spec::Text),
            ("lastModifiedUser", Spec::Text),
            ("lastModifiedAgent", Spec::Text),
            ("properties", Spec::TextMap),
            (
                "configuration",
                object(
                    vec![
                        ("scope", Spec::OneOf(Scope::VALUES)),
                        ("visibility", Spec::OneOf(Visibility::VALUES)),
                        (
                            "users",
                            list(object(
                                vec![
                                    ("username", Spec::Text),
                                    ("role", Spec::OneOf(Role::VALUES)),
                                ],
                                &["username", "role"],
                            )),
                        ),
                    ],
                    &[],
                ),
            ),
            ("model", model()),
            ("views", views()),
            ("documentation", documentation()),
        ],
        &[],
    )
}

/// The workspace's spec, and the deployment node's, which nests in itself.
pub(super) struct Specs {
    pub(super) workspace: Spec,
    pub(super) deployment_node: Spec,
}

pub(super) static SPECS: LazyLock<Specs> = LazyLock::new(|| Specs {
    workspace: workspace(),
    deployment_node: deployment_node(),
});
