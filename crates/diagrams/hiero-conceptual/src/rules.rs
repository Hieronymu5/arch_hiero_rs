//! The conceptual diagram's rules: figures for actors, files, and some components, and what screen
//! readers hear about arrows.

use hiero_core::arrow_path::ArrowRoute;
use hiero_core::engine::{
    Child, Conn, Created, DiagramSettings, DiagramType, El, Engine, LabelPart, Laid, MovableLabel,
    Placement, ResizeLimits, descendant_ids, validate_label, validate_length,
};
use hiero_core::entity_attributes::SHOW_ENTITY_ATTRIBUTES;
use hiero_core::figures::component::FIGURE_SIZE;
use hiero_core::file_check::{
    DescriptionRule, Field, FieldRule, ROUTING_FIELD, SOURCE_ANCHOR_FIELD, TARGET_ANCHOR_FIELD,
    VERTICES_FIELD,
};
use hiero_core::geometry::{GRID, Size};
use hiero_core::layout::{CONTAINER_HEADER, CONTAINER_PADDING, MIN_ELEMENT_SIZE};
use hiero_core::look::{
    DESCRIPTION_GAP, DiagramColors, box_text_height, container_description, description_style,
};
use hiero_core::model::{DiagramTypeId, ElementId, KindInfo};
use hiero_core::name_size::{description_size, header_for, on_grid, validate_font_size};
use hiero_core::text::MeasureText;

use crate::model::{
    ARROW_LABEL_MAX, ArrowMode, CONNECTOR_MAX, ComponentType, Conceptual, ConceptualArrow,
    ConceptualKind, ConceptualProps, DATABASE_ENTRY, DESCRIPTION_MAX, DOMAIN_FONT_SIZE,
    NAME_FONT_SIZE, PALETTE, STORAGE_ENTRY, TRANSFORMATION_MAX,
};

/// The component type an element added from the palette entry `entry` starts as: a database
/// from the Database entry, and storage from the Storage one.
pub fn entry_component_type(entry: &KindInfo<ConceptualKind>) -> Option<ComponentType> {
    match entry.palette_label {
        Some(DATABASE_ENTRY) if entry.kind.has_component_type() => Some(ComponentType::Database),
        Some(STORAGE_ENTRY) if entry.kind.has_component_type() => Some(ComponentType::Storage),
        _ => None,
    }
}

/// Whether `child` is a component that is, or starts as, a database or storage.
fn typed_component(child: Child<'_, Conceptual>) -> bool {
    match child {
        Child::Element(e) => e.kind.has_component_type() && e.props.component_type.is_some(),
        Child::Entry(k) => entry_component_type(k).is_some(),
    }
}

/// A figure drawn above an element's name instead of a box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Figure {
    Person,
    Bot,
    Database,
    Storage,
    File,
}

/// A box's font size, left out at the usual 16, and a domain's, left out at its 20.
const FONT_SIZE: Field = Field {
    key: "fontSize",
    rule: FieldRule::FontSize {
        default: NAME_FONT_SIZE,
    },
};
const DOMAIN_FONT_SIZE_FIELD: Field = Field {
    key: "fontSize",
    rule: FieldRule::FontSize {
        default: DOMAIN_FONT_SIZE,
    },
};

const NAME_POSITION: Field = Field {
    key: "namePosition",
    rule: FieldRule::OneOf {
        values: &["bottom"],
        default: Some("top"),
    },
};

/// The height of a line of a box's name in `size`, as it's drawn.
fn name_line_height(size: u32) -> f64 {
    (f64::from(size) * 1.5).round()
}

/// The height of the band a domain's name takes along its top or bottom: the usual header for
/// its own size or smaller, and taller for a larger name, to the grid, so it stays clear of the
/// applications it holds. Any description under the name makes it taller again, wrapped across
/// the domain's `width` as it's drawn.
pub fn name_band(element: &El<Conceptual>, width: f64, measure: &dyn MeasureText) -> f64 {
    let size = element.props.font_size_of(element.kind);
    let band = if size <= element.kind.default_font_size() {
        CONTAINER_HEADER
    } else {
        header_for(f64::from(size))
    };
    let description = container_description(
        element.description.as_deref(),
        width,
        measure,
        Some(description_size(f64::from(size))),
    );
    if description.lines.is_empty() {
        return band;
    }
    // As the name is drawn: 8 px from the edge, on a line 1.3 times its size, with the
    // description under it and at least the usual header's 6 px after that.
    let name_line = (f64::from(size) * 1.3).round();
    let text = name_line + DESCRIPTION_GAP + description.height();
    band.max(on_grid(8.0 + text + 6.0))
}

