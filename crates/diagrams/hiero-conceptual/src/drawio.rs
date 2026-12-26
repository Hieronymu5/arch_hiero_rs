//! Exporting a conceptual diagram to draw.io.

use hiero_core::engine::Engine;
use hiero_core::export::drawio::{Heading, Stamp, engine_to_drawio};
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
    let arrows = drawn_arrows(eng, eng.layout(), None)
        .into_iter()
        .map(|a| (a.id, (a.source_id, a.target_id), a.look));
    engine_to_drawio(
        eng,
        (title, heading),
        &elements,
        arrows,
        eng.colors(),
        legend.as_ref(),
    )
}
