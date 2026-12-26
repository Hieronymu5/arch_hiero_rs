//! Exporting a conceptual diagram to draw.io.

use hiero_core::engine::Engine;
use hiero_core::export::drawio::{DrawioArrow, Heading, Stamp, diagram_to_drawio};
use hiero_core::look::LookElement;

use crate::model::Conceptual;
use crate::scene::{drawn_arrows, legend, look_of};

/// The diagram as a draw.io file, with `heading` above it and, given a `stamp`, a legend to
/// the right of the drawing, lined up with its bottom.
pub fn to_drawio(
    eng: &Engine<Conceptual>,
    title: &str,
    heading: Option<&Heading>,
    stamp: Option<Stamp>,
) -> String {
    let legend = stamp.map(|s| legend(eng.colors(), s));
    let elements: Vec<LookElement> = eng.layout().iter().map(|e| look_of(eng, e)).collect();
    let arrows: Vec<DrawioArrow> = drawn_arrows(eng, eng.layout(), None)
        .into_iter()
        .map(|a| DrawioArrow {
            id: a.id,
            source_id: a.source_id,
            target_id: a.target_id,
            label_lines: a
                .look
                .label
                .as_deref()
                .map(|l| hiero_core::look::arrow_label_lines(l, eng.measure()))
                .unwrap_or_default(),
            look: a.look,
        })
        .collect();
    diagram_to_drawio(
        title,
        &elements,
        &arrows,
        heading,
        legend.as_ref(),
        eng.colors(),
        eng.line_weight(),
    )
}
