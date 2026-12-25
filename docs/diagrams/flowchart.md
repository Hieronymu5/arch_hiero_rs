# Flowchart

**Type id:** `flowchart` · **Sub types:** none · **Has arrows:** yes (flows) · **Custom colors:** per step (each kind has its own by default) · **Line weight:** medium by default
**Rust crate:** `crates/diagrams/hiero-flowchart`; its shapes go in `hiero-core` next to C4's
**Reference:** ISO 5807 flowchart symbols (no prototype: new in the Rust app)

Maps out a process step by step: where it starts, the steps and decisions along the way, and
where it ends. A flowchart can be **free-form**, with its steps anywhere on the canvas, or use
**swimlanes**, with the steps in lanes that show who does each one. Both are the same type:
swimlanes are just a **Pool** element, which a flowchart can have none, one, or several of. A
free-form flowchart becomes a swimlane one when a pool is added, and goes back when it's
removed, with no change of type or sub type.

## Elements

All sizes are in canvas pixels and multiples of the 20 px grid; every default height is a
multiple of 40, so any two elements can be centred level with each other on the grid and an
arrow between them runs straight into a diamond's point. Positions snap to half the grid,
10 px, as in every type, when an element is placed, dragged, dropped, or moved with the arrow keys, so a
connector or a shape can also be centred on one an odd number of grid steps wide or high.
Resizing from either corner still changes the width and height in whole grid steps, even for
an element on a half step, and a lane's smallest size, round its steps, is rounded up to them. Every element is resizable and has
a name, shown centred in its shape (14, semibold, wrapped to fit) unless the table says
otherwise; a step also has a color. Arrows end on each shape's drawn outline, not its box, and
a decision's at the points of its diamond. A start or end can be made as small as 80×40, a
connector no smaller than it starts, and any other step down to 120×60 (or its own size, when
that's smaller).

### Steps

| Kind | Label | Default size | Drawn as | Arrows |
|---|---|---|---|---|
| `start` | Start | 160×40 | A pill (fully round ends), green | Out only |
| `end` | End | 160×40 | A pill, red | In only |
| `process` | Process | 160×80 | A box with slightly round corners | In and out |
| `decision` | Decision | 160×120 | A diamond, amber; its name is a question | In, and two or more out, each labelled |
| `input-output` | Input / Output | 160×80 | A parallelogram leaning right | In and out |
| `subprocess` | Subprocess | 160×80 | A box with a second line inside each side | In and out. Opens its sub diagram. |
| `document` | Document | 160×80 | A box with a wavy bottom | In and out |
| `data-store` | Data Store | 120×80 | A cylinder | Data arrows only (below) |
| `manual` | Manual Step | 160×80 | A trapezoid, wide at the top | In and out |
| `delay` | Delay | 160×80 | A D: flat left side, round right side | In and out |
| `connector` | Connector | 40×40 | A circle holding a short label, such as `A` | In and out |
| `note` | Note | 160×80 | A box with a folded top-right corner, pale yellow, its text (13, regular) top-left | A dotted line to one element |

A connector's name is at most 3 characters. Two connectors with the same name are the two
ends of one jump, so a long flow doesn't have to cross the canvas. A new connector takes the
name of the first connector without its other end yet, or else the first letter no connector
has, so they're added in pairs: A, A, B, B. Nothing checks that they pair up.

### Swimlanes

| Kind | Label | Default size | Can contain | Drawn as |
|---|---|---|---|---|
| `pool` | Pool | 1200×440 | lane | A square frame with a 40 px band across its top holding its name (left, 20 bold, centred up and down in the band, in exports too), in `#e6e9f0`; its lanes cover the rest |
| `lane` | Lane | fills its pool: 200 tall as a row, 300 wide as a column | every step, notes, and connectors | A square band of the pool with its name in its top-left corner, over a 40 px header its steps stay below. Lanes alternate between `#ffffff` and `#f3f5f8`. |

Names read across, never turned, so a lane's header runs across its top whichever way the
lanes run.

The palette offers the steps, then under a **Swimlanes** heading **Pool**, which adds a pool
holding two lanes, *Lane 1* and *Lane 2*, and **Lane**, which goes after the last lane of the
pool it's dropped on (or of the first pool, when added with a click), named after its place,
such as *Lane 3*. A lane added where there's no pool adds a pool with its two lanes instead.
An agent adds a lane with the pool as its `parent_id`.

## Layout rules

These are the type's `rules` hooks, UI-free and unit-tested. Lanes in a pool behave like zones
in a physical diagram's network: `lanes.rs` began as a copy of that code, kept in this crate on
purpose so the two can differ (lanes can run either way, for one).

1. **New diagram:** a **Start** at (80, 80) and an **End** to its right, at (480, 80), with no
   arrow between them. No pool. A sub diagram added from any element starts the same way.
2. **Lanes fill their pool:** they're stacked from the pool's header, in order, across its
   full width (or height, for vertical lanes), with the last lane taking any room left. What a
   lane holds moves with it.
3. **Orientation:** a pool's lanes run **horizontally** (rows, flow going right) by default,
   or **vertically** (columns, flow going down). Changing it turns the pool and its lanes, and
   keeps each step in its lane at the same place along the flow: how far along the lane it
   was becomes how far down the column it is, and the other way round. The lanes keep their
   order, and the pool is resized round them. It's one undo step.
4. **Resizing:** resizing a pool shares its new size among its lanes in proportion, snapped to
   the grid. Resizing a lane resizes the pool to match. A pool can't shrink past what its lanes
   need to hold their steps.
5. **Moving lanes:** a lane stays in its pool and only moves along the stack. Dragging it takes
   the place where its middle lands; the arrow keys swap it with its neighbour.
6. **Steps in lanes:** a step dropped in a lane belongs to it and stays within it. Dragging a
   step across a lane line moves it to the other lane. A step dropped outside every pool
   belongs to none, so free-form steps and pools can share a diagram.
7. **Notes and connectors** can be in a lane, or sit on the canvas across a lane line.
8. **Removing** a lane gives its steps to the lane before it (or after it, for the first lane),
   where they keep their place along the lane, and the lane grows to hold them if it must;
   removing a pool's last lane removes the pool. Removing a pool removes its lanes too and
   keeps their steps on the diagram, free-form, with their arrows.
9. **Arrow keys** on a lane move it earlier or later in its pool (up and down for rows, left
   and right for columns); the other two do nothing. On a step against its lane's edge they
   move it across, into the next lane or out of the pool.
10. **No arrows** go to or from a pool or a lane.

## Element properties

| Field | Applies to | Rule |
|---|---|---|
| Name | all | Required, at most 100 characters (connector: at most 3) |
| Color | steps, note, connector | Radio, with a swatch of each: *Blue*, *Green*, *Red*, *Yellow*, *Orange*, *Purple*, *Teal*, *Cream*, *Grey*, or *White*. Stored as `color`, left out at the kind's own (below). |
| Orientation | pool | Radio: *Horizontal* or *Vertical*. Stored as `orientation`: `"vertical"`, left out for horizontal. |
| Title alignment | pool, lane | Radio: *Left*, *Center*, or *Right*: where the name sits across its top (a pool's still centred up and down in its header), on the canvas, while typing it in place, and in exports. Stored as `nameAlign`: `"center"` or `"right"`, left out for left. |
| Lane | steps, note, connector | The lane it's in, or none |
| Arrows list and Add arrow to | steps | Same as the other types |

## Arrows

Arrows are straight lines between the facing sides of what they join, with the shared routing
(straight across where the sides overlap), and ignore lane lines. A decision's arrows meet it
at the point of its diamond on that side, wherever the other end is: an arrow that crosses one is
a handoff from one role to another. Arrows take the shared line styles and corners (see the
conceptual spec's *Line styles*). Their look follows from what they join, so there's no
style to pick:

| Joins | Look | Meaning |
|---|---|---|
| Two steps | Solid line, filled head | Flow: what happens next |
| A step and a data store or document | Dashed line, filled head | Data read or written; drawn either way |
| A note and anything | Dotted line, no head | The note is about that element |

- **Label:** every arrow has an optional label of at most 40 characters, on a background box
  on the middle of the line. A new arrow out of a decision is labelled *Yes*, then *No*, then
  nothing; they can be changed.
- **Refused:** an arrow into a Start or a note, out of an End, from a step to itself, to or from
  a pool or lane, or from a note to more than one element. A data store's arrows out go only to
  steps that do something (process, decision, input / output, subprocess, manual step, delay).
  A decision's arrow to a data store or document isn't one of its ways out, so it isn't
  labelled Yes or No.
- **Not refused** (a flowchart can be half drawn): a decision with fewer than two arrows out,
  arrows out of a decision without labels, a step no arrow reaches.

## Colors

Each step kind has its own color, which a step's Color property can change; the same in the
editor and the exports. Text is the usual dark text; the fills come from
`hiero-core::palette` where a match exists.

| Color | Fill | Border | The default of |
|---|---|---|---|
| Blue | `#dae8fc` | `#2d5f9e` | Process, subprocess, manual step, delay |
| Green | `#d5e8d4` | `#356b24` | Start |
| Red | `#f8cecc` | `#9c3530` | End |
| Yellow | `#fff2cc` | `#9a7210` | Decision |
| Orange | `#ffe6cc` | `#b46504` | – |
| Purple | `#e1d5e7` | `#6c4fb3` | Input / output |
| Teal | `#d9eef1` | `#22727d` | Document, data store |
| Cream | `#fbf8e3` | `#8f8640` | Note |
| Grey | `#f5f5f5` | `#666666` | – |
| White | `#ffffff` | `#333333` | Connector |

Pools and lanes keep theirs: `#ffffff` and `#f3f5f8`, headers `#e6e9f0`, borders `#333333`.
Arrows are `#333333`.

## Sub diagrams

A subprocess is the step meant to open a flowchart of its own: **Add diagram** on it starts a
new flowchart named after it, with the usual Start and End, and links the subprocess to it.
Any element can link to a diagram as in the other types, and shows the shared mark when it
does: inside the shape's top-right corner, 4 px clear of its lines, with no background. So it
moves in past a subprocess's inner line, an input / output's or manual step's slant, a note's
fold, and a data store's top rim; in a pill's round end and a delay's round side it sits
on the diagonal up and to the right of the curve's middle, and on a decision it's centred on
the middle of the upper-right slant, moved in from it. A connector is too
small to hold it beside its letter, so its mark sits just off its top-right corner. A pool or
lane has it inside its top-right corner, as containers do in the other types.

## Export

- **SVG:** the shared scene.
- **draw.io:** start and end are `rounded=1;arcSize=50` boxes; decision `rhombus`; input /
  output `shape=parallelogram`; subprocess `shape=process`; document `shape=document`; data
  store `shape=cylinder3`; manual step `shape=trapezoid` turned upside down; delay
  `shape=delay`; connector `ellipse`; note `shape=note`. Arrows are attached connectors with
  their label near the start, dashed for data, and dotted with no head for a note. A pool is a draw.io
  container holding its lanes as containers, each step a child of its lane, so they move
  together in draw.io too.

## Stored data

```jsonc
// element props
{ "orientation": "vertical" }                        // pool; omit for horizontal (steps have none)
{ "nameAlign": "center" }                            // pool or lane: "center" or "right"; omit for left
// connection props
{ "label": "Yes" }                                   // omit when blank
```

Rust shape: `Element<FlowchartKind, FlowchartProps>` and `Connection<FlowchartArrow { label }>`.
A lane's position in its pool is its order in the elements, as with zones.

## Checklist

- [x] Crate `hiero-flowchart` with the type registered in `hiero-registry` and the app (store migration 8)
- [x] Steps: start, end, process, decision, input / output, subprocess, document, data store, manual step, delay, connector, note
- [x] Arrows end on each shape's outline, and at a decision's points
- [x] A color per step, its kind's by default
- [x] Arrow looks follow what they join; labels; Yes/No defaults out of a decision
- [x] Refused arrows (into a start, out of an end, and the rest)
- [x] Connectors named in pairs
- [x] Pools and lanes: lanes fill the pool, resize in proportion, reorder, hold their steps
- [x] Vertical lanes, and turning a pool keeps each step's place along the flow
- [x] Free-form steps and pools on the same diagram
- [x] Add diagram on a subprocess (shared: any element)
- [x] Line thickness, a canvas that grows with what's on it, view mode, sub diagrams and links, cut/copy/paste (shared)
- [x] Positions on half grid steps, sizes on whole ones
- [x] SVG and draw.io export
- [x] Title alignment of pools and lanes: left, centre, or right
- [x] MCP: `list_diagram_types`, the `arch-hiero://types/flowchart` resource, `edit_diagram`
- [x] While editing, the toolbar's formatting controls, before Download: a selected pool's or lane's title alignment (left, centre, right), a step's Color, or an arrow's line style (Straight, Elbowed, Curved), each one undo step. Downloads are one menu
- [x] Move either end of a selected arrow onto another step: drag the dot at its start or end (the target is outlined), or Tab to the dot and press arrow keys to step through the steps it can go to. It keeps its text and line style, but not corners drawn for its old ends; one undo step. MCP: `reconnect_connection`
- [x] Move either end of a selected arrow along its element's border, as a conceptual arrow's (see conceptual.md): drag the dot at its start or end near the border (`sourceAnchor`, `targetAnchor`); *Reset route* takes them away; in both exports, files, and the MCP server
- [x] Where two arrows cross, one hops over the other on a 6 px semicircle (a horizontal piece over a vertical one, else the one drawn later), on the canvas and in SVG; close crossings share one flat-topped bridge, and none come within 14 px of an arrow's ends. Two arrows that only touch where one turns, as where one leaves a trunk it shares with another, don't cross, so neither hops. draw.io: `jumpStyle=arc;jumpSize=6`
- [x] While editing with nothing selected: the toolbar's Line thickness (Thin, Medium, or Thick) before Download, each one undo step; and the Properties tab's Name and Description of the diagram, typed into at once, as Settings' are, typing in either one undo step

## Later

- **Elbow arrows:** arrows that turn corners, such as a decision's *No* going down and back.
  Every type's arrows are straight today.
- **Open heads on data arrows.**
- **Parallel fork / join:** a thick bar for "do these at the same time".
- **Group:** a dashed frame round related steps, such as a phase.
- **Checks:** flag a decision with one way out, or a step nothing reaches, without refusing it.
