//! Conceptual diagrams: the business view of a system landscape. Actors, domains, the
//! applications in them, the components and data inside those, and the arrows between them.
//! See `docs/diagrams/conceptual.md`.

pub mod arrows;
pub mod drawio;
pub mod model;
pub mod rules;
pub mod scene;
#[cfg(feature = "ui")]
pub mod ui;

pub use model::{Conceptual, ConceptualArrow, ConceptualKind, ConceptualProps};

/// The editor's instructions, shown above the canvas: the main ways to add, move, edit,
/// connect, select, and scroll, one per line.
pub const HELP: &str = concat!(
    "• Drag an element onto the canvas, or select it to add it. Drop applications into domains, and components, processes, entities, and files into applications.\n",
    "• Or press an element's number or letter, shown beside it in the palette, to add it where the pointer is.\n",
    "• Drag an element, or use the arrow keys, to move it. Resize domains, applications, processes, jobs, entities, and sections with their handles.\n",
    "• Double-click an element's name or description, or press F2, to type it in place. Double-click an arrow's text, connector, or transformation to change it too, pressing Shift+Enter in its text to start a new line. Press Enter to edit an element's properties and Delete to remove it. Hold Shift, Ctrl, or Cmd as you click, or press Shift+Space on each, to select several and move or remove them together.\n",
    "• Drag from the round handle on the selected element, or use Add arrow in its properties, to draw an arrow. Select an arrow to give it text, a connector, or a transformation.\n",
    "• Cut, copy, and paste elements with Cmd or Ctrl and X, C, and V, with what they hold and the arrows between them. They paste into the selected element when it can hold them, or else beside where they were copied from.\n",
    "• Drag an empty part of the canvas to draw a box around elements and select them, holding Shift, Ctrl, or Cmd to add them to the selection.\n",
    "• Drag with the right or middle mouse button, or scroll (with Shift to scroll sideways), to move around. Scroll with Cmd or Ctrl held, pinch on a trackpad, press Cmd or Ctrl and + or -, or use Zoom out and Zoom in above it to zoom. Turn off Grid beside the zoom to hide the grid's dots; elements still line up with it."
);
