//! Exporting a physical diagram to draw.io.

use hiero_core::engine::Engine;
use hiero_core::export::drawio::{Heading, engine_to_drawio};
use hiero_core::look::LookElement;

use crate::model::Physical;
use crate::scene::{base_colors, drawn_arrows, edge_firewalls, look_of};

/// The diagram as a draw.io file, with `heading` above it.
pub fn to_drawio(eng: &Engine<Physical>, title: &str, heading: Option<&Heading>) -> String {
    let mut elements: Vec<LookElement> = eng.layout().iter().map(|e| look_of(eng, e)).collect();
    let drawn = drawn_arrows(eng, eng.layout());
    elements.extend(edge_firewalls(eng, eng.layout(), &drawn));
    let arrows = drawn
        .into_iter()
        .map(|a| (a.id, (a.source_id, a.target_id), a.look));
    engine_to_drawio(
        eng,
        (title, heading),
        &elements,
        arrows,
        &base_colors(eng),
        None,
    )
}
