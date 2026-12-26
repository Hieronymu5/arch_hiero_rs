//! How big each element is: its own size, how small it can get, and the bands its name takes.

use hiero_core::engine::{El, Engine, Laid, ResizeLimits};
use hiero_core::figures::component::FIGURE_SIZE;
use hiero_core::geometry::Size;
use hiero_core::layout::{CONTAINER_HEADER, CONTAINER_PADDING, MIN_ELEMENT_SIZE};
use hiero_core::model::KindInfo;
use hiero_core::text::MeasureText;

use super::figure::{
    Figure, described_box_height, entity_attributes_size, figure_of, is_described_box,
    larger_header_text, name_band,
};
use crate::model::{Conceptual, ConceptualKind};

/// A component drawn as a figure is taller, to fit its name under the figure. A component
/// box or a process with a description is tall enough for it, as wide as it is.
pub(super) fn natural_size(
    element: &El<Conceptual>,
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
pub(super) fn resize_limits(eng: &Engine<Conceptual>, element: &Laid<Conceptual>) -> ResizeLimits {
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
pub(super) fn header_height(
    element: &El<Conceptual>,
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
pub(super) fn footer_height(
    element: &El<Conceptual>,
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
