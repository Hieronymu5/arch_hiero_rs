# AGENTS.md

Instructions for AI coding agents (Claude Code, Codex, Cursor, Copilot, etc.) and humans working on this repo.

## Project

**Arch Hiero** is a native desktop app for creating diagrams. It targets **macOS first**; Windows and Linux will come later, so keep code cross-platform.

- **Language:** Rust, edition 2024, toolchain pinned in `rust-toolchain.toml` (currently 1.99.1).
- **UI:** [egui](https://github.com/emilk/egui) / `eframe` 0.37 with the **wgpu** renderer (Metal on macOS, DX12/Vulkan on Windows, Vulkan/GL on Linux). It is GPU-accelerated, immediate-mode, and pure Rust.
- **No JavaScript/web UI frameworks.** Don't add Tauri, Electron, webviews, or JS tooling.

## Layout

```
Cargo.toml                 workspace: shared deps, lints, profiles
crates/
  hiero-core/              UI-free: geometry, model, the editing engine (`engine.rs`, the
                           `DiagramType` trait), layout, arrow routing, scenes, SVG and
                           draw.io export, the .zip file format, history and hashing,
                           text measurement with the bundled Inter font, the layered
                           auto-layout, and Structurizr workspaces: their JSON and DSL
  hiero-store/             SQLite: diagrams, elements, connections, versions; migrations
  hiero-editor/            egui: scene painter, canvas, palette, interaction, `DiagramView`
  diagrams/
    hiero-conceptual/      model.rs, rules.rs, scene.rs, arrows.rs (UI-free) + ui.rs
    hiero-physical/        model.rs, rules.rs (networks and zones), scene.rs + ui.rs
    hiero-deployed/        model.rs, layout.rs, rules.rs, scene.rs, drawio.rs,
                           tech_stack(_data).rs + assets/tech/*.png (generated) + ui.rs
    hiero-c4/              the C4 type (context, container, and component diagrams as its
                           sub types): model.rs, rules.rs, scene.rs (UI-free) + ui.rs; its
                           shapes are in hiero-core's c4.rs
    hiero-flowchart/       model.rs, rules.rs, scene.rs (UI-free) + ui.rs; its shapes are in
                           hiero-core's flowchart.rs
    hiero-sequence/        model.rs, rules.rs, timeline.rs (lifelines, activations, and
                           message places), scene.rs (UI-free, with draw.io) + ui.rs
    hiero-high-level/      the Conceptual - High Level type: model.rs, rules.rs, scene.rs
                           (UI-free, with draw.io) + ui.rs
    hiero-archimate/       the ArchiMate 4 type: model.rs, rules.rs, scene.rs (UI-free, with
                           draw.io) + ui.rs; its shapes are in hiero-core's archimate.rs
  hiero-registry/          UI-free table of types (`TypeOps`) and agent edits (`EditOp`); the
                           C4 Model type (`c4_model.rs`, `c4_model_edit.rs`), which has no crate
                           of its own: its views are drawn by the C4 type, so it lives here, its
                           workspace logic in hiero-core's `structurizr/model/`, and its page in
                           hiero-app's `c4_model/`
  hiero-app/               the GUI binary `arch-hiero`: pages, store thread, dev hooks
  hiero-mcp/               the MCP server binary `arch-hiero-mcp` (stdio)
scripts/
  run.sh                   runs the app, first cleaning target/ when it's over 10 GB
  bundle-macos.sh          builds target/bundle/ArchHiero.app with both binaries
  extract-tech-stack.py    regenerates the tech stack from the prototype
  render.sh                draws a diagram file as SVG and PNG, without the app
  shot.sh                  a screenshot of the app on a fresh scratch database
  check.sh                 every CI check, printing only failures
  prototype-changes.sh     the prototype's commits since docs/prototype-sync.md
tools/arch-diagrams/       generates this app's own architecture as an Arch Hiero diagram zip
docs/                      each diagram type's spec
```

## Roadmap and specs

This app is a rewrite of the Angular prototype in `../arch_hiero`, with diagrams stored in
SQLite. `docs/prototype-sync.md` names the last prototype commit ported, and
`scripts/prototype-changes.sh` lists the ones since. Read this before working on diagrams:

- `docs/diagrams/{conceptual,physical,deployed-component}.md`: the feature spec and parity
  checklist for each diagram type. Tick a checklist item when it's done.
- `docs/diagrams/c4.md`: the C4 type, which is new in this app (the prototype has none),
  following <https://c4model.com>.
- `docs/diagrams/flowchart.md`: the Flowchart type, also new, with optional swimlanes.
- `docs/diagrams/sequence.md`: the Sequence type, also new: participants in a row, and
  messages in time order.
- `docs/diagrams/high-level-conceptual.md`: the Conceptual - High Level type, also new:
  blocks in groups (which nest), and wide arrows between them.
- `docs/diagrams/archimate.md`: the ArchiMate 4 type, ported from the prototype: elements of
  its seven domains, nested, and its eleven kinds of relationship.
- `docs/diagrams/c4-model.md`: the C4 Model type, also new: a whole Structurizr workspace kept in
  its `workspace` field, its views drawn from its model.
- `docs/structurizr.md`: importing Structurizr workspaces and exporting to them.
- `docs/tags-and-scenes.md`: tags (named sets of elements shown or hidden together) and scenes
  (views of some tags, stepped through while viewing), for every type.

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
  and its schema too, and the type's `PROPS_DOC` (`hiero-registry`): `props_doc_tests.rs` fails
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

## Commands

```sh
cargo run -p hiero-app                        # run the app (debug)
cargo run -p hiero-app --release              # run optimized
cargo run -p hiero-mcp -- --db /tmp/x.sqlite3 # run the MCP server on a scratch database
cargo test --workspace                        # tests
cargo fmt --all                               # format
cargo clippy --workspace --all-targets --examples -- -D warnings   # lint (must be clean)
./scripts/check.sh                            # every CI check, printing only failures (--quick: fmt, clippy, tests)
./scripts/run.sh                              # run the app, cleaning target/ when it's over 10 GB
./scripts/bundle-macos.sh                     # build ArchHiero.app
```

Before you call a change done, run `scripts/check.sh`: it runs everything CI does (`.github/workflows/ci.yml`): fmt, clippy, the tests, each diagram crate's tests without its UI, and the dependency rules, and prints only what fails.

### Checking a drawing without the app

- `scripts/render.sh <file.zip> <folder> [name]` draws a diagram file and its sub diagrams as SVG and
  PNG, with no window, database, or settings. Look at the PNGs. Prefer it to a screenshot when
  only the drawing matters.
- `cargo test -p hiero-registry --test golden` compares each sample diagram's SVG with its copy in
  `crates/hiero-registry/tests/golden/`. When a change is meant to move things, it fails and
  writes `<name>.new.svg` beside each changed copy. Check them, then run it again with
  `UPDATE_GOLDEN=1` and commit the new copies.

### Checking the app without clicking

`scripts/shot.sh [-i file.zip] [-s] [-o name] [-e] [-c clicks] out.png` takes a screenshot on a fresh
scratch database, viewing the diagram in a maximized window, and lists the labelled widgets in
`out.labels.txt`. Run it with no arguments to see all its options. It sets the variables below.

The app reads these environment variables (see `crates/hiero-app/src/devtools.rs`):

- `ARCH_HIERO_DB=<path>`: use a scratch database instead of the real one. Always do this when testing. The run's
  settings (`app.ron`) are then kept beside it, as `<path>.app.ron`, so the user's are never touched.
- `ARCH_HIERO_SAMPLES=1`: load the sample diagrams on start, when the database is empty.
- `ARCH_HIERO_OPEN=<diagram name>` or `ARCH_HIERO_NEW=<type>`: open or create a diagram on start. Several names separated by ` > ` open in turn, as clicking from one to the next would.
- `ARCH_HIERO_IMPORT=<file>`: import a file on start, as Import Diagram does: a diagram's `.zip`, an ArchiMate
  model exchange `.xml`, or a Structurizr `workspace.dsl` or `workspace.json` (or a zip holding one), which opens the dialog asking how.
- `ARCH_HIERO_SELECT=<element name>`: select an element.
- `ARCH_HIERO_VIEW=1`: view the open diagram rather than edit it.
- `ARCH_HIERO_THEME=light|dark`: show this run in that theme, without saving it.
- `ARCH_HIERO_WINDOW=maximized|fullscreen|windowed`: make the window so once the app has started; several
  separated by `,`, such as `fullscreen,windowed`, a few seconds apart. Screenshots show only what the app
  draws: to see what macOS puts over it in full screen, capture the screen with `screencapture -x`.
- `ARCH_HIERO_DETAILS=1`: show the open diagram's Settings page; `appearance`, `tags`, `scenes`, `about`, or
  `sub diagrams` in place of `1` opens it on that tab.
- `ARCH_HIERO_MODEL_TAB=views|properties|dsl|json|styles|snapshots`: for an open C4 model, show that tab; for an open
  sequence diagram, `diagram` or `dsl`.
- `ARCH_HIERO_CLICKS=x,y;x,y`: click at those points (from the window's top left) once the app has settled, one after another, before the screenshot; `x,y>x2,y2` drags from one point to the other. A click that isn't a point names a widget by its label, such as `Perspective;Crate`, and clicks its middle once it shows (an exact label first, else the smallest that starts with it). Prefer names: points move when the toolbar changes.
- `ARCH_HIERO_LABELS=<file>`: once the clicks are made, write each labelled widget's label and middle there, to find what a click can name.
- `ARCH_HIERO_SCREENSHOT=<file.png>` (with optional `ARCH_HIERO_SCREENSHOT_AFTER=<seconds>`): save a screenshot of the window and quit. Look at it.

`cargo run -p hiero-mcp --example agent_edit -- <db> <diagram name>` edits a diagram from another process, to check the app's live reload.

## Architecture rules

1. **Model/view split.** Everything that decides where things go (rules, layout, routing, scenes, exports) is UI-free and unit-tested: `hiero-core` and the non-`ui` modules of each diagram crate. Only `hiero-editor`, the diagram crates' `ui` modules, and `hiero-app` touch egui.
2. **Every change goes through the engine.** Mutations call `Engine` methods (or a type's hooks), which keep the layout, arrange the elements by the type's rules, and count changes. In the editor, wrap them in `Editor::act` so they're saved and undoable.
3. **Render once, draw twice.** A type builds a `Scene`; the editor paints it and the SVG export serialises it. Don't draw an element's look in egui directly.
4. **Performance.** Paint shapes, not widgets; paths are tessellated once and cached (`hiero-editor::paint`). Rebuild the scene only when the content changes or while dragging.
5. **Coordinates.** The model stores canvas (world) pixels. Only `paint::Transform` converts to and from the screen.
6. **Text.** Measure with `hiero_core::text` (harfrust and the bundled Inter font, the same as egui draws), never with egui's layout, so exports and the MCP server agree with the screen.
7. **Cross-platform.** Wrap platform-specific code in `#[cfg(target_os = "...")]`. Use `egui::Modifiers::COMMAND` for shortcuts, never a hard-coded Cmd key.
8. **Safety.** `unsafe_code` is forbidden workspace-wide.

## Conventions

- Lints: `clippy::pedantic` is on (warn) for the whole workspace and CI treats warnings as errors. A few noisy pedantic lints are allowed in the root `Cargo.toml`. Otherwise fix the lint rather than `#[allow]`ing it; if you must allow one, add a short reason.
- Add dependencies to `[workspace.dependencies]` in the root `Cargo.toml`, then reference them with `dep.workspace = true`.
- Keep egui crate versions in lockstep (`egui`, `eframe`, and any `egui_*` add-ons must share a minor version).
- Check the egui API against the **0.37** version. It changed a lot between releases: e.g. `App::ui(&mut self, ui, frame)` replaced `App::update`, `egui::Panel::top/left/right` replaced `TopBottomPanel`/`SidePanel`, `Id::unique`/`IdSalt` replaced `Id::new`, and `egui::Role` replaced `WidgetType`. Read the sources in `~/.cargo/registry/src/*/egui-0.37*/` when unsure. The same goes for `rmcp` 3.6.
- Generated files: `crates/diagrams/hiero-deployed/src/tech_stack_data.rs` and its `assets/tech/` come from `scripts/extract-tech-stack.py`; `hiero-core/src/export/stencils.rs` holds draw.io stencils copied from the prototype.
- Commits: small, following [Conventional Commits](https://www.conventionalcommits.org/), with
  lower-case imperative subjects (`feat(editor): add edge selection`, `fix(app): clamp zoom`).
  The `commit` skill in `.agents/skills/commit/` has the types, scopes, and steps.
- Skills: put agent skills in `.agents/skills/<name>/SKILL.md`, following the open
  [Agent Skills](https://agentskills.io/specification) format, so any agent can use them.
  Claude Code finds them through a symlink in `.claude/skills/`, so add one for each new skill.

## Upgrading Rust / egui

- Rust: bump `channel` in `rust-toolchain.toml` and `rust-version` in the root `Cargo.toml` together.
- egui: bump `egui` and `eframe` together, then build and fix any API changes.
