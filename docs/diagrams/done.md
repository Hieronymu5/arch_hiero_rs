# Finished checklist items

What each diagram type's parity checklist had, once done, moved here from its spec so the specs
describe only how things are and what's left. When an open item in a spec is done, move it here,
ticked, under its type.

## ArchiMate 4 diagram

From [archimate.md](archimate.md).

- [x] Palette: the 43 kinds under their domains' headings, in their domains' colours
- [x] Square, rounded, and cut-corner outlines, a dashed grouping, And and Or junctions
- [x] Each kind's symbol in its top-right corner
- [x] Nesting: an element grows to hold others, lightens, and moves its name to its top
- [x] The eleven relationships, each with its line and ends, and the default between two kinds
- [x] An access's direction, an influence's strength, and a directed association
- [x] Straight, elbowed, and curved relationships, with corners, crossing with jumps
- [x] Either end of a selected relationship moved along its element's border, as a conceptual arrow's (see conceptual.md): drag the dot at its start or end near the border (`sourceAnchor`, `targetAnchor`); *Reset route* takes them away. Not for one that starts or ends on another relationship
- [x] SVG and draw.io (ArchiMate 3 shapes) export
- [x] MCP: `list_diagram_types`, `create_diagram`, `edit_diagram`
- [x] Relationships to and from relationships (such as an association to a flow): drawn
  onto its line, offered under Add relationship to and when dropped on a line, removed with it
- [x] Multiplicity at either end of a relationship
- [x] Domain letters (M, S, C, B, A, T, I) in elements' corners, turned on for the diagram
  from the toolbar (with nothing selected) or Settings' Appearance
- [x] The relationship menu grouped into Structural, Dependency, Dynamic, and Other, each kind drawn
  beside its name (44 × 14: its line, dashed `4 2.5` or dotted `1.5 2.5`, and its ends), the
  field showing the relationship as it's drawn; Access likewise. While a relationship is
  selected, the toolbar has the same two dropdowns, each showing only the line
- [x] Each kind's symbol, in its domain's colour, in the palette
- [x] Domains in the palette open and close, all closed at first, with Filter elements above
  them
- [x] Larger realization, specialization, and serving heads
- [x] Import an Open Group ArchiMate XML file: one view a diagram, several under an overview
- [x] Collapsed containers in an XML view (as BiZZdesign exports them) open a sub diagram of
  what they hold
- [x] Relationship and Access dropdowns (in Properties, and the toolbar's while one's selected)
  drawing each choice's line and ends
