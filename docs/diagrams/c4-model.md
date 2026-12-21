# C4 Model

**Type id:** `c4-model` · **Has arrows:** no (its relationships are in its model) · **Custom colors:** no (its workspace's styles) · **Line weight:** medium by default, set in Settings, under Appearance
**Rust code:** `hiero-core/src/structurizr/model/` (UI-free), `hiero-registry/src/c4_model.rs` and `c4_model_edit.rs`, `hiero-app/src/c4_model/` (the page)
**Reference:** the prototype's `diagrams/c4-model/` and `utils/structurizr/model-*.ts`, and <https://docs.structurizr.com>

A C4 model keeps a whole [Structurizr](https://structurizr.com) workspace, as the diagram's
`workspace` field: its model of people, software systems, containers, components, custom
elements, and deployment environments, with the relationships between them, its styles, and
where elements are in its views. It has no elements of its own (a file's `elements` must be
empty, and it has no `connections`). Its views are drawn from its model, by the C4 type's rules,
each time it's shown, so they never go stale.

A new C4 model starts with a small starter model: a user, a software system with a web
application (two components) and a database, and the relationships between them.

## The page

The model is a **tree** on the left: people, software systems with their containers and
components, custom elements, then each deployment environment with its deployment nodes and
what's deployed on them, each a button of its name over its type (and technology), outlined
when hovered and, more thickly, when chosen. Choosing what's chosen again chooses the whole
model. Beside it are
tabs, in a bar. While editing, the bar is left out, so what's edited is the tab that was
showing when Edit was pressed, and the tree shows beside the Properties only: a view being
edited has the room.

- **Views:** the views of what's chosen, as tabs of their own. The whole model's **System
  Context** shows every person, software system, and custom element; a system's **Container**
  view shows its containers in a boundary, and everything outside it; a container's
  **Component** view its components, its system's other containers, and everything outside;
  an environment's **Deployment** view everything deployed in it, its nodes drawn as boundaries.
  Relationships between what's inside systems and containers are shown between those too
  (implied, as Structurizr implies them). A system or container that holds something opens its
  view when clicked, and so, on a deployment view, does an instance of one; an instance's
  properties offer that view too (**Edit Component View**, say), to edit it. **Back** returns to
  the view each link was followed from, in turn, before it leaves the model.
- **Properties:** what's chosen in the tree, as a form.
- **DSL** and **JSON:** the model written as Structurizr DSL (with its implied relationships
  written out, as `!impliedRelationships false`), or as a `workspace.json`, coloured by syntax.
  **Copy**, the icon in its top-right corner, copies it.
- **Styles:** the workspace's element and relationship styles, by tag, in two tables: each
  tag with how many elements or relationships have it under it; for elements its shape, its
  background, border, and text colours stacked in one Color column, border line, opacity, and
  icon; for relationships their line and text colour, line, thickness, and routing; and an
  Other column, when a style sets more (stroke width, size, font size, and so on, and its
  properties), listing them.
- **Snapshots,** once there are some: the diagrams under the model, as a tree, each opened by its
  name.

Whether the views are **Compact** (names larger, descriptions left out) and their **Line
thickness** are in Settings, under Appearance, kept as the view configuration's
`archhiero.compact` and `archhiero.lineWeight` properties. Zoomed out to 50% or less, a view is
drawn compact whatever the setting; exports still follow it.

Everything is read-only until **Edit**, when what's done to the model as a whole is on the
toolbar; Save records a version, Cancel puts the model back as it
was, and Undo and Redo step through the changes, as with any diagram.

While editing:

- [x] **Views:** dragging elements arranges the view; where each element is is kept in the
  workspace's own view of the same kind and scope (its first system landscape view, its
  system's first container view, and so on), in Structurizr's units (× 1/0.55), so it comes
  back from the workspace's JSON. Elements aren't resized (their styles size them), so no
  resize handles show. A view without places is laid out automatically, and
  elements without one go below those placed. **Auto Arrange** lays it out again.
- [x] Where a relationship's caption sits along its line, dragged or set on a view, is kept in
  that view's relationship `position`, left out when it's the relationship style's own (the
  middle unless the style says).
- [x] A relationship's line style and corners, edited on a view, are kept in that view's
  relationship `routing` (left out when it's the relationship style's own) and `vertices`, in
  Structurizr's units, an implied relationship's too. A view given corners keeps its elements'
  places and stops laying itself out, so the corners stay beside them.
- [x] A relationship selected on a view being edited, a deployment view's too, shows its Line
  style (Straight, Elbowed, or Curved) under its properties, with Reset route while it has
  corners; on a deployment view, a relationship copied onto instances keeps its own.
- [x] A relationship's start or end dragged onto another element on a view being edited (or
  stepped there with arrow keys) moves it in the model, keeping its id, description,
  technology, tags, properties, and each view's line style and caption place, but not corners
  drawn for its old ends; what it implies, and its copies on instances, are made again for its
  new ends. One implied or copied from another is refused, with why. MCP:
  `reconnect_relationship`.
