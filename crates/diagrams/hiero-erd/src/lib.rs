//! Entity relationship diagrams: a database's tables and views, each listing its attributes
//! with their types and keys, joined by relationships with a crow's foot at each end. See
//! `docs/diagrams/erd.md`.

pub mod drawio;
pub mod model;
pub mod rules;
pub mod scene;
#[cfg(feature = "ui")]
pub mod ui;

pub use model::{Erd, ErdKind, ErdProps, Relationship};

/// The editor's instructions, shown above the canvas: the main ways to add, move, edit,
/// connect, select, and scroll, one per line.
pub const HELP: &str = concat!(
    "• Drag a table or view onto the canvas, or select it to add it. Or press its number, shown beside it in the palette, to add it where the pointer is.\n",
    "• Select a table to list its attributes in its properties, with their types and which are primary (PK) and foreign keys (FK). A name with “?” is optional.\n",
    "• Drag from the round handle on the side of the selected table onto another to draw a relationship. Select a relationship to choose how many rows it joins at each end, or to change its route.\n",
    "• To relate a table to itself, use Add relationship in its properties.\n",
    "• Drag a table, or use the arrow keys, to move it. Drag the handles on its corners to make it wider: its height follows its attributes.\n",
    "• Double-click a table's name, or press F2, to type it in place. Double-click a relationship to type its text. Press Enter to edit a table's name, and Delete to remove it. Hold Shift, Ctrl, or Cmd as you click, or press Shift+Space on each, to select several and move or remove them together.\n",
    "• Cut, copy, and paste tables with Cmd or Ctrl and X, C, and V, with the relationships between them.\n",
    "• Drag an empty part of the canvas to draw a box around tables and select them, holding Shift, Ctrl, or Cmd to add them to the selection.\n",
    "• Drag with the right or middle mouse button, or scroll (with Shift to scroll sideways), to move around. Scroll with Cmd or Ctrl held, pinch on a trackpad, press Cmd or Ctrl and + or -, or use Zoom out and Zoom in above it to zoom. Turn off Grid beside the zoom to hide the grid's dots; elements still line up with it."
);
