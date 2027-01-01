//! State diagrams: the states a thing can be in, and the actions that take it from one to
//! another, with starts, ends, forks, joins, and groups. See `docs/diagrams/state.md`.

pub mod drawio;
pub mod model;
pub mod rules;
pub mod scene;
#[cfg(feature = "ui")]
pub mod ui;

pub use model::{Color, State, StateArrow, StateKind, StateProps};

/// The editor's instructions, shown above the canvas: the main ways to add, move, edit,
/// connect, select, and scroll, one per line.
pub const HELP: &str = concat!(
    "• Drag a state, a start, an end, a fork, a join, or a group onto the canvas, or select one to add it. Or press its number, shown beside it in the palette, to add it where the pointer is.\n",
    "• Drag from the round handle on the selected element, or use Add transition in its properties, to draw a transition to another, or from a state to itself. Double-click a transition to type its action.\n",
    "• A fork takes one transition in and several out; a join takes several in and one out. Turn either upright in its properties.\n",
    "• Lay a group over the states that belong together: they show through it, and it moves on its own.\n",
    "• Drag an element, or use the arrow keys, to move it. Resize it with its handles.\n",
    "• Double-click a state's name or description, or press F2, to type it in place. Press Enter to edit its properties, such as its color (blue, green, red, yellow, or grey) and font size, and Delete to remove it.\n",
    "• Hold Shift, Ctrl, or Cmd as you click, or drag an empty part of the canvas to draw a box around elements, to select several and move or remove them together.\n",
    "• Drag with the right or middle mouse button, or scroll (with Shift to scroll sideways), to move around. Scroll with Cmd or Ctrl held, or pinch on a trackpad, to zoom.",
);

#[cfg(test)]
mod tests;
