//! C4 model diagrams (<https://c4model.com>): one type for its context, container, component,
//! landscape, deployment, and dynamic diagrams, whose sub type names the level. Diagrams offer
//! a person, a system, a container (whose type, such as a website, a service, a queue, or a
//! database, sets its shape), a component, an element of a kind of its own, and boundaries;
//! deployment diagrams deployment and infrastructure nodes. Elements and relationships can
//! carry what Structurizr has about them. See `docs/diagrams/c4.md`.

pub mod drawio;
pub mod file_rules;
pub mod model;
pub mod rules;
pub mod scene;
#[cfg(feature = "ui")]
pub mod structurizr_ui;
#[cfg(feature = "ui")]
pub mod ui;

pub use model::{BoundaryType, C4, C4Arrow, C4Kind, C4Props, Color, ContainerType};

/// The editor's instructions, shown above the canvas: the main ways to add, move, edit,
/// connect, select, and scroll, one per line.
pub const HELP: &str = concat!(
    "• Drag an element onto the canvas, or select it to add it: Container, or one of the kinds of container under it. Change a container's kind with its Container type, and a boundary's with its Boundary type, in its properties; drop elements into a boundary. Choose the diagram's level, context, container, component, landscape, deployment, or dynamic, in Settings, where Appearance has Compact and Structurizr how it's exported as a Structurizr view. Add diagram on a system or a container starts a more detailed diagram with a boundary round it.\n",
    "• Or press an element's number or letter, shown beside it in the palette, to add it where the pointer is.\n",
    "• Drag an element, or use the arrow keys, to move it. Resize elements and boundaries with their handles. Auto Arrange places them all again, so relationships run down or across the canvas, whichever is tidier, and cross as little as they can, with boundaries sized to fit; it follows the diagram's automatic layout, set in Settings' Structurizr tab, when it has one.\n",
    "• Double-click an element's name or description, or press F2, to type it in place. Double-click a relationship's description to change it too. Press Enter to edit an element's properties, such as its color, its Look (its own shape, colors, border, opacity, and icon), and its Structurizr tags, link, properties, and perspectives, and Delete to remove it. Hold Shift, Ctrl, or Cmd as you click, or press Shift+Space on each, to select several and move or remove them together.\n",
    "• Drag from the round handle on the selected element, or use Add relationship in its properties, to draw a relationship. Select a relationship to give it a description, a technology, and an interaction: asynchronous ones are dotted. On a dynamic diagram each relationship is a step, numbered after the last; the same two elements can be joined more than once. While viewing, choose a perspective to show each element's value.\n",
    "• Cut, copy, and paste elements with Cmd or Ctrl and X, C, and V, with what they hold and the relationships between them.\n",
    "• Drag an empty part of the canvas to draw a box around elements and select them, holding Shift, Ctrl, or Cmd to add them to the selection.\n",
    "• Drag with the right or middle mouse button, or scroll (with Shift to scroll sideways), to move around. Scroll with Cmd or Ctrl held, pinch on a trackpad, press Cmd or Ctrl and + or -, or use Zoom out and Zoom in above it to zoom. Turn off Grid beside the zoom to hide the grid's dots; elements still line up with it."
);