- [x] Symbol notation: 25 kinds can be drawn as their symbol (Display as symbol in Properties,
  or the toolbar's symbol button), in the editor, SVG, and draw.io

## C4 diagram

From [c4.md](c4.md).

- [x] One C4 type with a Context, Container, or Component sub type in Settings
- [x] Palette: Person, System, Container, Component; Boundaries (System, Container); Containers (each kind)
- [x] Add diagram on a system or container starts a container or component diagram with a boundary round it
- [x] Container types: default, website, static content, backend, service, queue, topic, store, database
- [x] Boundary types: system and container; boundaries nest
- [x] A color on every element: blue, green, orange, or red
- [x] People and systems can name their own type
- [x] Relationships with description and technology
- [x] Line thickness, a canvas that grows with what's on it, view mode, sub diagrams and links, cut/copy/paste (shared)
- [x] SVG and draw.io export
- [x] MCP: `list_diagram_types` (with subtypes), `create_diagram` and `update_diagram_details` (with `subtype`), `edit_diagram`
- [x] Structurizr's fields read, checked as the prototype does, and kept: Landscape, Deployment, and Dynamic sub types; Element and Infrastructure Node; group, deployment node, and enterprise boundaries; looks; model details; async relationships and dynamic steps; `compact` and `structurizrView`
- [x] Draw and edit them: the 19 shapes, looks (fill, border, and text colors, dashed or dotted borders, opacity), icons (in a person's or robot's circle, a boundary's corner, or above the text), compact mode, groups dashed, async relationships dotted, dynamic steps numbered and repeated, the deployment palette, the Look and Feel and Structurizr sections of the properties, the Structurizr tab and Compact in Settings, and MCP (`edit_diagram` checks them as a file would; `update_diagram_details` takes `compact` and `structurizr_view`)
- [x] Viewing or editing, the toolbar's Perspective button (on a C4 Model, while its Views tab is open) shows each element's value from the perspective chosen, fading those without it; a boundary, such as a software system drawn around its containers, shows its value too, but isn't faded; a faded element's fade leaves out what's drawn over it, which fades, or not, by its own perspectives; an arrow, with its labels, fades when an element at either end does; the perspective stays on opening the diagram an element opens, if that has it, and each diagram shows the one it was left with on going back
- [x] Auto Arrange (and MCP's `lay_out` edit): a layered layout (`hiero-core/src/auto_layout.rs`) down or across, whichever is tidier, or as the Structurizr view's automatic layout says, left alone where it would be untidier
- [x] Arrows at a slant leave from whichever side runs them through fewer elements; arrows on a side are ordered by the way they run and spread round a straight one; arrows crossing at an element trade places
- [x] Read and write Structurizr's `workspace.json` (`hiero-core/src/structurizr/`), leaving out and listing what it doesn't know, and refusing what can't be read, saying where
- [x] Import a workspace's views as a tree of diagrams (`hiero-registry/src/structurizr_import.rs`): Import Diagram takes a `workspace.json`, a `workspace.dsl` with the files it includes, or a zip of them, and asks which views, filtered views as scenes or diagrams, dynamic views as sequence or C4 diagrams, and whether to keep its layout, previewing the diagrams and what won't come over as it was; importing it again updates them. MCP: `import_structurizr`. Icons and themes on the web aren't fetched
- [x] Read and write the Structurizr DSL (`hiero-core/src/structurizr/dsl/`), as Structurizr's Java parser reads it: every case of its corpus (`hiero-core/tests/fixtures/dsl-corpus.json`) reads into the same workspace, or is refused at the same line, and every workspace written as DSL reads back the same. Import Diagram takes a `workspace.dsl`, picked with the files it includes, or in a zip, taking its layout from a `workspace.json` beside it; so does MCP's `import_structurizr`. Scripts and plugins aren't run, and documentation isn't read
- [x] Export to Structurizr (`hiero-registry/src/structurizr_export.rs`): a C4 diagram and its sub diagrams as one workspace, one model of all they draw and a view of each (dynamic C4 and sequence diagrams as dynamic views), saved by the toolbar's DSL download as Structurizr DSL, every view laid out automatically, or its JSON download as a `workspace.json`, with the layout; the message after says how many things weren't exported as drawn. Every corpus workspace imported, exported, and imported again draws the same. MCP: `export_structurizr` (dsl, json, or zip)
- [x] The C4 Model type: see `c4-model.md`. Arranging a model's deployment view, an element dropped into another deployment node is deployed there (rehomed)
- [x] Move a relationship's description and technology along its line: drag the caption, or set Label position (0–100%, with Reset) in its properties. In the file, `labelPosition`, left out on the middle (50); in Structurizr, the view's relationship `position`, read from a relationship style's `position` too. Kept in draw.io and SVG, and offered by MCP
- [x] While editing, the toolbar's formatting controls, before Download: a selected element's Color (a swatch listing Blue, Green, Orange, and Red), or a selected arrow's line style (Straight, Elbowed, Curved); on a C4 Model's view, only the line style, as its colours come from its styles. Each is one undo step. Downloads are one menu
- [x] Move either end of a selected relationship onto another element: drag the dot at its start or end (the target is outlined), or Tab to the dot and press arrow keys to step through the elements it can go to, top to bottom then left to right. It keeps its description, technology, and look, and its line style, but not corners drawn for its old ends; one undo step. MCP: `reconnect_connection`
- [x] Move either end of a selected relationship along its element's border, as a conceptual arrow's (see conceptual.md): drag the dot at its start or end near the border (`sourceAnchor`, `targetAnchor`); *Reset route* takes them away; in both exports, files, and the MCP server
- [x] Where two arrows cross, one hops over the other on a 6 px semicircle (a horizontal piece over a vertical one, else the one drawn later), on the canvas and in SVG; close crossings share one flat-topped bridge, and none come within 14 px of an arrow's ends. Two arrows that only touch where one turns, as where one leaves a trunk it shares with another, don't cross, so neither hops. draw.io: `jumpStyle=arc;jumpSize=6`
- [x] While editing with nothing selected: the toolbar's Line thickness (Thin, Medium, or Thick) before Download, each one undo step; and the Properties tab's Name and Description of the diagram, typed into at once, as Settings' are, typing in either one undo step

## Conceptual diagram

From [conceptual.md](conceptual.md).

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
- [x] Perspectives: any element but a section can have perspectives (a name, its own once, an optional value, and its badge's colour and border), added in its properties' Perspectives (Name, Value, Color, and Border); in the file, `perspectives`, as a C4 element's, whose description and link are kept but not offered. Viewing or editing, the toolbar's Perspective button (a cube, the perspective shown or None, and a chevron listing None and each perspective, beside the tag buttons and before Help) shows each element's value from the perspective chosen, on a badge on its top-right corner, with only its rounded end past the right edge, fading those without it; a domain or section shows its value too, but isn't faded. A faded element's fade leaves out what's drawn over it, such as the components an application holds: each of those fades, or not, by its own perspectives. An arrow, with its labels, fades when an element at either end does; the others stay as they are, over faded elements too. The perspective stays on opening the diagram an element opens, if that has it, and each diagram shows the one it was left with on going back. The perspective stays as viewing and editing switch. A badge without a colour is drawn in the canvas's text colour, not the accent; an element's link mark moves below its badge; and the view and a scene's framing hold the badges, so none is cut off at the edge. While editing, a badge of an element its tags hide is faint with it. While scenes are in play, nothing is faded for want of the perspective, and each badge is drawn as its element is: faint with it when a scene hides it, and fading in and out with it
- [x] Move an arrow's label and its transformation box along its line: drag either, or set Label position and Transformation position (0–100%, with Reset) in its properties. In the file, `labelPosition` (left out until moved; the label otherwise sits beside the start) and `transformationPosition` (left out on the middle, 50); kept in draw.io and SVG, and offered by MCP
- [x] While editing, the toolbar's formatting controls, before Download: a selected box's Font size (not a figure's), or a selected arrow's Type dropdown (Automated or Manual, each drawn small), Bi-directional toggle, Payload dropdown (None, E-mail, or File, each with its icon; shaded when it carries one), and line style (Straight, Elbowed, Curved), each one undo step. Downloads are one menu
- [x] Move either end of a selected arrow onto another element: drag the dot at its start or end (the target is outlined), or Tab to the dot and press arrow keys to step through the elements it can go to. It keeps its text, payload, connector, transformation, and line style, but not its corners or where it was slid to; one undo step. MCP: `reconnect_connection`
- [x] Move either end of a selected arrow along its element's border: drag the dot at its start or end near the border (`sourceAnchor`, `targetAnchor`), snapped along the nearest side; kept through line style and corner changes, and on the end not moved when the other is reconnected; *Reset route* takes them away; in both exports, files, and the MCP server
- [x] Where two arrows cross, one hops over the other on a 6 px semicircle (a horizontal piece over a vertical one, else the one drawn later), on the canvas and in SVG; close crossings share one flat-topped bridge, and none come within 14 px of an arrow's ends. Two arrows that only touch where one turns, as where one leaves a trunk it shares with another, don't cross, so neither hops. draw.io: `jumpStyle=arc;jumpSize=6`
- [x] While editing with nothing selected: the toolbar's Line thickness (Thin, Medium, or Thick) before Download, after a Color scheme dropdown (the scheme the colors are, or Custom, by its four key colors; choosing one sets every color), each one undo step; and the Properties tab's Name and Description of the diagram, typed into at once, as Settings' are, typing in either one undo step
- [x] Relationships between entities: one to one (a plain line), one to many (a dot at its target), or many to many (a dot at each end), in the properties panel, the toolbar, both exports, files, and the MCP server
- [x] Entity attributes: in the properties panel, drawn in the entity while the diagram shows them (Settings, and the toolbar while editing or, for now, viewing), growing it to fit, in both exports, files, and the MCP server (`attributes` in an entity's props, `showEntityAttributes` on update_diagram_details)

## Deployed component diagram

From [deployed-component.md](deployed-component.md).

- [x] Automatic arrangement of layers and components, including nearest-layer adoption
- [x] Component anatomy: protocol bar, bullet columns, logos, and instance oval
- [x] Characteristics bar on layers
- [x] Keyboard and drag reordering, and moving components between layers
- [x] 92-item tech stack picker with grouped, collapsible categories
- [x] Dependency colors
- [x] Per-diagram line thickness for elements, thin or thick (beyond the prototype)
- [x] While editing with nothing selected: the toolbar's Line thickness (Thin, Medium, or Thick) before Download, each one undo step; and the Properties tab's Name and Description of the diagram, typed into at once, as Settings' are, typing in either one undo step
- [x] View mode, the default when opening from the list: no palette, properties, or grid; the paper fills the window to its edges but scrolls only as far as the drawing goes (with a one-grid margin), which starts in the top-left corner; drag with any button, scroll, zoom, and export (beyond the prototype)
- [x] Path in the top bar: the diagrams the open one was reached through, from "Diagrams" on, each a link back to it; names longer than 24 characters are cut short, with the full name on hover (beyond the prototype)
- [x] Sub diagrams and links: an element can link to any other diagram, picked in its properties, or add a new one as a sub diagram of its diagram, and opens it by clicking it in view mode; many elements can link to one diagram, and removing a link keeps the diagram. Settings lists a diagram's sub diagrams and removes them when its changes are saved; the list shows them under their diagram, and deleting a diagram deletes them. A link to a deleted diagram is dead: it counts as no link, exports leave it out, and saving a version drops it. draw.io exports add linked diagrams, then any other sub diagrams, as linked pages, and .zip exports hold the sub diagrams, which import back under their parents (beyond the prototype)

## Flowchart

From [flowchart.md](flowchart.md).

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

## Conceptual - High Level diagram

From [high-level-conceptual.md](high-level-conceptual.md).

- [x] Palette: Actors, Block, Group
- [x] Groups hold blocks and other groups, and can be empty
- [x] Groups resize in 10 px half steps; blocks and actors keep whole grid sizes
- [x] A group's name at its top, or in its middle while it's empty
- [x] A color on every element: blue, green, red, yellow, or grey
- [x] A font size on every element, a group's header growing to fit it
- [x] Actors: three people, with their name and an optional description
- [x] Bold names, and an optional description on every element, a group's header growing to fit it
- [x] Solid or dashed borders
- [x] Wide arrows, one way or both
- [x] Line thickness, a canvas that grows with what's on it, view mode, sub diagrams and links, cut/copy/paste (shared)
- [x] SVG and draw.io export
- [x] Perspectives: any element can have perspectives (a name, its own once, an optional value, and its badge's colour and border), added in its properties' Perspectives (Name, Value, Color, and Border); in the file, `perspectives`, as a C4 element's, whose description and link are kept but not offered. Viewing or editing, the toolbar's Perspective button (a cube, the perspective shown or None, and a chevron listing None and each perspective, beside the tag buttons and before Help) shows each element's value from the perspective chosen, on a badge on its top-right corner, with only its rounded end past the right edge, fading those without it; a group shows its value too, but isn't faded. A faded element's fade leaves out what's drawn over it, such as the components an application holds: each of those fades, or not, by its own perspectives. An arrow, with its labels, fades when an element at either end does; the others stay as they are, over faded elements too. The perspective stays on opening the diagram an element opens, if that has it, and each diagram shows the one it was left with on going back. The perspective stays as viewing and editing switch. A badge without a colour is drawn in the canvas's text colour, not the accent; an element's link mark moves below its badge; and the view and a scene's framing hold the badges, so none is cut off at the edge. While editing, a badge of an element its tags hide is faint with it. While scenes are in play, nothing is faded for want of the perspective, and each badge is drawn as its element is: faint with it when a scene hides it, and fading in and out with it
- [x] MCP: `list_diagram_types`, `create_diagram`, `edit_diagram`
- [x] While editing, the toolbar's formatting controls, before Download: a selected element's Font size and Color, each one undo step. Downloads are one menu
- [x] Move either end of a selected arrow onto another block or group: drag the dot at its start or end (the target is outlined), or Tab to the dot and press arrow keys to step through those it can go to. It keeps its text and look; one undo step. MCP: `reconnect_connection`
- [x] While editing with nothing selected: the toolbar's Line thickness (Thin, Medium, or Thick) before Download, each one undo step; and the Properties tab's Name and Description of the diagram, typed into at once, as Settings' are, typing in either one undo step

## Physical diagram

From [physical.md](physical.md).

- [x] Starting elements on a new diagram
- [x] All 9 figures, including the 3 server variants and the database abbreviations
- [x] Zone stacking, swapping, proportional resize, and network copying zones
- [x] Figures confined to a zone's room. Arrow keys cross zone edges.
- [x] Firewall stands alone. Removing the last zone removes the network.
- [x] Zone colors outside networks
- [x] Zone firewalls on incoming arrows (beyond the prototype)
- [x] Arrows with protocol and port tags and the default rules
- [x] 12 custom colors
- [x] Per-diagram line thickness for elements, thin or thick (beyond the prototype)
- [x] View mode, the default when opening from the list: no palette, properties, or grid; the paper fills the window to its edges but scrolls only as far as the drawing goes (with a one-grid margin), which starts in the top-left corner; drag with any button, scroll, zoom, and export (beyond the prototype)
- [x] Path in the top bar: the diagrams the open one was reached through, from "Diagrams" on, each a link back to it; names longer than 24 characters are cut short, with the full name on hover (beyond the prototype)
- [x] Sub diagrams and links: an element can link to any other diagram, picked in its properties, or add a new one as a sub diagram of its diagram, and opens it by clicking it in view mode; many elements can link to one diagram, and removing a link keeps the diagram. Settings lists a diagram's sub diagrams and removes them when its changes are saved; the list shows them under their diagram, and deleting a diagram deletes them. A link to a deleted diagram is dead: it counts as no link, exports leave it out, and saving a version drops it. draw.io exports add linked diagrams, then any other sub diagrams, as linked pages, and .zip exports hold the sub diagrams, which import back under their parents (beyond the prototype)
- [x] Perspectives: any element can have perspectives (a name, its own once, an optional value, and its badge's colour and border), added in its properties' Perspectives (Name, Value, Color, and Border); in the file, `perspectives`, as a C4 element's, whose description and link are kept but not offered. Viewing or editing, the toolbar's Perspective button (a cube, the perspective shown or None, and a chevron listing None and each perspective, beside the tag buttons and before Help) shows each element's value from the perspective chosen, on a badge centred on its top-right corner, fading those without it; a network or zone shows its value too, but isn't faded. A faded element's fade leaves out what's drawn over it, such as the components an application holds: each of those fades, or not, by its own perspectives. An arrow, with its labels, fades when an element at either end does; the others stay as they are, over faded elements too. The perspective stays on opening the diagram an element opens, if that has it, and each diagram shows the one it was left with on going back. The perspective stays as viewing and editing switch. A badge without a colour is drawn in the canvas's text colour, not the accent; an element's link mark moves below its badge; and the view and a scene's framing hold the badges, so none is cut off at the edge. While editing, a badge of an element its tags hide is faint with it. While scenes are in play, nothing is faded for want of the perspective, and each badge is drawn as its element is: faint with it when a scene hides it, and fading in and out with it
- [x] Move an arrow's protocol and port tag along its line: drag it, or set Tag position (0–100%, with Reset) in its properties. In the file, `labelPosition`, left out on the middle (50); a tag moved by hand isn't shifted off a firewall. Kept in draw.io and SVG, and offered by MCP
- [x] While editing, the toolbar's formatting controls, before Download: a selected zone's Color (not a stacked one's), or a selected arrow's line style (Straight, Elbowed, Curved), each one undo step. Downloads are one menu
- [x] Move either end of a selected arrow onto another element: drag the dot at its start or end (the target is outlined), or Tab to the dot and press arrow keys to step through the elements it can go to. It keeps its protocol, port, and line style, but not corners drawn for its old ends; one undo step. MCP: `reconnect_connection`
- [x] Move either end of a selected arrow along its element's border, as a conceptual arrow's (see conceptual.md): drag the dot at its start or end near the border (`sourceAnchor`, `targetAnchor`); *Reset route* takes them away; in both exports, files, and the MCP server
- [x] Where two arrows cross, one hops over the other on a 6 px semicircle (a horizontal piece over a vertical one, else the one drawn later), on the canvas and in SVG; close crossings share one flat-topped bridge, and none come within 14 px of an arrow's ends. Two arrows that only touch where one turns, as where one leaves a trunk it shares with another, don't cross, so neither hops. draw.io: `jumpStyle=arc;jumpSize=6`
- [x] While editing with nothing selected: the toolbar's Line thickness (Thin, Medium, or Thick) before Download, each one undo step; and the Properties tab's Name and Description of the diagram, typed into at once, as Settings' are, typing in either one undo step
- [x] Icon packs: AWS, AWS Resources, AWS Groups, and Google Cloud icons, in the palette under a filter, as `icon` elements, and in the corners of networks and zones; kept in SVG and draw.io, and offered by MCP (`iconId`, `icon_packs`, and the `arch-hiero://types/physical/iconId` resource)
- [x] Overlay zones: a border and a 30% opaque fill, over other zones, holding nothing, with a toggle in the toolbar, and firewalls where arrows come in; Send backward and Bring forward for zones outside a network; networks and zones sized in 10 px steps
- [x] A zone's name's font size, and whether it's along the top or bottom, on the left, in the center, or on the right, in its properties and the toolbar

## Sequence

From [sequence.md](sequence.md).

- [x] Actors, applications, and components in a row, colored blue, green, red, or yellow with
      their lifelines
- [x] Bold names, and optional descriptions on applications and components, their boxes
      growing to fit
- [x] Calls, asynchronous messages, and returns, with text, and messages to the sender
- [x] Reorder participants by dragging, arrow keys, and buttons
- [x] Reorder messages by dragging, arrow keys, and buttons; agents with `move_connection`
- [x] Activations
- [x] SVG and draw.io export; MCP server
- [x] js-sequence-diagrams DSL: a DSL tab, edited while editing, a file upload, and a download
- [x] Notes: left of, right of, or over participants, added from the palette or a participant,
      dragged and stepped with the arrow keys, in SVG, draw.io, the DSL, and MCP
- [x] While editing, the toolbar's formatting controls, before Download: a selected participant's Color, one undo step. Downloads are one menu
- [x] Move either end of a selected message onto another participant: drag the dot at its start or end along the message to another lifeline, or Tab to the dot and press arrow keys. It keeps its text, kind, and place in time; not a note's, which sits over participants. MCP: `reconnect_connection`
- [x] While editing with nothing selected: the toolbar's Line thickness (Thin, Medium, or Thick) before Download, each one undo step; and the Properties tab's Name and Description of the diagram, typed into at once, as Settings' are, typing in either one undo step