/// How much taller a box's header gets for its name, and any description, in its own size,
/// such as an application's above the components it holds: the extra height of their lines,
/// to the grid.
pub fn larger_header_text(element: &El<Conceptual>, described: bool) -> f64 {
    let size = element.props.font_size_of(element.kind);
    let name = (name_line_height(size) - name_line_height(NAME_FONT_SIZE)).max(0.0);
    let description = if described {
        let line =
            |size: u32| description_style(Some(description_size(f64::from(size)))).line_height;
        (line(size) - line(NAME_FONT_SIZE)).max(0.0)
    } else {
        0.0
    };
    let extra = name + description;
    if extra > 0.0 {
        (extra / GRID).ceil() * GRID
    } else {
        0.0
    }
}

/// The figure an element is drawn as, if any.
/// Whether `text` has more than spaces.
fn has_text(text: &Option<String>) -> bool {
    text.as_deref().is_some_and(|t| !t.trim().is_empty())
}

/// Whether `element` is a component box, process, job, or entity with a description, drawn
/// under its name, so it's as tall as they need.
fn is_described_box(element: &El<Conceptual>) -> bool {
    matches!(
        element.kind,
        ConceptualKind::Component
            | ConceptualKind::Process
            | ConceptualKind::Job
            | ConceptualKind::Entity
    ) && figure_of(element).is_none()
        && has_text(&element.description)
}

/// The height a component box, process, job, or entity `width` wide needs for its name and
/// its description, each in its own size, on the grid: the text, with 12 px of padding and up
/// to 4 px of border.
pub fn described_box_height(
    element: &El<Conceptual>,
    width: f64,
    measure: &dyn MeasureText,
) -> f64 {
    let name_size = f64::from(element.props.font_size_of(element.kind));
    let text = box_text_height(
        &element.label,
        element.description.as_deref().map(str::trim),
        width,
        measure,
        Some(name_size),
        Some(description_size(name_size)),
    );
    on_grid(text + 16.0)
}

/// Whether the diagram shows its entities' attributes.
pub fn shows_attributes(settings: &DiagramSettings) -> bool {
    settings.flag(SHOW_ENTITY_ATTRIBUTES)
}

/// The attributes `element` draws: an entity's, while the diagram shows them.
pub fn shown_attributes<'a>(
    settings: &DiagramSettings,
    element: &'a El<Conceptual>,
) -> &'a [hiero_core::entity_attributes::EntityAttribute] {
    if element.kind == ConceptualKind::Entity && shows_attributes(settings) {
        &element.props.attributes
    } else {
        &[]
    }
}

/// The size an entity needs to show its attributes, while the diagram shows them.
pub fn entity_attributes_size(
    settings: &DiagramSettings,
    element: &El<Conceptual>,
    info: &'static KindInfo<ConceptualKind>,
    measure: &dyn MeasureText,
) -> Option<Size> {
    let attributes = shown_attributes(settings, element);
    if attributes.is_empty() {
        return None;
    }
    let name_size = f64::from(element.props.font_size_of(element.kind));
    let text = hiero_core::entity_attributes::EntityText {
        label: &element.label,
        description: element.description.as_deref(),
        name_size,
        description_size: description_size(name_size),
        attributes,
    };
    Some(hiero_core::entity_attributes::size_for(
        &text,
        info.size(),
        element.width,
        measure,
    ))
}

/// Whether an arrow from `source` to `target` joins two entities, a relationship with a
/// cardinality in place of a head.
pub fn joins_entities(eng: &Engine<Conceptual>, source: &ElementId, target: &ElementId) -> bool {
    let is_entity = |id| {
        eng.element(id)
            .is_some_and(|e| e.kind == ConceptualKind::Entity)
    };
    is_entity(source) && is_entity(target)
}

