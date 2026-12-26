# Architecture

The detailed rules behind AGENTS.md's short list: how the crates depend on each other, how
diagrams are stored, and how saving and history work. `docs/code-map.md` says where each
topic's code is.

## Layout

```
Cargo.toml                 workspace: shared deps, lints, profiles
crates/
  hiero-core/              UI-free: geometry, model, the editing engine (`engine.rs`, the
                           `DiagramType` trait), layout, arrow routing and styling, scenes,
                           SVG and draw.io export, the .zip file format, history and hashing,
                           text measurement with the bundled Inter font, and the layered
                           auto-layout
  hiero-structurizr/       UI-free: Structurizr workspaces, JSON format, DSL parser/writer,
                           and workspace model edits and views
  hiero-store/             SQLite: diagrams, elements, connections, versions; migrations
  hiero-editor/            egui: scene painter, canvas, palette, interaction, `DiagramView`
  diagrams/
    hiero-conceptual/      model.rs, rules.rs, scene.rs, drawio.rs, arrows.rs (UI-free) + ui.rs
    hiero-physical/        model.rs, rules.rs (networks and zones), scene.rs, drawio.rs + ui.rs
    hiero-deployed/        model.rs, layout.rs, rules.rs, scene.rs, drawio.rs,
                           tech_stack(_data).rs + assets/tech/*.png (generated) + ui.rs
    hiero-c4/              the C4 type (context, container, and component diagrams as its
                           sub types): model.rs, rules.rs, scene.rs, drawio.rs (UI-free) + ui.rs;
                           its shapes are in hiero-core's c4.rs
    hiero-flowchart/       model.rs, rules.rs, scene.rs, drawio.rs (UI-free) + ui.rs; its shapes
                           are in hiero-core's flowchart.rs
    hiero-sequence/        model.rs, rules.rs, timeline.rs (lifelines, activations, and
                           message places), scene.rs, drawio.rs (UI-free) + ui.rs
    hiero-high-level/      the Conceptual - High Level type: model.rs, rules.rs, scene.rs,
                           drawio.rs (UI-free) + ui.rs
    hiero-archimate/       the ArchiMate 4 type: model.rs, rules.rs, scene.rs, drawio.rs
                           (UI-free) + ui.rs; its shapes are in hiero-core's archimate.rs
    hiero-erd/             the Entity Relationship type: model.rs, rules.rs, scene.rs, drawio.rs
                           (UI-free) + ui.rs; its tables and crow's feet are in hiero-core's
                           table.rs and crows_foot.rs
  hiero-registry/          UI-free table of types (`TypeOps`) and agent edits (`EditOp`); the
                           C4 Model type (`c4_model.rs`, `c4_model_edit.rs`), which has no crate
                           of its own: its views are drawn by the C4 type, so it lives here, its
                           workspace logic in `hiero-structurizr`, and its page in hiero-app's
                           `c4_model/`
  hiero-app/               the GUI binary `arch-hiero`: pages, store thread, dev hooks
  hiero-mcp/               the MCP server binary `arch-hiero-mcp` (stdio)
scripts/
  run.sh                   runs the app, first cleaning target/ when it's over 10 GB
  bundle-macos.sh          builds target/bundle/ArchHiero.app with both binaries
  extract-tech-stack.py    regenerates the tech stack from the prototype
  render.sh                draws a diagram file as SVG and PNG, without the app
  shot.sh                  a screenshot of the app on a fresh scratch database
  check.sh                 every CI check, printing only failures
  regen.sh                 regenerates agent type references, MCP tools.json, and/or goldens
  prototype-changes.sh     the prototype's commits since docs/prototype-sync.md
tools/arch-diagrams/       generates this app's own architecture as an Arch Hiero diagram zip
docs/                      each diagram type's spec
```

## Specs

This app is a rewrite of the Angular prototype in `../arch_hiero`, with diagrams stored in
SQLite. `docs/prototype-sync.md` names the last prototype commit ported, and
`scripts/prototype-changes.sh` lists the ones since. Read this before working on diagrams:

- `docs/diagrams/{conceptual,physical,deployed-component}.md`: the feature spec and parity
  checklist for each diagram type (its finished items are in `docs/diagrams/done.md`).
- `docs/diagrams/c4.md`: the C4 type, which is new in this app (the prototype has none),
  following <https://c4model.com>.
- `docs/diagrams/flowchart.md`: the Flowchart type, also new, with optional swimlanes.
- `docs/diagrams/sequence.md`: the Sequence type, also new: participants in a row, and
  messages in time order.
- `docs/diagrams/high-level-conceptual.md`: the Conceptual - High Level type, also new:
  blocks in groups (which nest), and wide arrows between them.
- `docs/diagrams/archimate.md`: the ArchiMate 4 type, ported from the prototype: elements of
  its seven domains, nested, and its eleven kinds of relationship.
