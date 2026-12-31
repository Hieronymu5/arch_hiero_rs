//! Deployed component diagrams: how a system is deployed. Horizontal layers, each holding its
//! components side by side, with how each is reached and secured, a bulleted description, its
//! tech stack, and its instance count. See `docs/diagrams/deployed-component.md`.

pub mod drawio;
pub mod layout;
pub mod model;
pub mod rules;
pub mod scene;
pub mod tech_stack;
mod tech_stack_data;
mod tech_stack_types;
#[cfg(feature = "ui")]
pub mod ui;

pub use model::{Dependency, DeployedComponent, DeployedKind, DeployedProps};

/// The editor's instructions, shown above the canvas: the main ways to add, move, edit,
/// connect, select, and scroll, one per line.
pub const HELP: &str = concat!(
    "• Drag a layer or component onto the canvas, or select it to add it after the selected component.\n",
    "• Or press an element's number or letter, shown beside it in the palette, to add it where the pointer is.\n",
    "• Drag a layer, or use the up and down arrow keys, to move it up or down.\n",
    "• Drag a component to move it, or use the arrow keys: left and right swap it with its neighbour, up and down move it to another layer.\n",
    "• Double-click an element's name or description, or press F2, to type it in place. Press Enter to edit an element's properties and Delete to remove it. Hold Shift, Ctrl, or Cmd as you click, or press Shift+Space on each, to select several and move or remove them together.\n",
    "• Cut, copy, and paste layers and components with Cmd or Ctrl and X, C, and V; a layer brings its components. They paste after where they were copied from, or into the selected layer.\n",
    "• Drag an empty part of the canvas to draw a box around elements and select them, holding Shift, Ctrl, or Cmd to add them to the selection.\n",
    "• Drag with the right or middle mouse button, or scroll (with Shift to scroll sideways), to move around. Scroll with Cmd or Ctrl held, pinch on a trackpad, press Cmd or Ctrl and + or -, or use Zoom out and Zoom in above it to zoom. Turn off Grid beside the zoom to hide the grid's dots; elements still line up with it."
);
