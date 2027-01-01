# Code map

Where things live, by topic, so a change starts in the right file. Paths are under `crates/`.
Each module's first doc line says more. Tests sit in a `tests.rs` beside the module they test
(`engine/tests.rs` for `engine.rs`), or under the crate's `tests/`.

## Common changes

| To change | Start in |
| --- | --- |
| A props field of a type's elements or arrows | `diagrams/hiero-<type>/src/model.rs` (`<Type>Props`, `<Type>Arrow`, and `PROPS_DOC`; shared text is in `hiero-core/src/props_doc.rs`), its `rules/fields.rs`, or `rules.rs` for a type with no such file (`file_fields` / `ARROW_FIELDS`), with `HAS_ARROW_ROUTING` in `rules.rs` (where `PROPS_DOC` says `@arrow@`, `@zone@`, or `@zone.firewall@`, the text is made from those tables and each field's `noted` and `unset`), its `ui.rs` properties panel (`hiero-conceptual`'s arrows are in `ui/arrow_form.rs`, `hiero-sequence`'s messages and notes in `ui/messages.rs`), `docs/diagrams/<type>.md`, then `scripts/regen.sh` (`props_doc_tests.rs` checks both serde fields and `declared_prop_keys()`) |
| A diagram-level field (e.g. `compact`, `showDomainLetters`) | `hiero-core/src/model/diagram_type_id.rs` (`diagram_field_specs` / `diagram_fields`), `hiero-core/src/stored.rs` (`flag` / `set_flag`), `hiero-registry/src/lib.rs` (`TypeOps::apply_fields`), and `hiero-mcp/src/server/diagrams.rs` |
| What a type allows (nesting, connections, sizes) | `diagrams/hiero-<type>/src/rules.rs` (its `DiagramType` impl; shared arrow-routing boilerplate uses `hiero_core::arrow_route_methods!`). Sizes are in `rules/sizes.rs` for `hiero-conceptual`, what's added in `rules/adding.rs` for `hiero-physical` and `hiero-deployed`, pools and lanes in `rules/pools.rs` for `hiero-flowchart`, and the row in `rules/row.rs` for `hiero-sequence` |
| What an edit keeps, changes with it, or is refused for | `diagrams/hiero-<type>/src/rules/edits.rs` (`apply_element`, `validate_element`, `validate_arrow`, `normalized_arrow`), or `rules.rs` for `hiero-high-level`, `hiero-archimate`, `hiero-erd`, and `hiero-state`; why an arrow is refused for those already there is `DiagramType::arrow_problem` |
| What a type tells screen readers | `diagrams/hiero-<type>/src/rules/spoken.rs` (`kind_description`, `extra_details`, `arrow_title`), or `rules.rs` for the same three |
| How a type draws | `diagrams/hiero-<type>/src/scene.rs`; shared looks in `hiero-core/src/look.rs` (`look/`), shared arrow markers/previews in `hiero-core/src/arrow_style.rs`, crow's feet in `hiero-core/src/crows_foot.rs`, and C4, flowchart, ArchiMate, and database table shapes in `hiero-core/src/{c4,flowchart,archimate,table}.rs` |
| A type's draw.io export | `diagrams/hiero-<type>/src/drawio.rs`, the shared writer `hiero-core/src/export/drawio.rs` (`drawio/{cells,legend}.rs`; `cells/`: `elements.rs`, `arrows.rs`, and `on_line.rs`, what's on an arrow's line) |
| A new diagram type | `python3 -I scripts/new-type.py <id> <Type> "<Label>"`: makes a crate in `diagrams/` that builds, lists it everywhere a type is listed, and says what's left. The build fails where a type is missing |
| An MCP tool | `hiero-mcp/src/server/` (`diagrams.rs`, `versions.rs`, `import.rs`, `structurizr.rs`, `c4_model.rs`, each with its tools' params; shared helpers in `server.rs`); the edits it applies in `hiero-registry/src/edit.rs` (`EditOp`; each edit is a struct with a method of the same name, in `edit/{elements,arrows}.rs`), or for a C4 model `c4_model_edit.rs` (`c4_model_edit/`); then `UPDATE_TOOLS=1 cargo test -p hiero-mcp --test tools` |
| A UI test for a type | `hiero-editor/src/testing.rs` (`Window<T>`), with `hiero-editor = { workspace = true, features = ["testing"] }` in its dev-dependencies |
| A dev hook (`ARCH_HIERO_*`) | `hiero-app/src/devtools.rs`, and its list in `docs/checking.md` |
| The file format | `hiero-core/src/file.rs` (zip), `file_check.rs` (import rules; `file_check/`: `fields.rs`, `messages.rs`, `tags.rs`, `content.rs`), `stored.rs` |
| The database | `hiero-store/src/lib.rs` (`Store`), `types.rs`, `migrations.rs`, `codec.rs`, `load_samples.rs`, `samples/` (one file each; `scripts/import-samples.py` copies the prototype's) |

## By topic

### Editing engine (`hiero-core/src/engine.rs`, `engine/`)
- `engine.rs`: `Engine`, `DiagramSettings`, and the engine's core: creating it, the content,
  the settings, and the change count. `engine/diagram_type.rs`: the `DiagramType` trait each
  type implements, `Laid`, and helper types.
- Its sections: `selection.rs`, `adding.rs`, `moving.rs` (with keyboard nudges and resizing),
  `removing.rs`, `arrows.rs` (connect, reconnect, bend), and `layout.rs` (screen reader
  descriptions, laying out again).
- `layout.rs` (in `src/`): shared placement and sizing rules. `auto_layout.rs` and
  `auto_layout/layers.rs`: the layered layout (`layered_layout`) for diagrams with no positions.

### Arrows (`hiero-core/src/`)
- `arrow_path.rs` (`arrow_path/{anchors,elbow,curved,polyline,self_loop}.rs`): a line's shape (straight,
  elbow, curved), its corners, and ends pinned along borders (`ConnectionAnchor`,
  `snap_anchor_on_rect`).
- `arrow_style.rs`: generic arrow end markers (`RelationEnd`), line previews (`LinePreview`),
  and end-text placement (`end_text_at`, `end_nodes`).
- `routing.rs`: where arrows run (`route_connections`).
- `drawn_arrow.rs`: what types do alike to draw theirs (`DrawnArrow`, `bend_on_outlines`,
  `draw_with_arrows`); `ArrowLine::plain` and `with_labels` in the editor make them pickable.
- `arrow_labels.rs`: where what's on them goes: labels, payload icons, tags, return arrows, and
  connector and transformation boxes.
- `arrow_jumps.rs`: hops where lines cross (`crossings`, `jumped_pieces`).

### Drawing and export (`hiero-core/src/`)
- `scene.rs`: the `Scene` tree every type builds. The editor paints it, and
  `export/svg.rs` writes it.
- `look.rs` (`look/{types,elements,figures,arrows}.rs`): boxes, names, descriptions, link
  marks, and badges. `archimate.rs` (`archimate/{symbols,icons,drawio}.rs`), `c4.rs`
  (`c4/{geometry,shapes,drawio}.rs`), `flowchart.rs`, `table.rs`, `crows_foot.rs`,
  `state_shapes.rs`: notation shapes. `text.rs`: measuring text with
  the bundled Inter font. `dark.rs`: recolouring for the dark canvas. `legend.rs`: the legend.
- `perspectives.rs`, `tags.rs`, `entity_attributes.rs`, `highlight.rs`, `props_doc.rs`: shared
  models and macros.

### Editor (`hiero-editor/src/`)
- `editor.rs`: `Editor`'s state and core actions. Its sections are in `editor/`:
  - `view_trait.rs`: `DiagramView`, `ArrowLine`, `Bend`, `Slide`, `PaletteExtra`.
  - `diagram_editor.rs`: the `DiagramEditor` trait the app drives, and its impl for `Editor<T>`.
  - `props_cx.rs`, `settings.rs`, `links.rs`: properties context, grid/panel settings, sub diagram links.
  - `layout.rs`: the panels round the canvas (`sidebar_ui`, `docked_properties_ui`), and keeping
    the selection in view.
  - `palette_panel.rs`: the palette's buttons, keys, and icons.
  - `file_drop.rs`: files dropped on the canvas (`DiagramView::drop_files`), such as a physical
    diagram's SVG icons; `hiero-app/src/file_drag.rs` says where the pointer is meanwhile.
  - `properties.rs`: the properties panel round a type's own fields: its link, tags, and arrows
    sections, and what each press does (`Press`).
  - `canvas.rs`: a frame of the canvas, step by step; `canvas/hit.rs` is hit testing, and
    `canvas/overlays.rs` the grid, the selection, and the handles.
  - `pointer.rs`: pointer input and the cursor's look; `pointer/{press,drag,release}.rs` are the
    three parts of a drag, and `pointer/viewing.rs` the pointer while viewing.
  - `keyboard.rs`: keys (`direction_key`, `edit_key`, `tab_key`), zoom, and the clipboard.
  - `perspective.rs`: badges and the fade (`marks_of`, `paint_perspective`).
  - `inline.rs`: text typed on the canvas.
  - `tags.rs` (`tags/{scenes,drawing,panel}.rs`): tags and scenes.
- `paint.rs`: painting a scene with egui (`paint_scene_hiding`), with cached tessellation; each
  kind of node is in `paint/nodes.rs`.
  `view.rs`: zoom and scroll. `theme.rs` (`theme/{buttons,widgets}.rs`), `widgets.rs` (`widgets/{icon_field,perspectives_field}.rs`):
  colours and form fields.

### App (`hiero-app/src/`)
- `main.rs`: the window, eframe's options, and the frame loop. `app.rs`: `App`'s state. Its
  sections are in `app/`: `opening.rs` (open, edit, save, undo), `linked.rs` (the diagrams elements open), `diagrams.rs` (create,
  import, delete, settings), `databases.rs`, `versions.rs`, `exports.rs`, `snapshot.rs` (a C4 model's), `forms.rs`
  (the Add diagram and Settings forms), and `look.rs` (what the toolbar offers of a diagram's look).
- `formatting.rs`: what types offer the toolbar, and helpers for it (`ColorChoice::new`, `font_sizes`).
- `format_bar.rs`: the toolbar's formatting controls. In `format_bar/`: `arrows.rs` (arrow menus),
  `look.rs` (the diagram's own look), `schemes.rs` (both color scheme pickers), and `icons.rs`.
- `pages.rs`: what the pages share. Its sections are in `pages/`: `header.rs` (the top bar),
  `list.rs`, `details.rs` (Add Diagram and Settings), `editor_page.rs` (the toolbar's buttons),
  `view_controls.rs` (the toolbar's right side; `view_controls/{tags,perspectives,icons}.rs`),
  `history.rs`, `dialogs.rs`, `theme_picker.rs`, `about.rs`, and `grid.rs`.
- `worker.rs`: the store thread. `editors.rs`: maps each type to its editor. `c4_model/`
  (`mod.rs`, `tree.rs`, `views.rs`, `side.rs`, `editor.rs`, `forms.rs` with `forms/{element,relationships}.rs`, `source.rs`, `styles.rs` with `styles/cells.rs`, `snapshots.rs`) and
  `sequence_page.rs`: the pages of those two types. `devtools.rs`: the dev hooks.

### Registry and MCP
- `hiero-registry/src/lib.rs`: `TypeOps`, which gives every type behind one interface
  (scene, SVG, draw.io, layout, edits, field updates). `files.rs`: reading and checking diagram
  files. `drawio_pages.rs`: a diagram and those it opens as one draw.io file.
- `reference.rs`: each type's agent reference, written into the skill. `edit.rs`: agent edits.
- `c4_model.rs`: the C4 Model type and its workspace. Its sections are in `c4_model/`: `view.rs`
  (drawing a view), `view_edit.rs` (what editing one does to the model), `snapshot.rs`,
  `exports.rs`, and `type_ops.rs`. `c4_model_edit.rs`: agents' edits of a model.
- `structurizr_import.rs` and `structurizr_export.rs`: Structurizr workspaces to and from
  diagrams. `archimate_xml.rs`: ArchiMate exchange files.
- `hiero-mcp/src/server.rs` and `server/`: the MCP tools, one module per group, each with its own
  tool router. `hiero-mcp/tests/tools.json`: every tool's description and input schema, as agents
  see them.

### Structurizr (`hiero-structurizr/src/`)
- `dsl/parser.rs`: the parser's state. Its sections are in `dsl/parser/`, such as
  `dispatch.rs` (what each line means, a stage at a time; `dispatch/{model,views}.rs`), `elements.rs`, `views.rs`, and `expressions.rs`. `dsl/writer.rs`
  (`writer/{model,views,styles}.rs`): writing DSL.
- `model/`: the workspace model, its edits (`edits.rs`, `edits/{elements,relationships,deployment,delete}.rs`),
  and views (`views.rs`, `views/layout.rs`). `json.rs`: the JSON form
  (`json/{spec,read,references}.rs`: what it can hold, reading it, and checking what it refers to).

## Tools

- `scripts/mcp.sh`: starts the MCP server, building it first when it's stale; agents' MCP
  config runs it. `scripts/check.sh`: every CI check (`--changed`, `-p <crate>`).
  `scripts/regen.sh`: regenerates agent type references, `tools.json`, and/or goldens.
  `scripts/render.sh`: SVG and PNG of a diagram file. `scripts/shot.sh`: an app screenshot.
  `scripts/prototype-changes.sh`: the prototype's commits since the last sync.
- `scripts/outline.py`: a file's items with their lines, or a folder's files with what each is
  for. `scripts/split.py`: moves items and methods to modules of their own.
- `hiero-registry/tests/golden.rs`: the samples' drawings, compared with `tests/golden/`.
- `tools/arch-diagrams/`: this app's own architecture as a diagram zip.
