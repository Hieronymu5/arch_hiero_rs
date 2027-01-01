# What every diagram type shares

How arrows, colors, sizes, and the canvas work in every type, unless its own spec says otherwise.
A change to one of these is written up here, once; a type's spec holds only what's its own. The
code is in `hiero-core` and `hiero-editor` (see [code-map.md](../code-map.md)). Tags, scenes, and
perspectives are in [tags-and-scenes.md](../tags-and-scenes.md).

## Arrows

- **Drawing:** drag from the round handle on the selected element to a valid target, or use *Add
  arrow to* in the properties panel, its keyboard alternative. A dragged arrow is selected when
  it's drawn, or the one already there if it was, so its properties can be edited straight away.
- **Removing** an element removes its arrows. Removing a container keeps what it holds on the
  diagram, outside it, with its arrows; anything nested deeper stays in its own container.
- **Routing (`hiero_core::routing`):** an arrow runs between the sides of its two elements that
  face each other. Where those sides overlap, it runs straight in the middle of the overlap (less a 10 px
  margin at each corner), or as near the middle as keeps it 40 px from other straight arrows on
  those sides. When they don't overlap, or there's no room, it goes direct: arrows that meet the
  same side are spread evenly along it at positions 1/(n+1), and sorted by where their other end
  is, so they don't cross. An arrow from an element to itself
  loops round one of its corners, in the types that have them (`arrow_path/self_loop.rs`).
- **Line styles (`hiero_core::arrow_path`):** an arrow's *Line style* is Straight
  (the default), Elbowed (right angles, rounded with 6 px corners, leaving each side square for
  20 px), or Curved (a natural cubic spline through its corners). Its corners (`vertices`, as
  Structurizr's) are kept in canvas pixels. Dragging any point on a selected arrow's line adds a
  corner there and drags it; a corner's dot drags it; double-clicking one, or dropping it on
  another, takes it away. Corners snap to the 10 px grid, and an elbowed line's stay on its
  right angles; switching to Elbowed drops the corners an elbowed line can't pass through.
  Corners inside either element, such as after it was moved onto them, are kept but not used,
  and a line whose corner is behind an end goes 20 px out of that end first, round the element
  if need be, so it never turns back on itself or enters an element from inside.
  With corners, each end meets the side of its element facing the nearest corner. When both
  ends move by the same amount, such as when they're moved together, their container is, or a
  type's rules shift them (a lane or zone moved), the corners go with them, while dragging too;
  an arrow ending on another one counts as moved when that one does. Dragging an end's dot
  along its element's border, within 24 px of it, moves the end there (`sourceAnchor`,
  `targetAnchor`: a side, and how far along it from 0 to 1): on the nearest side, on its
  middle within 6 px of it, else on the 10 px grid along it, at least 8 px from its corners
  (or 15% of a short side), the line drawn there while dragging. A press without a 3 px drag
  leaves it routed. The other end, without corners, aims at it on a straight line. Dragged
  onto another element, the end goes onto that, unless the pointer is still inside its own
  and that isn't drawn over it; moved onto another element, an end loses where it was put,
  and the other keeps it. Changing the line style or corners keeps them. *Reset route* takes
  the corners and the moved ends away. SVG draws the line as drawn; draw.io gets
  `orthogonalEdgeStyle` (rounded) or `curved=1`, and the corners as waypoints.
  An arrow with a line style, corners, or a moved end isn't placed by hand (a conceptual
  arrow's `manualOffset`), nor slid.

## Moving and sizing

Positions snap to 10 px, half the grid, when an element is placed, dragged, dropped, pasted, moved
with the arrow keys (Shift still moves five whole squares), or moved by an agent, so one that
can't be resized to line up can still be centred over others, such as a load balancer over two
servers. Sizes change in whole 20 px grid steps, or
half ones where the type says so (`DiagramType::resize_step`).

The arrow keys move whatever is selected, one element or several, however it was selected: with a
click, Tab, a selection box, or from the palette. They stay a control's own while it has the focus,
and with nothing selected they scroll. Option (Alt) and an arrow key moves nothing: from the one
element selected, it selects, focuses, and scrolls to the closest one that way
(`Engine::closest_in_direction`: centre to centre, the distance to the side counting double).

## Colors

Only colors that differ from the type's defaults are stored. Text on a fill is black or white,
whichever has more contrast (WCAG). This uses
`hiero_core::color::readable_text`.

An element's colors are offered in its properties as radio buttons, two to a row, each with a
swatch of its fill and border (`widgets::color_choices`).

In dark mode, the scheme dots and the color swatches (a physical diagram's too) show the
colors as the dark canvas draws them, with a hint saying so; the pickers still set the light
colors they come from.

## Line weight

Settings, on its Appearance tab, offers **Line thickness**: *Thin* (1 px), *Medium* (1.5 px), or
*Thick* (2 px), stored as the diagram's `lineWeight`. New diagrams, the samples, and imported files that don't
set it start at *Medium*; a diagram from before the setting existed keeps its old look (*Thick*
or *Thin*, as its type drew then) until it's changed, and exports always write it. Every line of
its elements, and of the boxes on its arrows, is drawn that thick, in the editor and the exports.
Arrows' lines and heads keep their widths unless the type's spec says otherwise.

## Canvas

The area elements can be placed on grows and shrinks with what's on it, in every direction:
while editing, the editor's paper is what's drawn with 120 px of room on all four sides, out to
whole grid steps, and at least 1600 × 1000 px. It starts at the top-left corner while what's
drawn does, so dropping a shape on an empty diagram never moves it, and grows up and to the
left, past it, when elements are moved there; what's on screen stays put as it grows. The
paper always fills the window, and dragging something near or past the window's edge scrolls
that way, so there's always room to take it further. Nothing is stored for it: a
`canvasWidth` or `canvasHeight` in a file from before is ignored, and left out of the file
written. Exports are cropped to what's drawn, as before.
