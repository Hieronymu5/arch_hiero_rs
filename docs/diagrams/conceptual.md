# Conceptual diagram

**Type id:** `conceptual` · **Has arrows:** yes · **Custom colors:** yes (9) · **Line weight:** medium by default
**Rust crate:** `crates/diagrams/hiero-conceptual`
**Prototype source:** `arch_hiero/src/app/diagrams/conceptual/`, `model/conceptual-diagram.ts`

Shows the business view of a system landscape: actors, domains, the applications in them, the
components and data inside those applications, and the arrows between them.

## Elements

All sizes are in canvas pixels and are multiples of the 20 px grid. *Layer* sets the drawing
order for elements that aren't inside a container (lower layers are drawn first, behind higher
ones). Elements inside a container are always drawn on top of it.

| Kind | Label | Default size | Fill color | Can contain | Arrows to | Layer | Notes |
|---|---|---|---|---|---|---|---|
| `actor` | Actor | 120×80 | applications (person) / connectors (bot) | – | actor, application, component, domain, job, process, entity, file | 3 | A person figure with the name underneath. The **Bot** option draws it as a bot. The **Group** option, beside it, draws it as a group, such as a team or a swarm of agents: three people, or bots, one in front of two (as a high level diagram's actors are), scaled by 46/56 to stand as tall as one, so its area, name, and arrows stay where they were. Its lines keep their width. |
| `domain` | Domain | 480×180 | domains | application | – | 0 | A filled `region` with its name as a header, or along its bottom, and any description under the name. Resizable. |
| `application` | Application | 200×100 | applications | component, process, entity, file | actor, application, component, domain, job, process, entity, file | 1 | Has a description. The container look is `box`: it looks like a plain box until it holds elements, then its name and description move to the top. Header is 60. Resizable. Has a **Cloud hosted** option. |
| `component` | Component | 160×60 (120×80 as a figure) | components (data for database/storage) | process, entity, file, and a component only as a database or storage | actor, application, component, domain, job, process, entity, file | 2 | Container look is `box`. Its type, stored as `componentType`, is a box, a database (cylinder), or storage (a stack of drives); the palette's **Database** and **Storage** entries add a component of that type, at 120×80. A database or storage component is a figure with its name underneath, and can't contain anything. |
| `process` | Process | 140×40 | processes (dark blue, light text) | – | actor, application, component, domain, job, process, entity, file | 3 | Resizable, down to 120×40. |
| `job` | Job | 160×40 | processes | – | actor, application, component, domain, process, entity, file | 3 | Something that runs on a schedule. Resizable, down to 120×40. |
| `entity` | Entity | 140×40 | data | – | entity | 3 | Resizable, down to 120×40. |
| `file` | File | 120×80 | data | – | – | 3 | Data kept as a file, such as an export. Placed as an entity is, but drawn as a figure: an upright page with its upper-left corner folded down and five lines of text, with the name underneath. |
| `section` | Section | 480×40 | – | – | – | 3 | A horizontal line with short end ticks and the name centred on it, the line and the name in the *section names* color. It names the part of the diagram below it. Resizes across only, from handles on its two ends. |

Containers grow to fit what they hold: a 40 px header (60 for an application with a
description) and 20 px of padding around their children.

## Element properties

| Field | Applies to | Rule |
|---|---|---|
| Name | all | Required, at most 100 characters |
| Font size | domain, application, component, process, job, entity | Right after Name: a select of 10, 11, 12, 13, 14, 16, 18, 20, 24, 28, and 32 px. Stored as `fontSize`, left out for the kind's own: 20 for a domain, 16 for the others. Agents and files can set any whole size from 8 to 48. A domain's name band, and an application's or component's header, grow on the grid to fit a larger name. Not offered for a component drawn as a database or storage, whose name keeps its usual size. |
| Name position | domain | Radio: Top / Bottom, stored as `namePosition: "bottom"` (unset means Top). At the bottom, the name is centred under the applications it holds. |
| Description | application, domain, component, process, job, entity | At most 500 characters, shown under the name, each line break starting a new line (also in the exports). On a domain it's in 17 px regular (0.85 times its 20 px name), wrapped across the domain inside its 10 px padding (blank lines left out) to at most three lines; when it needs more, its font gets a pixel smaller at a time until it fits in three, down to 8 px, below which it takes more lines. It's never cut short. The name band grows on the grid to fit it, 8 px above the name and at least 6 px below the description: 80 for one line at the usual size, 100 for two, 120 for three. When the band grows over the applications the domain holds, they move down with what they hold, and the domain grows to fit them. draw.io shows it under the name in the domain's label, at the same size. |
| Bot | actor | Checkbox, stored as `agent: true` |
| Group | actor | Checkbox beside Bot, stored as `group: true`. Read as "Actor (group of people)" or "(group of bots)". |
| Cloud hosted | application | Checkbox. The application is drawn as a cloud with its text inside. |
| Parent (Domain, or "Application or Component") | anything that can be held | A select of the containers that can hold this kind, named "Name (Kind)" when more than one kind of container can hold it. Choosing a parent the element is already drawn inside keeps it where it is, only moving it down below the parent's header when it's over it; any other parent moves it to a free spot inside it. Choosing none moves it out onto the canvas. While it has no parent, the containers it's drawn inside are listed first, the innermost at the top. |
| Arrows list | kinds with `connectsTo`, and their targets | Lists each arrow to or from the element. Selecting one opens the arrow's own properties. |
| Add arrow to | kinds with `connectsTo` | A select of the valid targets this element doesn't already point to. It's the keyboard alternative to dragging from the connect handle. |

## Arrows

- **Drawing:** drag from the round handle on the selected element to a valid target (see *Arrows
  to* in the table), or use *Add arrow to* in the properties panel. A dragged arrow is selected
  when it's drawn, or the one already there if it was, so its properties can be edited straight
  away. An element can point to a domain, such as a system that acts on a whole domain, but not
  to the domain it's in, as the arrow would run inside it.
- **Routing (shared code):** an arrow runs between the sides of its two elements that face each
  other. Where those sides overlap, it runs straight in the middle of the overlap (less a 10 px
  margin at each corner), or as near the middle as keeps it 40 px from other straight arrows on
  those sides. When they don't overlap, or there's no room, it goes direct: arrows that meet the
  same side are spread evenly along it at positions 1/(n+1), and sorted by where their other end
  is, so they don't cross. An arrow from an element to itself isn't drawn.
- **Line styles (shared code, `hiero_core::arrow_path`):** an arrow's *Line style* is Straight
  (the default), Elbowed (right angles, rounded with 6 px corners, leaving each side square for
  20 px), or Curved (a natural cubic spline through its corners). Its corners (`vertices`, as
  Structurizr's) are kept in canvas pixels. Dragging any point on a selected arrow's line adds a
  corner there and drags it; a corner's dot drags it; double-clicking one, or dropping it on
  another, takes it away. Corners snap to the 10 px grid, and an elbowed line's stay on its
  right angles; switching to Elbowed drops the corners an elbowed line can't pass through.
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
  the corners and the moved ends away. SVG draws the line as drawn; draw.io gets `orthogonalEdgeStyle` (rounded)
  or `curved=1`, and the corners as waypoints.
  An arrow with a line style, corners, or a moved end isn't placed by hand (`manualOffset`),
  nor slid.
- **Clouds:** an arrow to or from a cloud hosted application ends on the cloud's outline, not
  its box, each end moved straight in so straight arrows stay straight. A connector box on an
  arrow into a cloud sits 6 px inside it. The exports draw them the same way.
- **Actors (conceptual only):** an arrow meets an actor in the middle of its side, wherever the
  other end is, so moving the actor doesn't slide its arrows along it. The arrow runs straight
  out of the middle while the other element's facing side reaches across it (less a 10 px
  margin), and at a slant from the middle otherwise. These arrows can't be straightened by hand.
- **Straightening (conceptual only):** drag an arrow sideways, or select it and use the arrow
  keys, to pin it straight at a position. Its position is stored as `manualOffset`, measured from the source's
  top edge (left/right arrows) or left edge (top/bottom arrows), and kept within the range where
  the two facing sides overlap, less a 10 px margin. The **Straighten** button centres it in
  that range, even when that brings it close to another arrow. **Place automatically** clears
  `manualOffset`.

Arrow properties:

| Field | Rule | Drawn as |
|---|---|---|
| Text (`label`) | At most 100 characters | Text beside the start of the arrow |
| Type (`mode`) | Automated (solid) or Manual (dashed). Unset means automated. An arrow from a person (an actor that isn't a bot) starts out manual, as people act by hand; any other starts out automated. | Line style |
| Bi-directional | Checkbox | A small return arrow next to the start |
| Payload (`payload`) | None, E-mail (`email`), or File (`file`). Unset means none. | An icon beside the start, on the other side of the line from the text: an envelope (16×11) or a page with a folded corner (12×15), 3 px along the line and 5 px from it. It goes 4 px past a bi-directional arrow's return arrow, and stays upright on a diagonal line, clear of it by its nearest corner. Clicking it selects the arrow. draw.io exports attach it to the arrow: an envelope as draw.io's message shape, and a page as a stencil with the same folded corner and lines of text. |
| Connector | At most 20 characters, e.g. API, REST, Web | A small box where the arrow meets the target. On an actor's or application's arrow to a process in another application or a component (the nearest, if they're nested, not one drawn as a figure), it's where the arrow crosses into that instead, and the arrow runs on through it to the process; draw.io makes it a child of the arrow, so it moves with it |
| Transformation | At most 40 characters, e.g. "Map fields" | A box on the middle of the line |

A *relationship*, an arrow between two entities, has its Text and a **Relationship**
(`entityRelation`) in place of Type, Bi-directional, Payload, Connector, and Transformation:
One to one (a plain line with no head; unset), One to many (`one-to-many`: a solid dot at its
target), or Many to many (`many-to-many`: a solid dot at each end). Each dot is 10 px across,
centred on the line's end, on the entity's border; draw.io's are size 10. Its properties are headed "Relationship from … to …", the arrows list
says its cardinality, and while editing the toolbar offers a Relationship dropdown, each drawn
small, beside its line style. Moved onto other ends, an arrow keeps only what they allow, and a
file is refused when an arrow that doesn't join two entities has an `entityRelation`.

An entity has **Attributes** (`attributes`), in order: each a name (at most 80 characters), a
type in any words (`type`, at most 80, such as `string`, `uuid`, or `DiagramTag[]`), and
whether it's required (`required`, left out when optional). Its properties list them, each
with Name and Type side by side, Required, buttons that move it up and down, and Remove, then
Add Attribute; a row with no name, no type, and not required is left out, and one with a type
or ticked Required needs a name. While the diagram shows them (`showEntityAttributes`, left
out when false), an entity with attributes draws its name and description at its top, a line
under them, then a row for each: `name: type` when required, its name bold, and `name?: type`
when not, lighter, in a font 0.78 times its name's (at least 10 px), on lines 1.45 times as
tall, a row wider than the box cut short with "…". It grows as wide as its widest row (to 400
px) and tall enough for them all, on the grid, without changing its stored size, and can't be
resized smaller than that. They're shown or hidden by Settings' Appearance, or the toolbar's
Entity Attributes button: while editing, with the diagram's look (one undo step), and while
viewing, after Download, for now only, the diagram unchanged. Both are offered only while an
entity has attributes. Both exports draw them as the canvas does.

Removing an element removes its arrows. Removing a domain, application, or component keeps
what it holds on the diagram, outside it, with its arrows; anything nested deeper stays in its
own container.

## Colors

Each diagram can override any of these. Only colors that differ from the defaults are stored.

| Key | Default | Used for |
|---|---|---|
| `domains` | `#f5f5f5` | Domain fill |
| `applications` | `#d0e6fb` | Applications and people |
| `components` | `#a1c6e9` | Components (a quarter of the way from the applications default to the processes one) |
| `connectors` | `#cfd4da` | Connector and transformation boxes, and bots |
| `data` | `#ffe599` | Entities, files, databases, and storage |
| `processes` | `#1466b3` | Processes and jobs |
| `borders` | `#1e1e1e` | Element, figure, and arrow-box borders |
| `lines` | `#333333` | Arrow lines and heads |
| `sectionNames` | `#0b3d91` | Section lines and names |

Text on a fill is black or white, whichever has more contrast (WCAG). This uses
`hiero_core::color::readable_text`.

**Schemes.** Settings' Appearance tab has a Scheme dropdown above the colors, offering ten
schemes to start from (`hiero_core::color_schemes`): Classic (the defaults), Sandy Beach,
Fiery, Citrus Forest, Sunset Coral Reef, Fiery Aurora Nights, and Bright Summer Mix (each from a
popular Coolors palette), Sandstone, Clear Sight, and High Contrast. Each sets all nine colors,
and shows its four key colors (applications, components, data, processes) as dots. Picking one sets every color to it; the dropdown reads Custom once a color differs from
every scheme. Every scheme's fills keep their text to WCAG AA (4.5:1) in light and on the dark
canvas, and its section names against its domains.

In dark mode, the scheme dots and the color swatches (a physical diagram's too) show the
colors as the dark canvas draws them, with a hint saying so; the pickers still set the light
colors they come from.

## Line weight

Settings, on its Appearance tab, offers **Line thickness**: *Thin* (1 px), *Medium* (1.5 px), or *Thick* (2 px),
stored as the diagram's `lineWeight`. New diagrams, the samples, and imported files that don't
set it start at *Medium*; a diagram from before the setting existed keeps its old look (*Thick*)
until it's changed, and exports always write it. Every line of its elements (containers,
sections, boxes, clouds, and figures) and of the connector and transformation boxes on arrows is
drawn that thick, the same in every diagram type, in the editor and the exports. Arrows' lines
and heads keep their widths.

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

## Figures (shared with other types)

- **Actor:** a person, or a bot. Physical diagrams use the same person for users.
- **Database cylinder:** physical diagrams use it too.
- **Storage stack**
- **File:** a page with a folded corner and lines of text.
- **Cloud outline:** draw.io's cloud shape, moved down 5% so it touches the bottom edge, with
  text inset 16%.

These live in `hiero-core::figures` because more than one diagram type uses them.

## Interaction specific to this type

Everything else (palette, select, multi-select, move, snap, resize, delete, pan and zoom, and
typing names and arrow text in place) is the shared editor engine (`hiero-editor`).

- Dropping an application on a domain puts it inside the domain. Dropping a component on an
  application puts it inside the application. Dropping a process, entity, or file on an
  application or component puts it inside that.
- An application or component that holds elements shows its name and description at the top.
- A database or storage dropped on a component goes inside it, such as the database a service
  keeps its data in; a plain component doesn't.
- Elements move and snap in half-grid (10 px) steps, as in every type, so an actor, a file, a
  database, or storage, which can't be resized to line up, can sit in the middle of what it's
  over. Sizes stay in whole grid steps.

## Export

- **SVG:** uses the shared scene. Each element maps to an `ExportLook`: box, cloud, container,
  section, actor, database, storage, or file.
- **draw.io:** uses the shared writer. Containers become draw.io containers and arrows become
  attached connectors. Connector and transformation boxes become labelled cells. The heading
  (diagram name and description) goes in the top-left corner. A legend goes 40 px to the
  right of the drawing, its bottom level with the drawing's, or level with the drawing's top
  when the legend is the taller (beyond the prototype): a 260 px wide rounded card, its border
  as wide as the diagram's lines, with a grey band holding "Legend", the solid
  (Automated) and dashed (Manual) arrow lines on one row, square swatches two to a row
  (Domain and Application, Component and Interface, Entity and Process) in the diagram's own
  colors (Interface in the connector color), and a grey band at the bottom with "Generated
  <date>" on the left and, in bold on the right, the version shown: "Version 3", "Draft
  after version 3" when the diagram has changed since, or "Draft" before its first version.
  Each conceptual page of a multi-page export has its own. The SVG export draws the same
  legend in the same place, and viewing shows it there too, in the canvas's colors, stamped
  as an export made now would be; editing shows none.

## Stored data (`elements.props` / `connections.props` JSON)

```jsonc
// element props, per kind (the common columns are in the elements table)
{ "description": "…" }          // application, domain, component, process, job, entity
{ "agent": true }                // actor
{ "group": true }                // actor
{ "cloudHosted": true }          // application
{ "componentType": "database" }  // component: "database" | "storage"
// connection props
{ "label": "…", "mode": "manual", "bidirectional": true, "payload": "email",
  "connector": "API", "transformation": "Map fields", "manualOffset": 40 }
```

Rust shape: `Element<ConceptualKind, ConceptualProps>`, where `ConceptualKind` is a fieldless enum serialised in kebab-case (`"kind": "application"`) and `ConceptualProps { agent, group, component_type, cloud_hosted }` is flattened into the same JSON object in camelCase. The description is a common field of every element. Arrows are `Connection<ConceptualArrow>`. The JSON is the same as the prototype's.

## Parity checklist

- [x] Palette with the kinds, sections, and Database and Storage entries (components of that type), in the prototype's order: Actor, Application, Component, Process, Job, Section, Domain, Entity, File, Database, Storage. Click adds the element at a free spot. Drag drops it where released.
- [x] Palette stripes, for every type: each palette button has a 6 px stripe down its left side in the border its elements are drawn with, or a yellow fill itself (which would read as brown as a border); a section's and a domain's are the domains' grey border. On the dark canvas the stripe takes the canvas's dark colour, but a yellow stays bright. A C4 model's views take theirs from the workspace's element styles
- [x] Containment rules and the container `box` look for application and component
- [x] Resize domain, application, process, job, and entity from two corners, and section across only
- [x] Font size on domains and boxes, and a domain's name at the top or bottom, in the editor, SVG, and draw.io
- [x] Bot, cloud-hosted, and component-type rendering
- [x] Actors as a group of people or bots, in the editor, SVG, and draw.io (a stencil of the three)
- [x] Arrow draw, route, select, straighten, and place automatically. Arrow keys nudge the selected arrow.
- [x] Arrow text, mode, bidirectional, payload (an e-mail or a file), connector, and transformation
- [x] Per-diagram colors with "Use the default colors"
- [x] Color schemes to start from, in a Scheme dropdown
- [x] Per-diagram line thickness for elements, thin or thick (beyond the prototype)
- [x] View mode, the default when opening from the list: no palette, properties, or grid; the paper fills the window to its edges but scrolls only as far as the drawing goes (with a one-grid margin), which starts in the top-left corner; drag with any button, scroll, zoom, and export (beyond the prototype)
- [x] A description on domains, under the name in its band, which grows to fit it (beyond the prototype)
- [x] A description on components, processes, jobs, and entities, under the name in smaller regular text, as an application's: a component's header is 60 with one and 40 without; a component box, process, job, or entity grows on the grid to fit its name and description (one sized by hand too short for it grows when it's first given one), and a process, job, or entity with one can't be resized shorter than 60. A component drawn as a database or storage shows none, and keeps any it had, unseen
- [x] Every description is drawn at 0.85 times its element's name size, rounded, and never under 8 px (14 px under the usual 16 px name, 17 under a domain's 20), on lines 1.3 times as tall, on the canvas, in headers and their sizing, and in the SVG and draw.io exports, as in the Conceptual - High Level type
- [x] Path in the top bar: the diagrams the open one was reached through, from "Diagrams" on, each a link back to it; names longer than 24 characters are cut short, with the full name on hover (beyond the prototype)
- [x] Sub diagrams and links: an element can link to any other diagram, picked in its properties, or add a new one as a sub diagram of its diagram, and opens it by clicking it in view mode; many elements can link to one diagram, and removing a link keeps the diagram. Settings lists a diagram's sub diagrams and removes them when its changes are saved; the list shows them under their diagram, and deleting a diagram deletes them. A link to a deleted diagram is dead: it counts as no link, exports leave it out, and saving a version drops it. draw.io exports add linked diagrams, then any other sub diagrams, as linked pages, and .zip exports hold the sub diagrams, which import back under their parents (beyond the prototype)
- [x] Typing in place on the canvas: double-clicking an element's name, or F2 on it, opens a field over its name, and double-clicking its description opens one over that, over several lines (Shift+Enter for a new line); double-clicking an arrow's text, connector, or transformation opens a field over it, and double-clicking its line opens its text. The field sits over the text it replaces, in its size, weight, and alignment, kept within the element, and that text is hidden meanwhile. Enter or moving away saves, Escape cancels, and the properties' rules apply, with a problem shown under the field. Flowchart arrows and sequence messages take their text the same way, and C4 relationships their description
- [x] Long arrow text wraps at 160 px, and at each line break in it, on the canvas and in both exports; the lines run away from the arrow. It's typed over several lines, in place and in its properties, with Shift+Enter starting a new line in place. Flowchart arrows do the same
- [x] Each diagram opens at the zoom it was last drawn at, kept between runs for the 200 most recently zoomed
- [x] Palette keys, for every type: each entry shows the key that adds it, 1 to 9, 0, then A to Z; pressing it while editing adds the element where the pointer is, as dropping it there would, or at a free spot when the pointer is off the canvas. Not while viewing, while typing, or with Ctrl, Cmd, or Alt held
- [x] Perspectives: any element but a section can have perspectives (a name, its own once, an optional value, and its badge's colour and border), added in its properties' Perspectives (Name, Value, Color, and Border); in the file, `perspectives`, as a C4 element's, whose description and link are kept but not offered. Viewing or editing, the toolbar's Perspective button (a cube, the perspective shown or None, and a chevron listing None and each perspective, beside the tag buttons and before Help) shows each element's value from the perspective chosen, on a badge centred on its top-right corner, fading those without it; a domain or section shows its value too, but isn't faded. A faded element's fade leaves out what's drawn over it, such as the components an application holds: each of those fades, or not, by its own perspectives. Only elements fade: the arrows and their labels stay as they are, over faded elements too. The perspective stays as viewing and editing switch. A badge without a colour is drawn in the canvas's text colour, not the accent; an element's link mark moves below its badge; and the view and a scene's framing hold the badges, so none is cut off at the edge. While editing, a badge of an element its tags hide is faint with it. While scenes are in play, nothing is faded for want of the perspective, and each badge is drawn as its element is: faint with it when a scene hides it, and fading in and out with it
- [x] Move an arrow's label and its transformation box along its line: drag either, or set Label position and Transformation position (0–100%, with Reset) in its properties. In the file, `labelPosition` (left out until moved; the label otherwise sits beside the start) and `transformationPosition` (left out on the middle, 50); kept in draw.io and SVG, and offered by MCP
- [ ] SVG and draw.io export that match the prototype (snapshot tests) — *the writers are line-by-line ports of the prototype's and are unit-tested, but haven't yet been compared with files the prototype exported*
- [x] While editing, the toolbar's formatting controls, before Download: a selected box's Font size (not a figure's), or a selected arrow's Type dropdown (Automated or Manual, each drawn small), Bi-directional toggle, Payload dropdown (None, E-mail, or File, each with its icon; shaded when it carries one), and line style (Straight, Elbowed, Curved), each one undo step. Downloads are one menu
- [x] Move either end of a selected arrow onto another element: drag the dot at its start or end (the target is outlined), or Tab to the dot and press arrow keys to step through the elements it can go to. It keeps its text, payload, connector, transformation, and line style, but not its corners or where it was slid to; one undo step. MCP: `reconnect_connection`
- [x] Move either end of a selected arrow along its element's border: drag the dot at its start or end near the border (`sourceAnchor`, `targetAnchor`), snapped along the nearest side; kept through line style and corner changes, and on the end not moved when the other is reconnected; *Reset route* takes them away; in both exports, files, and the MCP server
- [x] Where two arrows cross, one hops over the other on a 6 px semicircle (a horizontal piece over a vertical one, else the one drawn later), on the canvas and in SVG; close crossings share one flat-topped bridge, and none come within 14 px of an arrow's ends. Two arrows that only touch where one turns, as where one leaves a trunk it shares with another, don't cross, so neither hops. draw.io: `jumpStyle=arc;jumpSize=6`
- [x] While editing with nothing selected: the toolbar's Line thickness (Thin, Medium, or Thick) before Download, after a Color scheme dropdown (the scheme the colors are, or Custom, by its four key colors; choosing one sets every color), each one undo step; and the Properties tab's Name and Description of the diagram, typed into at once, as Settings' are, typing in either one undo step
- [x] Relationships between entities: one to one (a plain line), one to many (a dot at its target), or many to many (a dot at each end), in the properties panel, the toolbar, both exports, files, and the MCP server
- [x] Entity attributes: in the properties panel, drawn in the entity while the diagram shows them (Settings, and the toolbar while editing or, for now, viewing), growing it to fit, in both exports, files, and the MCP server (`attributes` in an entity's props, `showEntityAttributes` on update_diagram_details)
