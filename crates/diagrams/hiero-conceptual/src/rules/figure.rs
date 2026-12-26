//! Which figure an element is drawn as, and the room its name, text, and attributes take.

use hiero_core::engine::{DiagramSettings, El};
use hiero_core::entity_attributes::SHOW_ENTITY_ATTRIBUTES;
use hiero_core::geometry::{GRID, Size};
use hiero_core::layout::CONTAINER_HEADER;
use hiero_core::look::{
    DESCRIPTION_GAP, box_text_height, container_description, description_style,
};
use hiero_core::model::KindInfo;
use hiero_core::name_size::{description_size, header_for, on_grid};
use hiero_core::text::MeasureText;

use crate::model::{ComponentType, Conceptual, ConceptualKind, NAME_FONT_SIZE};

/// A figure drawn above an element's name instead of a box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Figure {
    Person,
    Bot,
    Database,
    Storage,
    File,
}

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
pub(super) fn has_text(text: &Option<String>) -> bool {
    text.as_deref().is_some_and(|t| !t.trim().is_empty())
}

/// Whether `element` is a component box, process, job, or entity with a description, drawn
/// under its name, so it's as tall as they need.
pub(super) fn is_described_box(element: &El<Conceptual>) -> bool {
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