- [x] While editing with nothing selected: the toolbar's Line thickness (Thin, Medium, or Thick) before Download, kept in the workspace as Settings' is, each one undo step; and a view's Properties tab's Name and Description of the diagram, typed into at once, as Settings' are, typing in either one undo step
- [x] The palette offers what the view can add to the model: on the context, people, software
  systems, and elements, at the model's top; on a container view, containers, in the system the
  view's of (or the system boundary it's dropped in); on a component view, components, in the
  container; on a deployment view, a deployment node (a boundary) at the environment's top or
  in a node, an infrastructure node in a node, and an instance in a node (of the model's first
  container, changed in its properties). A container's kind, such as a database, is a tag, given
  in its Look.
- [x] While editing, the canvas's sidebar has two tabs, **Elements** (the palette) and
  **Properties**, as every editor's has; selecting something in the view turns it to the
  Properties: an element's (the model's form, as on the Properties tab) with its **Look and Feel** under
  them, the shape style and the colour style it takes, from the workspace's styles, each by the
  tag it's given (shown only when the workspace has such styles); or a relationship's. The view's
  name follows the diagram's in the header, rather than above the view.
- [x] Drawing a relationship adds it to the model, with those it implies, and its copies on
  instances deployed of its ends in the same environment and deployment group, as Structurizr
  makes them. Structurizr allows one relationship each way between two elements for each
  description.
- [x] Typing an element's name, description, or technology changes the model's; a name taken by
  another element of the same type in the same place is refused.
- [x] Deleting an element deletes it from the model, with what it holds, its relationships, and
  the instances deployed of it, and takes it out of every view. On a deployment view, deleting a
  relationship copied onto instances hides it from that view (`archhiero.hiddenRelationships`);
  **Show Hidden** shows everything hidden again. The properties are headed by what's selected
  (its type, or the relationship's ends) with what takes it out beside it: **Delete from
  Model**; **Remove from Environment** for an instance; on a deployment view, **Remove** for
  its nodes and own relationships, and **Hide from Diagram** for a relationship copied onto
  instances; and **Delete Environment** for an environment.
- [x] Dropping a deployment node, infrastructure node, or instance with its centre on another
  node moves it there, though it doesn't fit yet: the node grows to hold it (an instance is
  numbered after those of the same thing there). Dragged out of its own node, it stays in it
  until it's clear of it.
- [x] **Properties:** on the toolbar, Add Person, Add Software System, Add Element, and Add
  Environment (with its
  first deployment node, as Structurizr keeps an environment only as a name on its nodes); an
  element's name, description, technology or type line, group, tags, link, and properties;
  what it holds (Add Container, Add Component, Add Deployment Node, Add Infrastructure Node,
  Add Instance); its relationships, each with its description, technology, and interaction
  style, and Add Relationship; an instance's **Instance of**; an environment's name,
  and Duplicate.
- [x] **DSL** and **JSON**, on the toolbar: **Apply** replaces the model with what's typed,
  **Undo Changes** puts back what was typed, and **Upload File** replaces the model with a
  `workspace.dsl` (with the files it includes), a `workspace.json`, or a zip; where elements are
  is kept from the model it replaces, for views of the same keys. What reading it left out is
  listed.
- [x] **Styles:** on the toolbar, Load Default Styles (shapes for the usual containers, and
  colours by tag) and Remove All Styles; adding a style for a tag, its shape, colours (each a
  swatch that opens a picker beside its hex code, which can be typed: `#rgb` or `#rrggbb`, with or
  without the `#`; empty unsets it), border, opacity (0 to 100%, where 100% leaves it unset), and
  icon (Upload… a PNG, JPEG, GIF, WebP, or SVG image, kept as a data URI of at most 60000
  characters, or Clear it), and a relationship style's colour, line (solid, dashed, or dotted),
  thickness, and routing. Viewing, the
  tables show each value as text at full strength (swatches beside hex codes, the icon, a dash
  for what's unset), with no Remove buttons.

## Exports and snapshots

- [x] **SVG:** the view showing. **draw.io:** every view, a page each, systems and containers
  linking to their views' pages. **DSL** and **JSON:** the workspace as Structurizr DSL or as
  a `workspace.json`, with the layout, as the DSL and JSON tabs show it. **Diagram file (.zip):** the
  C4 model, workspace and all.
- [x] **Snapshot** (while viewing): each view, as it's drawn now, saved as a C4 diagram of its
  own, in a tree of sub diagrams under the model, its context view at the top named
  "System Context View: <model> (snapshot <day>)", each system or container linking to its
  view's diagram. Snapshots are copies, listed on the Snapshots tab and in Settings' Sub
  Diagrams.
- [x] **Import:** Import Diagram's Structurizr dialog offers **One C4 Model** besides C4 diagrams;
  importing the same workspace again updates the same model (its id comes from the workspace).

## Agents (MCP)

`create_diagram` with type `c4-model` starts one with the starter model; `get_diagram`,
`export_diagram` (zip), and `import_diagram` treat it as any diagram. Its own tools:
`edit_c4_model` (batches of model edits, all or nothing, with refs), `get_c4_model_source` and
`replace_c4_model_source` (DSL or JSON), `get_c4_model_view` (the views, or one as drawn, by
model id), `update_c4_model_view` (places, or Auto Arrange), `export_c4_model_view` (SVG or
draw.io), and `snapshot_c4_model`. `export_structurizr` exports a C4 model's workspace, and
`import_structurizr` with `as_model` imports one.
