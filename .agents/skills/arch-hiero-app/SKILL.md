---
name: arch-hiero-app
description: Build architecture diagrams in Arch Hiero through its local MCP server (arch-hiero-mcp) and export them as SVG, draw.io, and Structurizr. Use when the user asks for a conceptual, physical, deployed component, or C4 (system context, container, component, landscape, deployment, or dynamic) diagram, or a C4 model (a whole Structurizr workspace, its views drawn from it), made with Arch Hiero; to import or export a Structurizr workspace (DSL or JSON); or to lay out, tidy, or export a diagram.
argument-hint: "[the diagram to build, and where to save it]"
---

# Arch Hiero diagrams

Arch Hiero is a desktop app that draws these types of architecture diagram, among others. Its MCP server, `arch-hiero-mcp`, reads and edits the same SQLite database as the app, so whatever you build shows up in the app straight away, and the user can undo it there. You build a diagram with a few tool calls, check how it came out, fix it, and export it.

| Type | Shows | Arrows |
| --- | --- | --- |
| `conceptual` | Actors, domains, applications, the components, processes, entities, and files in them, and jobs | Labelled, with a connector (interface), manual or automated, one- or two-way |
| `physical` | Users, servers, databases, load balancers, firewalls, gateways, and storage in zones and networks | Protocol and port |
| `deployed-component` | Components in layers, such as network zones, with protocols and tech stacks | None |
| `c4` | The C4 model: people, systems, containers (websites, services, queues, databases, and more), and components, in boundaries. Its `subtype` (`context`, `container`, `component`, `landscape`, `deployment`, or `dynamic`) names the view | Relationships: dashed, with a description and technology |
| `c4-model` | A whole Structurizr workspace: one model, every view drawn from it (context, each system's containers, each container's components, each environment's deployment). No elements of its own: see C4 models, below | In its model |
| `high-level-conceptual` | A landscape at a glance: blocks in groups, groups in groups or empty, each with its own color, font size, and border | Wide arrows, one way or both |

## 1. Connect to the server

The tools come from an MCP server named `arch-hiero`, such as `mcp__arch-hiero__edit_diagram`. If they're missing, ask the user to add the server: the binary is `ArchHiero.app/Contents/MacOS/arch-hiero-mcp` in an installed app, or `target/release/arch-hiero-mcp` in a build of this repo (`cargo build -p hiero-mcp --release`), run over stdio. It uses the database the app last opened, read when the server starts (restart it after switching databases in the app), unless given `--db <path>` or `ARCH_HIERO_DB`.

| Tool | Use |
| --- | --- |
| `list_diagram_types` | Each type's kinds of element, with what they can contain and connect to, what their `props` can be, and under `propValues` the values of props with a fixed list. Read it rather than guessing. The `arch-hiero://types/{type}` resource has the full rules. |
| `list_diagrams`, `get_diagram` | Find a diagram, and read its elements, arrows, `revision`, and `layout`: each element's drawn `x`, `y`, `width`, and `height`. |
| `create_diagram` | `name`, `type`, and an optional `description`. A diagram's type can't be changed later. |
| `edit_diagram` | A batch of `ops` (below), applied with the type's rules, all or nothing. |
| `update_diagram_details` | The name, description, colors, or line weight (`"thin"`, `"medium"`, or `"thick"`). The canvas has no size to set: it grows with what's on it, in every direction, so elements can go anywhere, even at negative coordinates. Also the `tags` and `scenes` (see Tags and scenes, below), each replacing the whole list. |
| `save_version`, `list_versions` | Record the diagram as a numbered version, with a short description. |
| `export_diagram` | `svg` or `drawio` (returned as text, and written to `path` if given), or `zip` (the diagram file, with its sub diagrams, to `path`: the file to give the user when they want to import it back into Arch Hiero, here or on another machine; the result lists the diagrams it holds). Add `overwrite: true` to replace a file. |
| `import_diagram` | A diagram's `.zip` (`path`), as exported, with its sub diagrams; or an Open Group ArchiMate 3 Model Exchange `.xml` (as Archi exports), or a zip of one: one view becomes an ArchiMate diagram, several a high level conceptual overview with a block opening each view. The result lists what wasn't imported as it was. |
| `import_structurizr`, `export_structurizr` | A Structurizr workspace (`path`, or its DSL or JSON as `text`) imported as C4 diagrams, or with `as_model: true` as one C4 model; a C4 diagram (with its sub diagrams) or a C4 model exported as `dsl`, `json`, or a `zip` of both. See Structurizr, below. |
| `edit_c4_model`, `get_c4_model_source`, `replace_c4_model_source`, `get_c4_model_view`, `update_c4_model_view`, `export_c4_model_view`, `snapshot_c4_model` | A C4 model's own tools. See C4 models, below. |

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
- **`routing` and `vertices` (conceptual, physical, C4, flowchart, and ArchiMate arrows)** shape a line that can't run straight: `"routing": "elbow"` bends it at right angles, with rounded corners, and `"curved"` draws a smooth curve. `"vertices": [{"x": 300, "y": 40}]` are corners it passes through, in canvas pixels, from its start, as Structurizr's are: an elbowed line turns at them, and each end meets the side of its element facing the nearest corner. Use them to take an arrow round an element in its way rather than through it. Set `vertices` to `null` to take the corners away. `"sourceAnchor"` and `"targetAnchor"`, such as `{"side": "top", "offset": 0.25}`, pin an end on its element's border: a side, and how far along it from its top or left (0) to its bottom or right (1). The other end of a line without corners aims at it. Use them to spread several arrows along one side, or to make one leave from the side you want; set them to `null` to let the end go where it's routed. ArchiMate arrows take them too, but sequence, deployed component, and high-level arrows don't.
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
4. **Save:** export SVG and draw.io with `export_diagram` and a `path` where the user asked, named after the diagram, such as `physical-3-tier-web-app.svg`. A conceptual or deployed component diagram's exports have a legend to the right of the drawing, lined up with its bottom. Then call `save_version` with a description of what you built, so the diagram shows as Saved. Say which arrows aren't straight and why.

Start from the example closest to what you're building, in `examples/`. For a C4 model, `examples/c4-model-shop.json` writes the model as DSL.

## C4 models

A C4 model (`c4-model`) keeps one model and draws every view from it, so a system renamed or a
relationship added shows on every view at once, and it exports to Structurizr whole. Prefer it
to separate C4 diagrams when the user wants the whole architecture, several levels, deployment,
or Structurizr; use `c4` diagrams for a one-off picture laid out by hand.

1. **Start it:** `create_diagram` with `type: "c4-model"` (it starts with a small starter model),
   or `import_structurizr` with `as_model: true` for a workspace the user has.
2. **Write the model as DSL:** for a model built from scratch, the quickest way is a whole
   Structurizr `workspace.dsl` given to `replace_c4_model_source` (`keep_layout` keeps where
   elements are in views of the same keys). It's read as Structurizr 6.2 reads it, and a
   mistake is named with its line. Give elements identifiers and relationships descriptions
   that read as sentences, tag containers by their shape (`tags "Database"`) and call
   `edit_c4_model` with `load_default_styles` to draw them so. A DSL can't include other files
   here, and nothing is fetched from the web.
3. **Change it:** `edit_c4_model` takes a batch of `ops`, all or nothing, as `edit_diagram` does,
   with `ref`s and `"$name"`: `add_element` (`type` `person`, `softwareSystem`, `container`,
   `component`, or `element`, with `parent_id` for a container's system or a component's
   container), `update_element`, `add_relationship` (one between what's inside systems or
   containers implies one between those too, and is copied onto their deployed instances),
   `update_relationship`, `delete` (elements with what they hold, and relationships),
   environments (`add_environment`, `rename_environment`, `duplicate_environment`,
   `delete_environment`), deployment (`add_deployment_node`, `add_infrastructure_node`,
   `add_instance`, `move_deployment`, `set_instance_of`, `hide_in_deployment`,
   `show_all_in_deployment`), and looks (`set_style`, `load_default_styles`, `set_display` for
   `compact` and `line_weight`). Ids are the model's, as `get_c4_model_source` (`json`) and
   `get_c4_model_view` give them.
4. **Check the views:** `get_c4_model_view` without `view` lists them by key (`context`,
   `container-<system id>`, `component-<container id>`, `deployment-<environment>`); with a key
   it gives the view as drawn: each element by model id, with where it's laid out, and each
   relationship, implied ones marked. Views without places are laid out automatically.
5. **Arrange:** `update_c4_model_view` with `lay_out: true` lays a view out again, and `places`
   (by model id, in the view's pixels) moves elements; positions are kept in the workspace, as
   Structurizr keeps them. Look at a view in the app with `ARCH_HIERO_OPEN` set to the model's
   name and `ARCH_HIERO_SELECT` to an element's name, which shows its most detailed view.
6. **Export and keep:** `export_c4_model_view` gives one view as SVG or every view as one draw.io
   file, `export_structurizr` the workspace, and `snapshot_c4_model` saves each view, as drawn
   now, as a C4 diagram under the model. Then `save_version`.

## Structurizr

- **Import:** `import_structurizr` takes a `workspace.dsl` (with the files it includes, from a
  zip or beside it), a `workspace.json`, or a zip, by `path`, or the DSL or JSON as `text`.
  Without `as_model`, each view becomes a C4 diagram in a tree: the landscape at the top,
  context diagrams under it, container and component diagrams under those, which the elements
  that open them link to; `views` picks which, `filtered` makes filtered views `"scenes"` (the
  default) or `"diagrams"`, `dynamic` makes dynamic views `"sequence"` diagrams (the default) or
  `"c4"` diagrams with numbered steps, and `layout` keeps the workspace's `"json"` positions
  (the default) or lays out `"auto"`. Importing the same workspace again updates what it made,
  unless `copies: true`. The result's `report` says what didn't come over as it was.
- **Export:** `export_structurizr` exports a C4 diagram with every diagram under it as one
  model, a view each (sequence diagrams as dynamic views), or a C4 model's workspace: `dsl`
  (every view laid out automatically) or `json` as text, or `zip` (both, the DSL headed by what
  wasn't exported as drawn, the JSON holding the layout) to `path`. Elements on several
  diagrams with the same `modelId`, or the same kind and name in the same place, are one
  element. Structurizr Lite reads the zip's DSL and takes the layout from its JSON.

## Tags and scenes

Tags group elements, and scenes walk through them while viewing: each scene shows its tags' elements and draws the rest faint. Viewing opens on the last scene, and Play steps through them from the first. For a diagram told in stages, such as phases or the steps of a journey:

1. Add a scene for each stage with `update_diagram_details`' `scenes`, each `{"name": "Explore"}` with no `tags`: each gets a tag of its own, named after it. `scenes` replaces the whole list, so give the ones already there too, with their ids.
2. Put each stage's elements in its tag with `edit_diagram`'s `update_element` and `tags`. Elements in no tag show in every scene, so leave out what every stage shares, such as the system they're all about.
3. Add a last scene that shows every tag, named after the whole diagram, so viewing opens on all of it and playing builds up to it.

`get_diagram`'s diagram lists the tags and scenes, with the tags each scene shows; each element lists the tags it's in. A tag or scene is named by its name or id.

On a sequence diagram, tags hold messages, not participants, which always show: give the messages `tags` with `add_connection` or `update_connection`. For a flow told a message at a time, give each message a tag, and add a scene per message that shows its tag and those before it.

## Conventions by diagram type

### Conceptual

- Put actors and downstream systems (those that take the central application's data, such as a data lake fed by an extract job) on top, the central application in the middle, and upstream systems (those it gets data from, such as an inventory API it calls) below.
- Lay out the story left to right in the order things happen, where there's an order. Put the applications in a flow side by side, the first one on the left. In a row of elements above or below an application, put what happens first on the left, such as the user entering a request to the left of the data lake the application later exports that request to.
- Make the central application only as wide as the dependencies above or below it span, and run arrows vertically.
- An `actor` is a person, or a bot with `"agent": true`. Give it `"group": true` for a team or a group, such as a sales team or a swarm of agents: it's drawn as three people, or three bots, one in front of two, in the same 120 × 80 area, so its arrows attach as one actor's do.
- When one actor uses several applications, such as a user who asks Claude Code for a diagram and then views it in Arch Hiero, add a separate `actor` with the same `label` above each application rather than one actor with angled arrows to all of them.
- Put what's inside an application with `parent_id`: components, processes, entities, and files. A `component` with `"componentType": "database"` is drawn as a cylinder, and `"storage"` as a stack of drives, each 120 × 80 with the name underneath, and then it can't hold anything. A `file` is data kept as a file, such as an export or a CSV: a page with a folded corner, 120 × 80, in the data color. Processes, entities, and files take arrows from actors, applications, components, jobs, and processes; files don't start them, and entities connect only to other entities, in relationships with an `entityRelation` of `"one-to-many"` (a dot at the target) or `"many-to-many"` (a dot at each end), or none for one to one (a plain line). An entity can list its fields as `"attributes": [{"name": "id", "type": "uuid", "required": true}, {"name": "note", "type": "string"}]` in its props; they're drawn in it, under its name, only while the diagram's `showEntityAttributes` is on (`update_diagram_details`), the entity growing to fit them. Actors take arrows from other actors, applications, components, jobs, and processes, such as a system that sends someone a report. An application's header is 60 tall with a description under its name, and 40 without one; a larger name makes it taller. An arrow from above to something inside an application crosses the header, whose text is centred, so put that thing to one side, such as the right third of the application.
- A `domain` can have a `description` under its name: wrapped across the domain to at most three lines, in a smaller font (down to 8 px) when it needs more, and never cut short. Its name band grows by about 20 pixels for each line, and the applications it holds move down with it.
- Give each arrow to an application its interface as `connector`, such as `Web`, `REST API`, or `JDBC`, and a short `label`. On an actor's arrow to a process in an application or component, the connector is drawn where the arrow crosses into that application or component, and the arrow runs on to the process.
- Use `"mode": "manual"` (dashed) for something a person does, and `"bidirectional": true` when data comes back, such as a job pulling data.
- Use a `job` for scheduled work, such as an extract. It can have arrows to actors, applications, components, processes, entities, and files.

### Physical

- A new diagram has an **End User** zone at the top and an **Intranet** network with **Perimeter**, **Business**, and **Restricted** zones stacked in it. Rename the network for a data centre, and add a `network` beside it for each other one. A new network copies the existing one's zones and their sizes. The End User zone widens to span the networks.
- Zones stack top to bottom in their network and span its width; only their height changes. A zone 200 tall holds one row of figures. Make it 320 tall to stack two, such as a load balancer above the servers behind it.
- Figures are 120 × 100. Give a tier's figures the same `x` for vertical arrows.
- Use `instanceCount` for a cluster of identical servers, which draws one figure with "×4" beside it. Use separate figures when the copies play different roles, such as a primary and a replica.
- `serverType` is `virtual-machine` or `container`, or omitted for a physical server. `databaseType` sets the database's logo and its arrows' usual port.
- Give arrows a `protocol` and `port`, such as `HTTPS` and `443`.

### Deployed component

- Add layers in order from top to bottom, such as End User, Perimeter, Business, and Restricted zones. Their `characteristics`, such as "Internet facing" or "Behind firewall", are drawn across their top.
- Add components to a layer with `parent_id`, in order from left to right. Layers and components size themselves, so positions and `resize_element` only set the order.
- Each line of a component's description is a one-line bullet, so keep lines short and use several.
- `dependency` is `internal` (yellow) or `external` (red, such as a third-party identity provider), or omitted for a core component (green).
- `protocols` are drawn across the top of a component, and `techStack` as logos along the bottom. The `techStack` ids, such as `springboot`, `angular`, and `mysql`, are listed under `propValues.techStack` in `list_diagram_types`, grouped by category. An edit with any other id is refused.

### C4

- Follow the C4 model: a context diagram (`"subtype"` left out) shows the one system in scope with the people and systems around it; a container diagram (`"subtype": "container"`) opens that system; a component diagram (`"subtype": "component"`) opens one container. Set the subtype with `create_diagram` or `update_diagram_details`; it only names the diagram, as every level has the same five kinds. Link the levels with `subDiagramId` so each element opens the next.
- The kinds are `person`, `system`, `container`, `component`, and `boundary`. A container's `containerType` sets its shape: `web-application` (a browser window), `static-content` (a folder), `backend` (a box with a prompt), `service` (a hexagon), `queue` or `topic` (a cylinder on its side), `store` (a bucket), or `database` (a cylinder); leave it out for a plain box.
- Put people at the top, the system in scope (or its boundary) in the middle, and the systems it depends on below or to the right. Every element takes a `color`: leave it out for blue, the system in scope and what's in it; use `"orange"` for the organisation's other systems, `"red"` for ones outside it, and `"green"` for anything else worth setting apart.
- A person is a box holding its name, `[Person]` (or its own `typeName`, such as "Customer"), and description, with its head and shoulders in a circle on the top edge, 200 × 160. Its text fits two lines of description. A system can name its type too, such as "External System". Everything else is 240 wide (140 tall for systems and components, 160 for containers) with its name, type, and description inside, so keep descriptions to a sentence; a service is 200 × 160, and a queue or topic 240 × 120.
- Draw each microservice as a `service` container beside the `database` container it owns, such as "Orders API" reading and writing "Orders database".
- Model each message queue or topic as its own `queue` or `topic` container, not the message bus as one. Put publishers on its left with "Publishes messages to" and subscribers on its right pointing back at it with "Subscribes to messages from". For a simple point-to-point coupling you can instead leave the queue out and set the relationship's `technology` to `via Queue X`.
- Put containers in a `boundary` round their system, and components in a `boundary` with `"boundaryType": "container"`, with `parent_id`; a container boundary can sit inside its system's. Boundaries keep 60 pixels at their bottom for their name and description, and take no arrows.
- Structurizr's views have their own sub types: `landscape` (the whole enterprise), `deployment` (kinds `infrastructure-node`, and boundaries with `"boundaryType": "deployment-node"` holding instances of the systems and containers deployed on them, with `technology` and `instanceCount`), and `dynamic` (relationships numbered by `order`, such as `"2.1"`, with `"kind": "return"` for an answer). Any diagram can also have `element` (a custom element, with its own `typeName`), boundaries of `"boundaryType": "group"` or `"enterprise"`, `"kind": "async"` relationships (dotted), and its own look (`c4Shape`, `fillColor`, `strokeColor`, `fontColor`, `borderStyle`, `opacity`, `icon`); `list_diagram_types` lists them. `update_diagram_details` sets `compact` (names larger, descriptions left out) and `structurizr_view` (its key, scope, environment, and automatic layout when exported).
- `{"op": "lay_out"}` arranges every element again, as Auto Arrange does, so relationships run one way and cross least, with boundaries sized to fit. Use it after adding many elements, then fix what's left by hand.
- Give every relationship a `description` that reads as a sentence from source to target, such as "Makes API requests to", and on container and component diagrams a `technology`, such as `JSON/HTTPS`. The text sits on the middle of the arrow, so leave about 120 pixels between elements it joins.

### High level conceptual

- Kinds are `block` (160 × 80: an application, a concept, a chapter, or anything else, with an optional `description` under its name; it was called `application` before, which is still accepted), `actors` (people, such as stakeholders or a team: three person figures with the name and an optional `description` under them, 160 × 120), and `group` (400 × 240), which holds blocks, actors, and other groups with `parent_id`, or nothing, as a boundary. A group grows to hold what's in it; its name sits on one line across its top while it holds something, and in its middle while it's empty. A group can have a `description` too: in its header, wrapped across the group to at most three lines, in a smaller font (down to 8 px) when it needs more, and never cut short; the header grows by about 20 pixels for each line, and what the group holds moves down with it. In an empty group, it's wrapped under the name and gets smaller until it fits.
- Every element has a `color` (blue, green, red, yellow, or grey; a block is blue and a group grey unless set), a `fontSize` (a whole number from 8 to 48; 14 for a block, 16 for a group, whose header grows to fit it), and `dashed` for a dashed border (not on actors, which have none).
- Arrows are wide block arrows between any two elements, except a group and anything in it. Give `twoWay` for a head at each end. They run straight where the two elements' facing sides overlap, so line elements up, and leave 80 pixels or more between them for the arrow to show.
