//! Exporting an ArchiMate 4 diagram to draw.io.

use hiero_core::engine::Engine;
use hiero_core::export::drawio::{DrawioArrow, Heading, diagram_to_drawio};

use crate::model::Archimate;
use crate::scene::{colors, drawn_arrows, looks};

/// The diagram as a draw.io file, in draw.io's own ArchiMate 3 shapes.
pub fn to_drawio(eng: &Engine<Archimate>, title: &str, heading: Option<&Heading>) -> String {
    let elements = looks(eng, eng.layout());
    let arrows: Vec<DrawioArrow> = drawn_arrows(eng, eng.layout())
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
        None,
        &colors(),
        eng.line_weight(),
    )
}