pub fn figure_of(element: &El<Conceptual>) -> Option<Figure> {
    if element.kind == ConceptualKind::Actor {
        return Some(if element.props.agent {
            Figure::Bot
        } else {
            Figure::Person
        });
    }
    if element.kind == ConceptualKind::File {
        return Some(Figure::File);
    }
    if element.kind.has_component_type() {
        return element.props.component_type.map(|t| match t {
            ComponentType::Database => Figure::Database,
            ComponentType::Storage => Figure::Storage,
        });
    }
    None
}

/// Whether an element is drawn as a cloud.
pub fn is_cloud(element: &El<Conceptual>) -> bool {
    element.kind.can_be_cloud_hosted() && element.props.cloud_hosted
}

/// Such as " via API with transformation Map fields carrying an e-mail labelled Orders".
fn saying(arrow: &ConceptualArrow) -> String {
    let mut out = String::new();
    if let Some(c) = &arrow.connector {
        out.push_str(&format!(" via {c}"));
    }
    if let Some(t) = &arrow.transformation {
        out.push_str(&format!(" with transformation {t}"));
    }
    if !arrow.payload.is_none() {
        out.push_str(&format!(" carrying {}", arrow.payload.spoken()));
    }
    if let Some(l) = &arrow.label {
        out.push_str(&format!(" labelled {l}"));
    }
    out
}

/// Such as "manual bi-directional arrow".
fn arrow_kind(arrow: &ConceptualArrow) -> String {
    format!(
        "{}{}arrow",
        if arrow.is_manual() { "manual " } else { "" },
        if arrow.bidirectional {
            "bi-directional "
        } else {
            ""
        }
    )
}

/// Such as "To CRM via API with transformation Map fields (manual): Orders", for the list of an
/// element's arrows, or "To Order (one to many)" for a relationship between two entities
/// (`entities`).
pub fn arrow_title(arrow: &ConceptualArrow, entities: bool, outgoing: bool, other: &str) -> String {
    let arrow = &arrow.for_ends(entities);
    let mut traits = Vec::new();
    // A relationship between two entities says only its cardinality.
    let relation = arrow.entity_relation.label().to_lowercase();
    if entities {
        traits.push(relation.as_str());
    }
    if arrow.is_manual() {
        traits.push("manual");
    }
    if arrow.bidirectional {
        traits.push("bi-directional");
    }
    let carries = format!("carries {}", arrow.payload.spoken());
    if !arrow.payload.is_none() {
        traits.push(&carries);
    }
    let mut out = format!("{} {other}", if outgoing { "To" } else { "From" });
    if let Some(c) = &arrow.connector {
        out.push_str(&format!(" via {c}"));
    }
    if let Some(t) = &arrow.transformation {
        out.push_str(&format!(" with transformation {t}"));
    }
    if !traits.is_empty() {
        out.push_str(&format!(" ({})", traits.join(", ")));
    }
    if let Some(l) = &arrow.label {
        out.push_str(&format!(": {l}"));
    }
    out
}

impl DiagramType for Conceptual {
    const ID: DiagramTypeId = DiagramTypeId::Conceptual;
    type Kind = ConceptualKind;
    type Props = ConceptualProps;
    type Arrow = ConceptualArrow;
    type Colors = DiagramColors;

