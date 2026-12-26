//! The conceptual diagram's rules: what can hold and connect to what, and how arrows start, bend,
//! and carry their labels. What files hold is in `fields`, how big elements are in `sizes`, what's
//! drawn as a figure in `figure`, applying and checking an edit in `edits`, and what screen
//! readers hear in `spoken`.

use hiero_core::arrow_path::ArrowRoute;
use hiero_core::engine::{
    Child, Conn, Created, DiagramSettings, DiagramType, El, Engine, LabelPart, Laid, MovableLabel,
    Placement, ResizeLimits, descendant_ids,
};
use hiero_core::file_check::{DescriptionRule, Field};
use hiero_core::geometry::Size;
use hiero_core::look::DiagramColors;
use hiero_core::model::{DiagramTypeId, ElementId, KindInfo};
use hiero_core::text::MeasureText;

use crate::model::{
    ArrowMode, ComponentType, Conceptual, ConceptualArrow, ConceptualKind, ConceptualProps,
    DATABASE_ENTRY, DESCRIPTION_MAX, PALETTE, STORAGE_ENTRY,
};

mod edits;
mod fields;
mod figure;
mod sizes;
mod spoken;

pub use edits::normalized_arrow;
use edits::{apply_element, validate_arrow, validate_element};
use fields::{ARROW_FIELDS, file_fields};
pub use figure::{
    Figure, described_box_height, entity_attributes_size, figure_of, is_cloud, larger_header_text,
    name_band, shown_attributes, shows_attributes,
};
use sizes::{footer_height, header_height, natural_size, resize_limits};
pub use spoken::arrow_title;
use spoken::{arrow_added, connection_name, extra_details, hidden_details, kind_description};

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

/// Whether an arrow from `source` to `target` joins two entities, a relationship with a
/// cardinality in place of a head.
pub fn joins_entities(eng: &Engine<Conceptual>, source: &ElementId, target: &ElementId) -> bool {
    let is_entity = |id| {
        eng.element(id)
            .is_some_and(|e| e.kind == ConceptualKind::Entity)
    };
    is_entity(source) && is_entity(target)
}

impl DiagramType for Conceptual {
    const PROPS_DOC: &'static str = crate::model::PROPS_DOC;
    const ID: DiagramTypeId = DiagramTypeId::Conceptual;
    type Kind = ConceptualKind;
    type Props = ConceptualProps;
    type Arrow = ConceptualArrow;
    type Colors = DiagramColors;

    const ARROW_FIELDS: &'static [Field] = ARROW_FIELDS;
    const DESCRIPTION: DescriptionRule = DescriptionRule {
        max: DESCRIPTION_MAX,
        max_lines: None,
    };

    fn file_fields(kind: ConceptualKind) -> &'static [Field] {
        file_fields(kind)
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

    fn natural_size(
        element: &El<Self>,
        info: &'static KindInfo<ConceptualKind>,
        measure: &dyn MeasureText,
    ) -> Size {
        natural_size(element, info, measure)
    }

    fn resize_limits(eng: &Engine<Self>, element: &Laid<Self>) -> ResizeLimits {
        resize_limits(eng, element)
    }

    fn header_height(
        element: &El<Self>,
        info: &'static KindInfo<ConceptualKind>,
        width: f64,
        measure: &dyn MeasureText,
    ) -> f64 {
        header_height(element, info, width, measure)
    }

    fn footer_height(
        element: &El<Self>,
        info: &'static KindInfo<ConceptualKind>,
        width: f64,
        measure: &dyn MeasureText,
    ) -> f64 {
        footer_height(element, info, width, measure)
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

    fn kind_description(_eng: &Engine<Self>, element: &Laid<Self>) -> String {
        kind_description(element)
    }

    fn extra_details(eng: &Engine<Self>, element: &Laid<Self>) -> Vec<String> {
        extra_details(eng, element)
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

    fn connection_name(eng: &Engine<Self>, connection: &Conn<Self>) -> String {
        connection_name(eng, connection)
    }

    fn arrow_added(eng: &Engine<Self>, connection: &Conn<Self>) -> String {
        arrow_added(eng, connection)
    }

    fn apply_element(
        eng: &mut Engine<Self>,
        id: &ElementId,
        with: El<Self>,
        parent_id: Option<ElementId>,
    ) {
        apply_element(eng, id, with, parent_id);
    }

    fn validate_element(element: &El<Self>) -> Result<(), String> {
        validate_element(element)
    }

    fn hidden_details(eng: &Engine<Self>, element: &Laid<Self>) -> String {
        hidden_details(eng, element)
    }

    fn validate_arrow(arrow: &ConceptualArrow) -> Result<(), String> {
        validate_arrow(arrow)
    }
}

#[cfg(test)]
mod tests;
