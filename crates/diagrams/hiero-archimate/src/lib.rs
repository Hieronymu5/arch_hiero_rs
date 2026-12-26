//! ArchiMate 4 diagrams: an enterprise architecture in the notation's seven domains, its
//! elements nested to show what's part of what, and joined by its eleven kinds of
//! relationship. See `docs/diagrams/archimate.md`.

pub mod drawio;
pub mod model;
pub mod rules;
pub mod scene;
#[cfg(feature = "ui")]
pub mod ui;

pub use model::{Archimate, ArchimateArrow, ArchimateKind, ArchimateProps, Relation};

/// The editor's instructions, shown above the canvas: the main ways to add, move, edit,
/// connect, select, and scroll, one per line.
pub const HELP: &str = concat!(
    "• Drag an element onto the canvas, or select it to add it. The palette lists ArchiMate 4's elements by domain, each in its domain's colour.\n",
    "• Or press an element's number or letter, shown beside it in the palette, to add it where the pointer is.\n",
    "• Drop an element inside another to show it's part of it, such as system software in a node: the outer one grows to hold it and its name moves to its top. A grouping or a location holds anything.\n",
    "• Drag an element, or use the arrow keys, to move it. Resize it with its handles.\n",
    "• Double-click an element's name, or press F2, to type it in place. Double-click a relationship's text to change it too. Press Enter to edit an element's name, and Delete to remove it. Hold Shift, Ctrl, or Cmd as you click, or press Shift+Space on each, to select several and move or remove them together.\n",
    "• Drag from the round handle on the selected element, or use Add relationship in its properties, to draw a relationship. It starts as the one ArchiMate most often means between the two, such as serving from a node to an application component; select it to choose another of the eleven.\n",
    "• Cut, copy, and paste elements with Cmd or Ctrl and X, C, and V, with the relationships between them.\n",
    "• Drag an empty part of the canvas to draw a box around elements and select them, holding Shift, Ctrl, or Cmd to add them to the selection.\n",
    "• Drag with the right or middle mouse button, or scroll (with Shift to scroll sideways), to move around. Scroll with Cmd or Ctrl held, pinch on a trackpad, press Cmd or Ctrl and + or -, or use Zoom out and Zoom in above it to zoom. Turn off Grid beside the zoom to hide the grid's dots; elements still line up with it."
);
