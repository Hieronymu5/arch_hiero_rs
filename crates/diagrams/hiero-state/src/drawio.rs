//! Exporting the diagram to draw.io.

use hiero_core::drawn_arrow::DrawnArrow;
use hiero_core::engine::Engine;
use hiero_core::export::drawio::{Heading, engine_to_drawio};

use crate::model::State;
use crate::scene::{colors, drawn_arrows, look_of};

/// The diagram as a draw.io file, with `heading` above it.
pub fn to_drawio(eng: &Engine<State>, title: &str, heading: Option<&Heading>) -> String {
    let elements: Vec<_> = eng.layout().iter().map(look_of).collect();
    let arrows = drawn_arrows(eng, eng.layout())
        .into_iter()
        .map(DrawnArrow::exported);
    engine_to_drawio(eng, (title, heading), &elements, arrows, &colors(), None)
}
