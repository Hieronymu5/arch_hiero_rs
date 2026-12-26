//! Exporting an ArchiMate 4 diagram to draw.io.

use hiero_core::drawn_arrow::DrawnArrow;
use hiero_core::engine::Engine;
use hiero_core::export::drawio::{Heading, engine_to_drawio};

use crate::model::Archimate;
use crate::scene::{colors, drawn_arrows, looks};

/// The diagram as a draw.io file, in draw.io's own ArchiMate 3 shapes.
pub fn to_drawio(eng: &Engine<Archimate>, title: &str, heading: Option<&Heading>) -> String {
    let elements = looks(eng, eng.layout());
    let arrows = drawn_arrows(eng, eng.layout())
        .into_iter()
        .map(DrawnArrow::exported);
    engine_to_drawio(eng, (title, heading), &elements, arrows, &colors(), None)
}
