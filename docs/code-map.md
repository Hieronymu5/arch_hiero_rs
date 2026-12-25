# Code map

Where things live, by topic, so a change starts in the right file. Paths are under `crates/`.
Each module's first doc line says more. Tests sit in a `tests.rs` beside the module they test
(`engine/tests.rs` for `engine.rs`), or under the crate's `tests/`.

## Common changes

| To change | Start in |
| --- | --- |
| A props field of a type's elements or arrows | `diagrams/hiero-<type>/src/model.rs` (`<Type>Props`, `<Type>Arrow`), its `ui.rs` properties panel, `PROPS_DOC` in `hiero-registry/src/lib.rs` (`props_doc_tests.rs` checks it; shared text is in its `*_doc!` macros), `docs/diagrams/<type>.md`, then `cargo run -p hiero-registry --example agent_reference` to regenerate the skill's `references/types/` |
| What a type allows (nesting, connections, sizes) | `diagrams/hiero-<type>/src/rules.rs` (its `DiagramType` impl) |
| How a type draws | `diagrams/hiero-<type>/src/scene.rs`; shared looks in `hiero-core/src/look.rs`, and C4, flowchart, and ArchiMate shapes in `hiero-core/src/{c4,flowchart,archimate}.rs` |
| A type's draw.io export | its `scene.rs` (`to_drawio`), the shared writer `hiero-core/src/export/drawio.rs` |
| A new diagram type | Add it to `DiagramTypeId` in `hiero-core/src/model.rs` and a crate in `diagrams/`; then the build fails at each place that must take it in (`ALL` and the check beside it, `ops()` and `Drawn` in `hiero-registry/src/lib.rs`, `hiero-app/src/editors.rs`, `SPECS` in `hiero-mcp/src/server.rs`), and a test at the list in `hiero-registry/src/props_doc_tests.rs`. CI and `scripts/check.sh` find the crate under `crates/diagrams/` themselves |
| An MCP tool | `hiero-mcp/src/server/` (`diagrams.rs`, `versions.rs`, `structurizr.rs`, `c4_model.rs`; params and shared helpers in `server.rs`); the edits it applies in `hiero-registry/src/edit.rs` (`EditOp`); then `UPDATE_TOOLS=1 cargo test -p hiero-mcp --test tools` |
| A UI test for a type | `hiero-editor/src/testing.rs` (`Window<T>`), with `hiero-editor = { workspace = true, features = ["testing"] }` in its dev-dependencies |
| A dev hook (`ARCH_HIERO_*`) | `hiero-app/src/devtools.rs`, and its list in AGENTS.md |
| The file format | `hiero-core/src/file.rs` (zip), `file_check.rs` (import rules), `stored.rs` |
| The database | `hiero-store/src/lib.rs` (tables, migrations, versions), `seed.json` (samples) |

## By topic

### Editing engine (`hiero-core/src/engine.rs`, `engine/`)
- `engine.rs`: the `DiagramType` trait each type implements, `Engine`, `Laid`, and the
  engine's core: creating it, the content, the settings, and the change count.
- Its sections: `selection.rs`, `adding.rs`, `moving.rs` (with keyboard nudges and resizing),
  `removing.rs`, `arrows.rs` (connect, reconnect, bend), and `layout.rs` (screen reader
  descriptions, laying out again).
- `layout.rs` (in `src/`): shared placement and sizing rules. `auto_layout.rs`: the layered
  layout (`layered_layout`) for diagrams with no positions.

### Arrows (`hiero-core/src/`)
- `arrow_path.rs`: a line's shape (straight, elbow, curved), its corners, and ends pinned
  along borders (`ConnectionAnchor`, `snap_anchor_on_rect`).
- `routing.rs`: where arrows run (`route_connections`), and where labels, payload icons, and
  connector and transformation boxes go.
- `arrow_jumps.rs`: hops where lines cross (`crossings`, `jumped_pieces`).

### Drawing and export (`hiero-core/src/`)
- `scene.rs`: the `Scene` tree every type builds. The editor paints it, and
  `export/svg.rs` writes it.
- `look.rs`: boxes, names, descriptions, link marks, and badges. `text.rs`: measuring text
  with the bundled Inter font. `dark.rs`: recolouring for the dark canvas. `legend.rs`: the
  legend.
- `perspectives.rs`, `tags.rs`, `entity_attributes.rs`: their models.

### Editor (`hiero-editor/src/`)
- `editor.rs`: `Editor`'s state, its settings, sub diagram links, and the `DiagramEditor`
  trait the app drives. Its sections are in `editor/`:
  - `layout.rs`: the panels and the palette.
  - `canvas.rs`: hit testing and painting.
  - `pointer.rs`: pointer input.
  - `keyboard.rs`: keys, zoom, and the clipboard.
  - `perspective.rs`: badges and the fade (`marks_of`, `paint_perspective`).
  - `inline.rs`: text typed on the canvas.
  - `tags.rs`: tags and scenes.
- `paint.rs`: painting a scene with egui (`paint_scene_hiding`), with cached tessellation.
  `view.rs`: zoom and scroll. `theme.rs`, `widgets.rs`: colours and form fields.

### App (`hiero-app/src/`)
- `main.rs`: the window, eframe's options, and the frame loop. `app.rs`: `App`'s state. Its
  sections are in `app/`: `opening.rs` (open, edit, save, undo), `diagrams.rs` (create,
  import, delete, settings), `databases.rs`, `versions.rs`, and `exports.rs`.
- `pages.rs`: shared widgets and icons. Each page is in `pages/`: `list.rs`, `details.rs`
  (Add Diagram and Settings), `editor_page.rs` (toolbar), and `history.rs`.
- `worker.rs`: the store thread. `editors.rs`: maps each type to its editor. `c4_model/`
  and `sequence_page.rs`: the pages of those two types. `devtools.rs`: the dev hooks.

### Registry and MCP
- `hiero-registry/src/lib.rs`: `TypeOps`, which gives every type behind one interface
  (scene, SVG, draw.io, layout, edits), each type's `PROPS_DOC`, and reading diagram files.
- `reference.rs`: each type's agent reference, written into the skill. `edit.rs`: agent edits. `c4_model.rs` and `c4_model_edit.rs`: the C4 Model type.
- `structurizr_import.rs` and `structurizr_export.rs`: Structurizr workspaces to and from
  diagrams. `archimate_xml.rs`: ArchiMate exchange files.
- `hiero-mcp/src/server.rs` and `server/`: the MCP tools, one module per group, each with its own
  tool router. `hiero-mcp/tests/tools.json`: every tool's description and input schema, as agents
  see them.

### Structurizr (`hiero-core/src/structurizr/`)
- `dsl/parser.rs`: the parser's state. Its sections are in `dsl/parser/`, such as
  `dispatch.rs`, `elements.rs`, `views.rs`, and `expressions.rs`. `dsl/writer.rs`: writing
  DSL.
- `model/`: the workspace model and its edits (`edits.rs`) and views (`views.rs`).
  `json.rs`: the JSON form.

## Tools

- `scripts/mcp.sh`: starts the MCP server, building it first when it's stale; agents' MCP
  config runs it. `scripts/check.sh`: every CI check. `scripts/render.sh`: SVG and PNG of a diagram file.
  `scripts/shot.sh`: an app screenshot. `scripts/prototype-changes.sh`: the prototype's
  commits since the last sync.
- `hiero-registry/tests/golden.rs`: the samples' drawings, compared with `tests/golden/`.
- `tools/arch-diagrams/`: this app's own architecture as a diagram zip.
