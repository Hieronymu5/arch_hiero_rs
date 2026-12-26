//! Exporting a flowchart diagram to draw.io.

use hiero_core::drawn_arrow::DrawnArrow;
use hiero_core::engine::Engine;
use hiero_core::export::drawio::{Heading, engine_to_drawio};

use crate::model::Flowchart;
use crate::scene::{colors, drawn_arrows, looks};

/// The diagram as a draw.io file, with `heading` above it.
pub fn to_drawio(eng: &Engine<Flowchart>, title: &str, heading: Option<&Heading>) -> String {
    let elements = looks(eng.layout());
    let arrows = drawn_arrows(eng, eng.layout())
        .into_iter()
        .map(DrawnArrow::exported);
    engine_to_drawio(eng, (title, heading), &elements, arrows, &colors(), None)
}