- `docs/diagrams/erd.md`: the Entity Relationship type, ported from the prototype: tables and
  views with their attributes and keys, and relationships with crow's feet.
- `docs/diagrams/c4-model.md`: the C4 Model type, also new: a whole Structurizr workspace kept in
  its `workspace` field, its views drawn from its model.
- `docs/structurizr.md`: importing Structurizr workspaces and exporting to them.
- `docs/tags-and-scenes.md`: tags (named sets of elements shown or hidden together) and scenes
  (views of some tags, stepped through while viewing), for every type.

## Crate boundaries and data

Crate boundaries:

- `hiero-core` (UI-free shared model, layout, routing, scene, exports, file format) ←
  `hiero-store` (SQLite) and `hiero-editor` (generic egui engine) ← `diagrams/hiero-*` (one
  crate per diagram type) ← `hiero-app`.
- **Diagram crates never depend on each other.** When a second type needs some code, move it
  down into `hiero-core` (UI-free) or `hiero-editor` (egui).
- In a diagram crate, only the `ui` module may use `egui`. The model, rules, scene, and draw.io
  code stay UI-free and unit-tested.
- `hiero-store` knows nothing about specific diagram types. Type-specific fields go in the JSON
  `props` columns, defined by each type's `Props` struct (flattened into the element's JSON
  next to its fieldless `Kind` enum). Keep that JSON the same as the prototype's (camelCase,
  kebab-case kind tags), so prototype `.zip` files import unchanged. A type's own diagram-level
  fields, such as a C4 diagram's `structurizrView`, go in the diagram's `fields` JSON column,
  named by `DiagramTypeId::diagram_fields` and checked by the type's `check_file_diagram`.
- Diagram crates put `ui` (and their `hiero-editor` dependency) behind a default `ui` feature.
  `hiero-registry` and the MCP server use them with `default-features = false`.
  `cargo tree -p hiero-mcp -i egui` must find nothing.
- **One SQLite database** is shared by the GUI (`arch-hiero`) and the local MCP server
  (`arch-hiero-mcp`, stdio). Every write checks `revision` for conflicts.
  Diagrams move between machines only as zipped JSON (`.zip` holding `diagram.json`, and
  each sub diagram in `sub-diagrams/<id>.json` with its `parentId`, parents first).
  Exporting the current diagram includes its sub diagrams; a saved version's comes alone.
- MCP edits must go through `hiero-registry`, so each type's rules apply. Never write element
  rows directly from `hiero-mcp`. When you add or change a feature, update the matching MCP tool
  and its schema too, and the type's `PROPS_DOC` (in its `model.rs`): `props_doc_tests.rs` fails
  while a props field is missing from it.
- A diagram's **type is fixed at creation**. Never add a code path that changes it. The
  database enforces this with a trigger.
- A type can have **sub types** (`DiagramTypeId::subtypes`), such as a C4 diagram's level:
  context, container, or component. Unlike the type, a diagram's sub type can be changed in
  Settings; it only names the diagram ("C4 - Container"). It's stored like the line weight:
  left out at the type's first, and part of versions and the content hash.
- **Sub diagrams and links:** an element links to (opens) at most one diagram through
  `subDiagramId` in its props; any number of elements, in any diagrams, can link to the same
  one. Links never create, delete, or re-parent diagrams. A diagram added from an element is a
  *sub diagram*: `diagrams.parent_diagram_id` is set once, when it's created
  (`Store::create_under`), and deleting a diagram cascades to its sub diagrams. A link to a
  diagram that no longer exists is *dead*: treat it as no link, leave it out of exports, and
  drop it when a version is saved (`Store::save_version` does this).
- No usernames anywhere: records carry dates only.
- **Two kinds of save:** every change autosaves to the current record. A diagram is viewed
  until Edit is pressed (Back, Edit, Export, History); while editing, Save and Cancel end it
  (Save, Cancel, Settings, Undo, Redo). Settings' changes are part of the edit: its Back applies
  them, Save keeps them, and Cancel puts them back. Save records an immutable version in `diagram_versions`, with an
  optional description (≤ 200 characters) asked for in the Save prompt, unless nothing changed
  since Edit; the prompt's Save as Draft ends editing without one, leaving the diagram a Draft;
  Cmd+S records one without ending editing. Cancel puts back the diagram as it was
  when Edit was pressed, as one undo step. The status is *Saved* when the current content
  hash equals the latest version's hash. Snapshot types must serialise deterministically, so
  use `Vec`/`BTreeMap` and never `HashMap`, or the hash breaks.
- **History is append-only, except for an explicit Delete.** Reverting records the old content
  as a *new* version. Version numbers come from `diagrams.next_version` and are never reused.
  Undo/redo changes only the current record, never versions. Undo stacks are per diagram and
  in memory: they survive closing and reopening a diagram, and are cleared when the app quits.
