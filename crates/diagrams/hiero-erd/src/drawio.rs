//! Exporting an entity relationship diagram to draw.io.

use hiero_core::arrow_path::Routing;
use hiero_core::engine::Engine;
use hiero_core::export::drawio::{Heading, engine_to_drawio};

use crate::model::Erd;
use crate::scene::{colors, drawn_arrows, look_of};

/// The diagram as a draw.io file, its tables as draw.io's own.
pub fn to_drawio(eng: &Engine<Erd>, title: &str, heading: Option<&Heading>) -> String {
    let elements: Vec<_> = eng.layout().iter().map(look_of).collect();
    let arrows = drawn_arrows(eng, eng.layout())
        .into_iter()
        .map(|mut a| {
            // A curve round a table's corner needs it as a waypoint, or draw.io draws it its own way.
            if let (Some(corner), Some(line)) = (a.corner, &mut a.look.geometry)
                && line.routing == Routing::Curved
            {
                line.vertices = vec![corner];
            }
            a
        })
        .map(|a| (a.id, (a.source_id, a.target_id), a.look));
    engine_to_drawio(eng, (title, heading), &elements, arrows, &colors(), None)
}