    const ARROW_FIELDS: &'static [Field] = &[
        Field {
            key: "mode",
            rule: FieldRule::OneOf {
                values: &["manual"],
                default: Some("automated"),
            },
        },
        Field {
            key: "bidirectional",
            rule: FieldRule::True,
        },
        Field {
            key: "payload",
            rule: FieldRule::OneOf {
                values: &["email", "file"],
                default: Some("none"),
            },
        },
        Field {
            key: "entityRelation",
            rule: FieldRule::OneOf {
                values: &["one-to-many", "many-to-many"],
                default: Some("one-to-one"),
            },
        },
        Field {
            key: "label",
            rule: FieldRule::Text {
                name: "Text",
                max: ARROW_LABEL_MAX,
            },
        },
        Field {
            key: "connector",
            rule: FieldRule::Text {
                name: "Connector",
                max: CONNECTOR_MAX,
            },
        },
        Field {
            key: "transformation",
            rule: FieldRule::Text {
                name: "Transformation",
                max: TRANSFORMATION_MAX,
            },
        },
        Field {
            key: "manualOffset",
            rule: FieldRule::Number,
        },
        ROUTING_FIELD,
        VERTICES_FIELD,
        SOURCE_ANCHOR_FIELD,
        TARGET_ANCHOR_FIELD,
        // Its text has no position of its own, beside the start, so any can be kept.
        Field {
            key: "labelPosition",
            rule: FieldRule::Percent { default: None },
        },
        Field {
            key: "transformationPosition",
            rule: FieldRule::Percent { default: Some(50) },
        },
    ];
    const DESCRIPTION: DescriptionRule = DescriptionRule {
        max: DESCRIPTION_MAX,
        max_lines: None,
    };

    fn file_fields(kind: ConceptualKind) -> &'static [Field] {
        match kind {
            ConceptualKind::Actor => &[
                Field {
                    key: "agent",
                    rule: FieldRule::True,
                },
                Field {
                    key: "group",
                    rule: FieldRule::True,
                },
            ],
            ConceptualKind::Domain => &[DOMAIN_FONT_SIZE_FIELD, NAME_POSITION],
            ConceptualKind::Component => &[
                Field {
                    key: "componentType",
                    rule: FieldRule::OneOf {
                        values: &["database", "storage"],
                        default: Some("default"),
                    },
                },
                FONT_SIZE,
            ],
            ConceptualKind::Application => &[
                Field {
                    key: "cloudHosted",
                    rule: FieldRule::True,
                },
                FONT_SIZE,
            ],
            ConceptualKind::Process | ConceptualKind::Job | ConceptualKind::Entity => &[FONT_SIZE],
            ConceptualKind::File | ConceptualKind::Section => &[],
        }
    }

    const ELEMENT_CHECKED_KEYS: &'static [&'static str] = &["perspectives", "attributes"];

    /// Only an entity has attributes.
    fn element_checked_keys(kind: ConceptualKind) -> &'static [&'static str] {
        if kind == ConceptualKind::Entity {
            Self::ELEMENT_CHECKED_KEYS
        } else {
            &["perspectives"]
        }
    }

    /// Any element can have perspectives, each with a name of its own, and an entity its
    /// attributes, each with a name.
    fn check_file_element(
        kind: ConceptualKind,
        element: &serde_json::Map<String, serde_json::Value>,
        at: &str,
    ) -> Result<(), String> {
        let fields = hiero_core::file_check::Fields::new(at, element);
        hiero_core::perspectives::check_perspectives(&fields, true)?;
        if kind == ConceptualKind::Entity {
            hiero_core::entity_attributes::check_attributes(&fields)?;
        }
        Ok(())
    }

    /// Whether it shows its entities' attributes: `true`, or left out.
    fn check_file_diagram(
        diagram: &serde_json::Map<String, serde_json::Value>,
        _elements: &[serde_json::Value],
    ) -> Result<(), String> {
        match diagram.get(SHOW_ENTITY_ATTRIBUTES) {
            None | Some(serde_json::Value::Bool(true)) => Ok(()),
            Some(_) => Err(format!(
                "The diagram: “{SHOW_ENTITY_ATTRIBUTES}” must be true, or left out when it's \
                 false."
            )),
        }
    }

    /// While the diagram shows them, an entity with attributes grows to fit them, as wide as
    /// its widest row and tall enough for them all.
    fn minimum_size(
        settings: &DiagramSettings,
        element: &El<Self>,
        info: &'static KindInfo<ConceptualKind>,
        measure: &dyn MeasureText,
    ) -> Option<Size> {
        entity_attributes_size(settings, element, info, measure)
    }

    fn normalized_arrow(arrow: ConceptualArrow) -> ConceptualArrow {
        normalized_arrow(arrow)
    }

    fn palette() -> &'static [KindInfo<ConceptualKind>] {
        &PALETTE
    }

    /// In the kinds' own order, as the prototype names them, not the palette's.
    fn kinds() -> Vec<&'static KindInfo<ConceptualKind>> {
        use ConceptualKind as K;
        [
            K::Actor,
            K::Domain,
            K::Application,
            K::Component,
            K::Process,
            K::Job,
            K::Entity,
            K::Section,
            K::File,
        ]
        .into_iter()
        .map(Self::info)
        .collect()
    }

    /// A component drawn as a figure is taller, to fit its name under the figure. A component
    /// box or a process with a description is tall enough for it, as wide as it is.
    fn natural_size(
        element: &El<Self>,
        info: &'static KindInfo<ConceptualKind>,
        measure: &dyn MeasureText,
    ) -> Size {
        match figure_of(element) {
            Some(Figure::Database | Figure::Storage) => FIGURE_SIZE,
            Some(_) => info.size(),
            None => {
                let base = info.size();
                if is_described_box(element) {
                    let width = element.width.unwrap_or(base.width);
                    Size::new(
                        base.width,
                        base.height
                            .max(described_box_height(element, width, measure)),
                    )
                } else {
                    base
                }
            }
        }
    }

    /// A small box (a process, job, or entity) with a description stays tall enough to show it,
    /// as an application does.
    fn resize_limits(eng: &Engine<Self>, element: &Laid<Self>) -> ResizeLimits {
        let mut limits = eng.base_resize_limits(element);
        if let Some(least) =
            entity_attributes_size(eng.settings(), &element.el, element.info, eng.measure())
        {
            limits.min_size.width = limits.min_size.width.max(least.width);
            limits.min_size.height = limits.min_size.height.max(least.height);
        }
        if element.info.min_size.is_some() && is_described_box(&element.el) {
            limits.min_size.height = limits.min_size.height.max(MIN_ELEMENT_SIZE.height);
        }
        limits
    }

    /// A domain's name takes a band along its top, as tall as its font size needs, or along its
    /// bottom, leaving the usual gap above what it holds. A box's header, such as an
    /// application's, grows for a larger name. One with room for a line of description, as an
    /// application's has, is the usual header, just tall enough for its name, while it has no
    /// description.
    fn header_height(
        element: &El<Self>,
        info: &'static KindInfo<ConceptualKind>,
        width: f64,
        measure: &dyn MeasureText,
    ) -> f64 {
        if element.kind.has_name_position() {
            if element.props.name_at_bottom() {
                CONTAINER_PADDING
            } else {
                name_band(element, width, measure)
            }
        } else {
            let blank = element
                .description
                .as_deref()
                .is_none_or(|d| d.trim().is_empty());
            let header = if info.has_description && blank {
                CONTAINER_HEADER
            } else {
                info.header()
            };
            if element.kind.has_font_size() {
                header + larger_header_text(element, info.has_description && !blank)
            } else {
                header
            }
        }
    }

    /// A domain's name along its bottom takes a band below what it holds, past the usual gap.
    fn footer_height(
        element: &El<Self>,
        info: &'static KindInfo<ConceptualKind>,
        width: f64,
        measure: &dyn MeasureText,
    ) -> f64 {
        if element.kind.has_name_position() && element.props.name_at_bottom() {
            name_band(element, width, measure) - CONTAINER_PADDING
        } else {
            info.footer()
        }
    }

    /// A component holds another component only as a database or storage, such as the database
    /// a service keeps its data in.
    fn hold_problem(
        container: &'static KindInfo<ConceptualKind>,
        child: Child<'_, Self>,
    ) -> Option<String> {
        (container.kind == ConceptualKind::Component
            && child.kind() == ConceptualKind::Component
            && !typed_component(child))
        .then(|| "A component can hold another component only as a database or storage.".into())
    }

    /// A component from the Database or Storage entry starts as that type.
    fn created(
        eng: &mut Engine<Self>,
        kind: &'static KindInfo<ConceptualKind>,
        placement: Placement,
    ) -> Created<Self> {
        let mut created = eng.base_created(kind, placement);
        if let (Some(component_type), Some(first)) =
            (entry_component_type(kind), created.added.first_mut())
        {
            first.props.component_type = Some(component_type);
        }
        created
    }

    /// A figure, such as a database, can't hold elements.
    fn holds_elements(element: &El<Self>, info: &'static KindInfo<ConceptualKind>) -> bool {
        !info.can_contain.is_empty() && figure_of(element).is_none()
    }

    /// Such as "Actor (bot)", "Actor (group of people)", "Component (database)", or
    /// "Application (cloud hosted)".
    fn kind_description(_eng: &Engine<Self>, element: &Laid<Self>) -> String {
        let variant = if is_cloud(&element.el) {
            Some("cloud hosted")
        } else if element.el.kind.can_be_group() && element.el.props.group {
            Some(if element.el.props.agent {
                "group of bots"
            } else {
                "group of people"
            })
        } else {
            match figure_of(&element.el) {
                Some(Figure::Bot) => Some("bot"),
                Some(Figure::Database) => Some("database"),
                Some(Figure::Storage) => Some("storage"),
                // A person or a file is what its kind always is.
                Some(Figure::Person | Figure::File) | None => None,
            }
        };
        match variant {
            Some(v) => format!("{} ({v})", element.info.label),
            None => element.info.label.to_owned(),
        }
    }

    /// The element's arrows.
    fn extra_details(eng: &Engine<Self>, element: &Laid<Self>) -> Vec<String> {
        eng.connections()
            .iter()
            .filter_map(|c| {
                let label = |id: &ElementId| eng.label_of(id).unwrap_or_default().to_owned();
                if c.source_id == *element.id() {
                    Some(format!(
                        "{} to {}{}",
                        arrow_kind(&c.props),
                        label(&c.target_id),
                        saying(&c.props)
                    ))
                } else if c.target_id == *element.id() {
                    Some(format!(
                        "{} from {}{}",
                        arrow_kind(&c.props),
                        label(&c.source_id),
                        saying(&c.props)
                    ))
                } else {
                    None
                }
            })
            .collect()
    }

    fn manual_offset(arrow: &ConceptualArrow) -> Option<f64> {
        arrow.manual_offset
    }

    fn arrow_route(arrow: &ConceptualArrow) -> Option<ArrowRoute> {
        Some(ArrowRoute {
            routing: arrow.routing,
            vertices: arrow.vertices.clone(),
            source_anchor: arrow.source_anchor,
            target_anchor: arrow.target_anchor,
        })
    }

    /// A line bent or shaped otherwise is no longer slid along its sides; a straight one with
    /// no corners keeps where it was slid to.
    fn with_arrow_route(arrow: &ConceptualArrow, route: ArrowRoute) -> ConceptualArrow {
        let plain = route == ArrowRoute::default();
        ConceptualArrow {
            routing: route.routing,
            vertices: route.vertices,
            source_anchor: route.source_anchor,
            target_anchor: route.target_anchor,
            manual_offset: arrow.manual_offset.filter(|_| plain),
            ..arrow.clone()
        }
    }

    /// Moved onto another element, it's no longer slid along its sides, nor bent through
    /// corners drawn for its old ends, and keeps only what its new ends allow: a cardinality
    /// between two entities, or a type, direction, payload, connector, and transformation
    /// otherwise.
    fn reconnected_arrow(
        eng: &Engine<Self>,
        arrow: &ConceptualArrow,
        source: &ElementId,
        target: &ElementId,
    ) -> ConceptualArrow {
        ConceptualArrow {
            vertices: Vec::new(),
            manual_offset: None,
            ..arrow.for_ends(joins_entities(eng, source, target))
        }
    }

    /// Only a relationship between two entities has a cardinality.
    fn check_arrow_ends(
        arrow: &serde_json::Map<String, serde_json::Value>,
        ends: Option<(ConceptualKind, ConceptualKind)>,
    ) -> Result<(), String> {
        let entities = ends == Some((ConceptualKind::Entity, ConceptualKind::Entity));
        if arrow.contains_key("entityRelation") && !entities {
            return Err(
                "Only a relationship between two entities can have an entityRelation.".into(),
            );
        }
        Ok(())
    }

    /// Its text, which starts beside the start, and its transformation, on the middle.
    fn movable_labels(arrow: &ConceptualArrow) -> Vec<MovableLabel> {
        let has = |t: &Option<String>| t.as_deref().is_some_and(|t| !t.trim().is_empty());
        let mut labels = Vec::new();
        if has(&arrow.label) {
            labels.push(MovableLabel {
                part: LabelPart::Label,
                name: "Label position",
                noun: "label",
                default: None,
            });
        }
        if has(&arrow.transformation) {
            labels.push(MovableLabel {
                part: LabelPart::Transformation,
                name: "Transformation position",
                noun: "transformation",
                default: Some(50),
            });
        }
        labels
    }

    fn label_position(arrow: &ConceptualArrow, part: LabelPart) -> Option<u8> {
        match part {
            LabelPart::Label => arrow.label_position,
            LabelPart::Transformation => arrow.transformation_position,
        }
    }

    fn with_label_position(
        arrow: &ConceptualArrow,
        part: LabelPart,
        position: Option<u8>,
    ) -> ConceptualArrow {
        let mut arrow = arrow.clone();
        match part {
            LabelPart::Label => arrow.label_position = position,
            LabelPart::Transformation => arrow.transformation_position = position,
        }
        arrow
    }

    /// A kind `source` connects to, but not a domain it's in, nor what a domain holds, as the
    /// arrow would run inside the domain.
    fn can_connect(eng: &Engine<Self>, source: &Laid<Self>, target: &Laid<Self>) -> bool {
        let holds = |outer: &Laid<Self>, inner: &Laid<Self>| {
            outer.el.kind == ConceptualKind::Domain
                && descendant_ids(eng.elements(), outer.id()).contains(inner.id())
        };
        source.id() != target.id()
            && source.info.connects_to.contains(&target.el.kind)
            && !holds(source, target)
            && !holds(target, source)
    }

    /// People act by hand, so a person's arrows start out manual (dashed). A bot's, an actor
    /// marked as an agent, start out automated, as other elements' do.
    fn new_arrow(eng: &Engine<Self>, source: &ElementId, _target: &ElementId) -> ConceptualArrow {
        ConceptualArrow {
            mode: eng
                .element(source)
                .is_some_and(|e| figure_of(e) == Some(Figure::Person))
                .then_some(ArrowMode::Manual),
            ..ConceptualArrow::default()
        }
    }

    /// Such as "Relationship from Customer to Order" for one between two entities, and "Arrow
    /// from Web to API" for the others.
    fn connection_name(eng: &Engine<Self>, connection: &Conn<Self>) -> String {
        let name = eng.arrow_name(&connection.source_id, &connection.target_id);
        if joins_entities(eng, &connection.source_id, &connection.target_id) {
            name.replacen("Arrow", "Relationship", 1)
        } else {
            name
        }
    }

    fn arrow_added(eng: &Engine<Self>, connection: &Conn<Self>) -> String {
        let name = eng.arrow_name(&connection.source_id, &connection.target_id);
        if connection.props.is_manual() {
            format!("{name} added, as manual.")
        } else {
            format!("{name} added.")
        }
    }

    /// Announces a change of bot, cloud, or component type. A component that becomes a
    /// database or storage is drawn as a figure, which can't hold elements, so what it held is
    /// put on the canvas.
    fn apply_element(
        eng: &mut Engine<Self>,
        id: &ElementId,
        mut with: El<Self>,
        parent_id: Option<ElementId>,
    ) {
        let Some(selected) = eng.laid(id).cloned() else {
            return;
        };
        let kind = selected.el.kind;
        // A figure keeps any description, unseen.
        if !selected.info.has_description || figure_of(&selected.el).is_some() {
            with.description.clone_from(&selected.el.description);
        }
        // A component box or process given a description grows, if it was sized too short for
        // it.
        if is_described_box(&with)
            && !has_text(&selected.el.description)
            && let Some(height) = with.height
        {
            let width = with.width.unwrap_or(selected.rect.width);
            let needed = described_box_height(&with, width, eng.measure());
            if height < needed {
                with.height = Some(needed);
            }
        }
        if !kind.can_be_agent() {
            with.props.agent = false;
        }
        if !kind.can_be_group() {
            with.props.group = false;
        }
        if !kind.can_be_cloud_hosted() {
            with.props.cloud_hosted = false;
        }
        if !kind.has_component_type() {
            with.props.component_type = None;
        }
        if !kind.has_name_position() {
            with.props.name_position = None;
        }
        // The kind's own size is the default, so it isn't stored.
        with.props.font_size = with
            .props
            .font_size
            .filter(|s| kind.has_font_size() && *s != kind.default_font_size());
        let label = with.label.clone();
        let mut announcement = None;
        if kind.can_be_agent() && with.props.agent != selected.el.props.agent {
            announcement = Some(if with.props.agent {
                format!("{label} marked as a bot.")
            } else {
                format!("{label} no longer marked as a bot.")
            });
        }
        if kind.can_be_group() && with.props.group != selected.el.props.group {
            announcement = Some(if with.props.group {
                format!("{label} marked as a group.")
            } else {
                format!("{label} no longer marked as a group.")
            });
        }
        if kind.can_be_cloud_hosted() && with.props.cloud_hosted != selected.el.props.cloud_hosted {
            announcement = Some(if with.props.cloud_hosted {
                format!("{label} marked as cloud hosted.")
            } else {
                format!("{label} no longer marked as cloud hosted.")
            });
        }
        if kind.has_name_position() && with.props.name_position != selected.el.props.name_position {
            let at = if with.props.name_at_bottom() {
                "bottom"
            } else {
                "top"
            };
            announcement = Some(format!("{label}'s name moved to the {at}."));
        }
        if kind.has_font_size() && with.props.font_size != selected.el.props.font_size {
            announcement = Some(format!(
                "{label}'s name set to {} pixels.",
                with.props.font_size_of(kind)
            ));
        }
        // A component inside another holds its place only as a database or storage, so one
        // that's neither now is put on the canvas.
        let mut parent_id = parent_id;
        if kind.has_component_type()
            && with.props.component_type.is_none()
            && parent_id
                .as_ref()
                .and_then(|p| eng.element(p))
                .is_some_and(|p| p.kind == ConceptualKind::Component)
        {
            parent_id = None;
        }
        if kind.has_component_type() {
            if with.props.component_type.is_some() && selected.child_count > 0 {
                let elements = eng
                    .elements()
                    .iter()
                    .cloned()
                    .map(|e| {
                        if e.parent_id.as_ref() == Some(id) {
                            e.with_parent(None)
                        } else {
                            e
                        }
                    })
                    .collect();
                eng.set_elements(elements);
            }
            if with.props.component_type != selected.el.props.component_type {
                let type_label = with
                    .props
                    .component_type
                    .map_or("Default", ComponentType::label);
                announcement = Some(format!("{label} set to {}.", type_label.to_lowercase()));
            }
        }
        if let Some(text) = announcement {
            eng.announcement = text;
        }
        eng.apply_changes(id, with, parent_id);
    }

    fn validate_element(element: &El<Self>) -> Result<(), String> {
        validate_label(&element.label)?;
        validate_length(
            "Description",
            element.description.as_deref().unwrap_or_default(),
            DESCRIPTION_MAX,
        )?;
        validate_font_size(element.props.font_size_of(element.kind))?;
        let attributes = &element.props.attributes;
        if element.kind != ConceptualKind::Entity && !attributes.is_empty() {
            return Err("Only an entity has attributes.".into());
        }
        if attributes.iter().any(|a| a.name.trim().is_empty()) {
            return Err("Enter a name for every attribute.".into());
        }
        hiero_core::entity_attributes::problem(attributes).map_or(Ok(()), Err)
    }

    /// An entity showing its attributes says how many.
    fn hidden_details(eng: &Engine<Self>, element: &Laid<Self>) -> String {
        let base = eng.base_hidden_details(element);
        match shown_attributes(eng.settings(), &element.el).len() {
            0 => base,
            1 => format!("{base}, 1 attribute"),
            n => format!("{base}, {n} attributes"),
        }
    }

    fn validate_arrow(arrow: &ConceptualArrow) -> Result<(), String> {
        validate_length(
            "Text",
            arrow.label.as_deref().unwrap_or_default(),
            ARROW_LABEL_MAX,
        )?;
        validate_length(
            "Connector",
            arrow.connector.as_deref().unwrap_or_default(),
            CONNECTOR_MAX,
        )?;
        validate_length(
            "Transformation",
            arrow.transformation.as_deref().unwrap_or_default(),
            TRANSFORMATION_MAX,
        )
    }
}

/// An arrow's properties with blank text cleared and the rest trimmed, as stored.
pub fn normalized_arrow(arrow: ConceptualArrow) -> ConceptualArrow {
    let clean = |s: Option<String>| s.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty());
    ConceptualArrow {
        mode: arrow.mode.filter(|m| *m == ArrowMode::Manual),
        label: clean(arrow.label),
        connector: clean(arrow.connector),
        transformation: clean(arrow.transformation),
        label_position: arrow.label_position.map(|p| p.min(100)),
        // The middle is left out.
        transformation_position: arrow
            .transformation_position
            .map(|p| p.min(100))
            .filter(|p| *p != 50),
        ..arrow
    }
}

#[cfg(test)]
mod tests;
