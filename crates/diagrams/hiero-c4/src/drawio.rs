//! Exporting a C4 diagram to draw.io.

use hiero_core::engine::Engine;
use hiero_core::export::drawio::{DrawioArrow, Heading, diagram_to_drawio};
use hiero_core::look::LookElement;

use crate::model::C4;
use crate::scene::{colors, drawn_arrows, is_compact, look_of};

/// The diagram as a draw.io file, with `heading` above it.
pub fn to_drawio(eng: &Engine<C4>, title: &str, heading: Option<&Heading>) -> String {
    let compact = is_compact(eng);
    let elements: Vec<LookElement> = eng.layout().iter().map(|e| look_of(e, compact)).collect();
    let arrows: Vec<DrawioArrow> = drawn_arrows(eng, eng.layout())
        .into_iter()
        .map(|a| DrawioArrow {
            id: a.id,
            source_id: a.source_id,
            target_id: a.target_id,
            label_lines: Vec::new(),
            look: a.look,
        })
        .collect();
    diagram_to_drawio(
        title,
        &elements,
        &arrows,
        heading,
        None,
        &colors(),
        eng.line_weight(),
    )
}
