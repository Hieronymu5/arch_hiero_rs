//! The conceptual diagram's rules: what can hold and connect to what, how big elements are, and
//! what screen readers hear about them. What each is drawn as is in `figure`.

use hiero_core::arrow_path::ArrowRoute;
use hiero_core::engine::{
    Child, Conn, Created, DiagramSettings, DiagramType, El, Engine, LabelPart, Laid, MovableLabel,
    Placement, ResizeLimits, descendant_ids, validate_label, validate_length,
};
use hiero_core::figures::component::FIGURE_SIZE;
use hiero_core::file_check::{DescriptionRule, Field, FieldRule};
use hiero_core::geometry::Size;
use hiero_core::layout::{CONTAINER_HEADER, CONTAINER_PADDING, MIN_ELEMENT_SIZE};
use hiero_core::look::DiagramColors;
use hiero_core::model::{DiagramTypeId, ElementId, KindInfo};
use hiero_core::name_size::validate_font_size;
use hiero_core::text::MeasureText;

use crate::model::{
    ARROW_LABEL_MAX, ArrowMode, CONNECTOR_MAX, ComponentType, Conceptual, ConceptualArrow,
    ConceptualKind, ConceptualProps, DATABASE_ENTRY, DESCRIPTION_MAX, DOMAIN_FONT_SIZE,
    NAME_FONT_SIZE, PALETTE, STORAGE_ENTRY, TRANSFORMATION_MAX,
};

mod figure;

pub use figure::{
    Figure, described_box_height, entity_attributes_size, figure_of, is_cloud, larger_header_text,
    name_band, shown_attributes, shows_attributes,
};
use figure::{has_text, is_described_box};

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

/// Whether an arrow from `source` to `target` joins two entities, a relationship with a
/// cardinality in place of a head.
pub fn joins_entities(eng: &Engine<Conceptual>, source: &ElementId, target: &ElementId) -> bool {
    let is_entity = |id| {
        eng.element(id)
            .is_some_and(|e| e.kind == ConceptualKind::Entity)
    };
    is_entity(source) && is_entity(target)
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
    const PROPS_DOC: &'static str = crate::model::PROPS_DOC;
    const ID: DiagramTypeId = DiagramTypeId::Conceptual;
    type Kind = ConceptualKind;
    type Props = ConceptualProps;
    type Arrow = ConceptualArrow;
    type Colors = DiagramColors;

    const ARROW_FIELDS: &'static [Field] = &[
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
    const DESCRIPTION: DescriptionRule = DescriptionRule {
        max: DESCRIPTION_MAX,
        max_lines: None,
    };

    fn file_fields(kind: ConceptualKind) -> &'static [Field] {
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
            hiero_core::entity_attributes::check_attributes(&fields, false)?;
        }
        Ok(())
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

    const HAS_ARROW_ROUTING: bool = true;
    const HAS_PERSPECTIVES: bool = true;

    fn element_perspectives(props: &ConceptualProps) -> &[hiero_core::perspectives::Perspective] {
        &props.perspectives
    }

    fn fades_without_perspective(kind: ConceptualKind) -> bool {
        !matches!(kind, ConceptualKind::Domain | ConceptualKind::Section)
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
