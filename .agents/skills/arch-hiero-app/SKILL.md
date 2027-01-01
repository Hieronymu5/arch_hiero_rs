---
name: arch-hiero-app
description: Build architecture diagrams in Arch Hiero through its local MCP server (arch-hiero-mcp) and export them as SVG, draw.io, and Structurizr. Use when the user asks for a conceptual, physical, deployed component, or C4 (system context, container, component, landscape, deployment, or dynamic) diagram, or a C4 model (a whole Structurizr workspace, its views drawn from it), made with Arch Hiero; to import or export a Structurizr workspace (DSL or JSON); or to lay out, tidy, or export a diagram.
argument-hint: "[the diagram to build, and where to save it]"
---

# Arch Hiero diagrams

Arch Hiero is a desktop app that draws these types of architecture diagram, among others. Its MCP server, `arch-hiero-mcp`, reads and edits the same SQLite database as the app, so whatever you build shows up in the app straight away, and the user can undo it there. You build a diagram with a few tool calls, check how it came out, fix it, and export it.

<!-- types: written by scripts/regen.sh, from DiagramTypeId -->
| Type | Shows | Arrows |
| --- | --- | --- |
| `conceptual` | Actors, domains, applications, the components, processes, entities, and files in them, and jobs | Labelled, with a connector (interface), manual or automated, one- or two-way |
| `deployed-component` | Components in layers, such as network zones, with protocols, tech stacks, and instance counts | None |
| `physical` | Users, servers, databases, load balancers, firewalls, gateways, storage, and icons of your own in zones and networks | Protocol and port |
| `c4` | The C4 model: people, systems, containers (websites, services, queues, databases, and more), and components, in boundaries. Its `subtype` (`context`, `container`, `component`, `landscape`, `deployment`, or `dynamic`) names the view | Relationships: dashed, with a description and technology |
| `flowchart` | The steps of a process, its decisions, starts, and ends, with optional swimlanes | Flows, with a label such as Yes or No |
| `sequence` | Participants in a row, and the messages between them in time order, with activations and notes | Messages, to another participant or the same one |
| `state` | The states a thing can be in, such as an order, with starts, ends, forks, joins, and groups laid over them | Transitions, each with its action; a state can lead to itself |
| `high-level-conceptual` | A landscape at a glance: blocks in groups, groups in groups or empty, each with its own color, font size, and border | Wide arrows, one way or both |
| `c4-model` | A whole Structurizr workspace: one model, every view drawn from it (context, each system's containers, each container's components, each environment's deployment), with no elements of its own | In its model |
| `archimate` | An enterprise architecture in ArchiMate 4: elements of its seven domains, nested to show what's part of what | ArchiMate's eleven kinds of relationship |
| `erd` | A database: tables and views, each listing its attributes with types and keys | Relationships with a cardinality (crow's foot) at each end; a table can relate to itself |
<!-- /types -->

A C4 model has no elements of its own: see `references/c4-models.md`.

## 1. Connect to the server

The tools come from an MCP server named `arch-hiero`, such as `mcp__arch-hiero__edit_diagram`. If they're missing, ask the user to add the server: the binary is `ArchHiero.app/Contents/MacOS/arch-hiero-mcp` in an installed app, or `target/release/arch-hiero-mcp` in a build of this repo (`cargo build -p hiero-mcp --release`), run over stdio. It uses the database the app last opened, read when the server starts (restart it after switching databases in the app), unless given `--db <path>` or `ARCH_HIERO_DB`.

| Tool | Use |
| --- | --- |
| `list_diagram_types` | Each type's kinds of element, with what they can contain and connect to, what their `props` can be, and under `propValues` the values of props with a fixed list. Read it rather than guessing. The `arch-hiero://types/{type}` resource has the full rules. |
| `list_diagrams`, `get_diagram` | Find a diagram, and read its elements, arrows, `revision`, and `layout`: each element's drawn `x`, `y`, `width`, and `height`. |
| `create_diagram` | `name`, `type`, and an optional `description`. A diagram's type can't be changed later. |
| `edit_diagram` | A batch of `ops` (below), applied with the type's rules, all or nothing. |
| `update_diagram_details` | The name, description, colors, or line weight (`"thin"`, `"medium"`, or `"thick"`). The canvas has no size to set: it grows with what's on it, in every direction, so elements can go anywhere, even at negative coordinates. Also the `tags` and `scenes` (see `references/tags-and-scenes.md`), each replacing the whole list. |
| `save_version`, `list_versions` | Record the diagram as a numbered version, with a short description. |
| `export_diagram` | `svg` or `drawio` (returned as text, and written to `path` if given), or `zip` (the diagram file, with its sub diagrams, to `path`: the file to give the user when they want to import it back into Arch Hiero, here or on another machine; the result lists the diagrams it holds). Add `overwrite: true` to replace a file. |
| `import_diagram` | A diagram's `.zip` (`path`), as exported, with its sub diagrams; or an Open Group ArchiMate 3 Model Exchange `.xml` (as Archi exports), or a zip of one: one view becomes an ArchiMate diagram, several a high level conceptual overview with a block opening each view. The result lists what wasn't imported as it was. |
| `import_structurizr`, `export_structurizr` | A Structurizr workspace (`path`, or its DSL or JSON as `text`) imported as C4 diagrams, or with `as_model: true` as one C4 model; a C4 diagram (with its sub diagrams) or a C4 model exported as `dsl`, `json`, or a `zip` of both. See `references/structurizr.md`. |
| `edit_c4_model`, `get_c4_model_source`, `replace_c4_model_source`, `get_c4_model_view`, `update_c4_model_view`, `export_c4_model_view`, `snapshot_c4_model` | A C4 model's own tools. See `references/c4-models.md`. |

`delete_diagram`, `revert_to_version`, and `delete_version` are destructive: use them only when the user asks. The user's diagrams live in that database, so don't touch diagrams you weren't asked about. Before changing an existing diagram, call `save_version` with a description such as "Before agent edits".

### Edits

`edit_diagram` takes `id` and `ops`, a list of edits applied in order. If one fails, none are applied, and the error says which one and why.

| `op` | Fields |
| --- | --- |
| `add_element` | `kind`, `label`, optional `description`, `parent_id`, `x`, `y`, `props`, `tags`, and `ref` |
| `update_element` | `id`, and any of `label`, `description`, `parent_id` (`""` takes it out of its container), `props` (merged; `null` clears a field), and `tags` (replacing them; `[]` takes it out of them all) |
| `move_element` | `id`, `x`, `y` |
| `resize_element` | `id`, `width`, `height` |
| `remove_element` | `id`, which also removes its arrows. A container's contents stay on the diagram, outside it, with their arrows, except a deployed component layer's, which go with it; and removing a physical network's last zone removes the network too |
| `add_connection` | `source_id`, `target_id`, optional `props`, `ref`, and on a sequence diagram `tags` |
| `update_connection` | `id`, and any of `props` (merged) and on a sequence diagram `tags` (replacing them) |
| `remove_connection` | `id` |
| `lay_out` | none: C4 only, arranges every element again, as the app's Auto Arrange does |

Give each new element a `ref`, such as `"orderEntry"`, and use it as an id in later edits of the same batch, for `parent_id`, `source_id`, and the like. The result lists the real id given to each `ref` under `created`, and includes the diagram and its `layout` afterwards. Element fields are snake case (`parent_id`); `props` are camel case (`componentType`), as `list_diagram_types` lists them.

## 2. Plan the layout before adding anything

1. Call `list_diagram_types`, then `create_diagram`. A new physical diagram already has zones and a network: read their ids from the result.
2. Sketch the diagram as rows and columns, and work out each element's `x` and `y`. Positions are the element's top-left corner, in pixels, snapped to 10 pixels, half the 20-pixel grid, so an element can be centred on another, such as a load balancer over two servers. Sizes snap to the 20-pixel grid (10 pixels for groups on high level conceptual diagrams).
3. Line elements up so arrows run straight (see below).

### How arrows attach

An arrow joins the sides of its two elements that face each other, and runs straight in the middle of where those sides overlap (less 10 pixels at each corner), or as near the middle as keeps it 40 pixels from other straight arrows on them. When the sides don't overlap, or there's no room, it goes direct, between points spread evenly along the sides: one arrow meets the middle of the side, two meet it at a third and two thirds, and so on, ordered by where their other ends are, so they don't cross.

- **One arrow between two elements in a column:** make their sides overlap, and the arrow runs straight down the middle of the overlap. Give them the same centre to run it down the middle of both.
- **Several elements above a wide one:** each arrow runs straight down from the middle of the element it comes from, as long as they're 40 pixels apart.
- **Arrows to a cloud hosted application** end on the cloud's outline, so they still run straight.
- **Arrows to and from a conceptual actor** meet it in the middle of its side instead, so they don't slide along it as it moves. They run straight out of the actor's middle while the other element's facing side reaches across it, 10 pixels clear of its corners, and at a slant otherwise. So put the actor's centre over the part of the other element it should meet.
- **`manualOffset` (conceptual arrows only)** pins an arrow straight at a position you choose (but not one to or from an actor), even close to another arrow: the arrow's x (for an arrow running up or down) or y (across) minus the source element's left (or top) edge. It's kept within where the two facing sides overlap, 10 pixels clear of their corners. For example, a job at `x` 40, 120 wide, above an application at `x` 40, 420 wide: `"manualOffset": 60` runs the arrow down the job's middle, at x 100. Set it to `null` to place the arrow automatically again.
- **`routing` and `vertices` (for a type whose reference lists them)** shape a line that can't run straight: `"routing": "elbow"` bends it at right angles, with rounded corners, and `"curved"` draws a smooth curve. `"vertices": [{"x": 300, "y": 40}]` are corners it passes through, in canvas pixels, from its start, as Structurizr's are: an elbowed line turns at them, and each end meets the side of its element facing the nearest corner. Use them to take an arrow round an element in its way rather than through it. Set `vertices` to `null` to take the corners away. `"sourceAnchor"` and `"targetAnchor"`, such as `{"side": "top", "offset": 0.25}`, pin an end on its element's border: a side, and how far along it from its top or left (0) to its bottom or right (1). The other end of a line without corners aims at it. Use them to spread several arrows along one side, or to make one leave from the side you want; set them to `null` to let the end go where it's routed.
- **A user reaching several elements:** on a conceptual diagram, draw the actor again, with the same name, above each application it uses, so every arrow runs straight down. On a physical diagram, such as one user reaching two data centres, not every arrow can be straight, so centre the user between them.

## 3. Build

Put the whole diagram, or each large part, in one `edit_diagram` batch.

- **`add_element`** with `parent_id` and `x`/`y` puts the element at that spot inside the container. A container is kept to its current size, so add it and resize it before adding what goes inside.
- **`add_element`** with only `x`/`y` puts the element in whichever container its centre lands on. Prefer giving `parent_id`. With neither, it goes at a free spot.
- Each type's rules may move what you place: positions snap to the grid, zones fill their network, and layers stack. Elements aren't kept apart, so two given the same spot overlap. Compare the `layout` in the result with your plan.
- **`resize_element`** resizes containers, and applications and other resizable kinds, keeping their top-left corner where it is.
- **`update_element`**, **`move_element`**, **`remove_element`**, and **`remove_connection`** fix things without starting over. To clear a container and what it holds, remove each element inside it as well.

## 4. Check, fix, and export

1. **Bent arrows:** from the `layout`, check that the two ends of each arrow line up (see above). Fix the ones that don't by moving an element or, on a conceptual diagram, with `manualOffset`.
2. **Look at it:** the user can see the diagram in Arch Hiero as you build it. To see it yourself, take a screenshot with the app. With `ARCH_HIERO_OPEN` set to the diagram's name and `ARCH_HIERO_SCREENSHOT` to a PNG path, it opens the diagram, saves the window, and quits:

   ```bash
   ARCH_HIERO_OPEN="Order Entry" ARCH_HIERO_SCREENSHOT=/tmp/order-entry.png \
     ARCH_HIERO_SCREENSHOT_AFTER=2 <ArchHiero.app/Contents/MacOS/arch-hiero or target/debug/arch-hiero>
   ```

   Pass the same `ARCH_HIERO_DB` as the server if it uses its own database. The window shows the top-left of the canvas at 100%, so check a large diagram in parts, or export it as SVG and render that with `rsvg-convert` if it's installed. Look for cut-off names, labels and arrows that overlap, and arrows that run through text, such as a horizontal arrow through a "×2" instance badge, which sits to the right of a figure.
3. **Shorten long names:** a figure's name gets two lines under it, about 12 characters each, so use "HTTPD Proxy" rather than "Apache HTTP Reverse Proxy". Split a deployed component's description into short lines.
4. **Save:** export SVG and draw.io with `export_diagram` and a `path` in the user's Downloads folder (its full path), or where they asked, named after the diagram, such as `physical-3-tier-web-app.svg`. If a file is already there, pick a new name rather than replace it. A conceptual or deployed component diagram's exports have a legend to the right of the drawing, lined up with its bottom. Then call `save_version` with a description of what you built, so the diagram shows as Saved. Say which arrows aren't straight and why.

Start from the example closest to what you're building, in `examples/`. For a C4 model, `examples/c4-model-shop.json` writes the model as DSL.

## References

Read only what the task needs:

- `references/types/<type>.md`: a type's kinds of element, what each holds and connects to, its props, their fixed values, and its colours. Generated from the app, so it matches `list_diagram_types`.
- `references/conventions/<type>.md`: how to lay out a good diagram of that type: conceptual, physical, deployed-component, c4, and high-level-conceptual.
- `references/c4-models.md`: C4 models, a whole Structurizr workspace kept as one diagram, and the tools that edit it.
- `references/structurizr.md`: importing and exporting Structurizr workspaces.
- `references/tags-and-scenes.md`: tags and scenes, to show a diagram a step at a time.
- `examples/`: finished diagrams of several types, as edits.
