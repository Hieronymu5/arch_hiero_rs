# AGENTS.md

Instructions for AI coding agents (Claude Code, Codex, Cursor, Copilot, etc.) and humans working on this repo.

## Project

**Arch Hiero** is a native desktop app for creating diagrams. It targets **macOS first**; Windows and Linux will come later, so keep code cross-platform.

- **Language:** Rust, edition 2024, toolchain pinned in `rust-toolchain.toml` (currently 1.99.1).
- **UI:** [egui](https://github.com/emilk/egui) / `eframe` 0.37 with the **wgpu** renderer. It is GPU-accelerated, immediate-mode, and pure Rust.
- **No JavaScript/web UI frameworks.** Don't add Tauri, Electron, webviews, or JS tooling.
- It's a rewrite of the Angular prototype in `../arch_hiero`. `docs/prototype-sync.md` names the
  last prototype commit ported, and `scripts/prototype-changes.sh` lists the ones since.

## Where to look

- `docs/code-map.md`: where each topic's code is, and the files a common change touches. Start
  there rather than searching. Then `python3 -I scripts/outline.py <file or folder>` lists a file's
  items with their lines: read the part you need, not the whole file.
- `docs/architecture.md`: the crate layout, the specs, and the detailed rules for storage, sub
  diagrams, saving, and history.
- `docs/diagrams/shared.md`: what every type shares: arrows, colors, line weight, the canvas. Write
  such a change up there, not in each type's spec.
- `docs/diagrams/<type>.md`: what's a diagram type's own, and what's left of its checklist. When an
  item is done, move it, ticked, to `docs/diagrams/done.md`. Also `docs/structurizr.md` and
  `docs/tags-and-scenes.md`.
- `docs/checking.md`: rendering, golden drawings, screenshots, and every `ARCH_HIERO_*` dev hook.

Crates: `hiero-core` (UI-free model, engine, layout, routing, scenes, exports, file format) ←
`hiero-structurizr` (UI-free Structurizr workspaces, DSL, JSON), `hiero-store` (SQLite), and
`hiero-editor` (egui editor) ← `diagrams/hiero-*` (one per type) ← `hiero-registry` (UI-free
table of types, agent edits) ← `hiero-app` (GUI) and `hiero-mcp` (MCP server).

## Rules

- **Diagram crates never depend on each other.** Shared code moves down into `hiero-core`
  (UI-free) or `hiero-editor` (egui).
- **Only UI code touches egui:** `hiero-editor`, the diagram crates' `ui` modules (behind their
  default `ui` feature), and `hiero-app`. `cargo tree -p hiero-mcp -i egui` must find nothing.
- **`hiero-store` knows no diagram types.** Type fields go in the JSON `props`, kept the same as
  the prototype's (camelCase, kebab-case kinds) so its `.zip` files import unchanged.
- **MCP edits go through `hiero-registry`**, never straight to element rows. When a feature
  changes, update its MCP tool and schema, the type's `PROPS_DOC` in its `model.rs`
  (`props_doc_tests.rs` checks both serde fields and `declared_prop_keys()`, and the specs link
  to what it generates rather than repeat it), and its `docs/diagrams/` spec. Run
  `scripts/regen.sh` to regenerate the skill's `references/types/` and
  `crates/hiero-mcp/tests/tools.json` (which holds every tool's description and schema: read it
  rather than start the server). Edit the skill's own text only when the way to build a diagram
  changes.
- **A diagram's type is fixed at creation.** Never add a code path that changes it.
- **History is append-only**, except for an explicit Delete; reverting records a new version.
  Snapshot types serialise deterministically: `Vec`/`BTreeMap`, never `HashMap`.
- No usernames anywhere: records carry dates only.
- Test runs set `ARCH_HIERO_DB=<scratch>`. Never use the user's database or settings.

Architecture:

1. **Model/view split.** Everything that decides where things go (rules, layout, routing, scenes, exports) is UI-free and unit-tested.
2. **Every change goes through the engine.** Mutations call `Engine` methods (or a type's hooks). In the editor, wrap them in `Editor::act` so they're saved and undoable.
3. **Render once, draw twice.** A type builds a `Scene`; the editor paints it and the SVG export serialises it. Don't draw an element's look in egui directly.
4. **Performance.** Paint shapes, not widgets; paths are tessellated once and cached (`hiero-editor::paint`). Rebuild the scene only when the content changes or while dragging.
5. **Coordinates.** The model stores canvas (world) pixels. Only `paint::Transform` converts to and from the screen.
6. **Text.** Measure with `hiero_core::text`, never with egui's layout, so exports and the MCP server agree with the screen.
7. **Cross-platform.** Wrap platform-specific code in `#[cfg(target_os = "...")]`. Use `egui::Modifiers::COMMAND` for shortcuts.
8. **Safety.** `unsafe_code` is forbidden workspace-wide.

## Commands

```sh
scripts/check.sh                              # every CI check, printing only failures
scripts/check.sh --changed                    # while working: only the crates changed since HEAD, and their users
scripts/check.sh -p <crate>...                # fast inner loop: fmt, clippy, and tests of named crate(s)
scripts/regen.sh [--refs|--tools|--golden|--all]  # regenerate agent type refs, MCP tools.json, and/or goldens
scripts/render.sh <file.zip> <folder> [name]  # a diagram file as SVG and PNG, without the app
scripts/shot.sh [-i file.zip] [-o name] [-c clicks] out.png   # an app screenshot on a scratch database
cargo run -p hiero-app                        # run the app (debug); scripts/run.sh also cleans a big target/
scripts/mcp.sh [--db <path>]                  # the MCP server, built first when stale (what agents' MCP config runs)
scripts/bundle-macos.sh                       # build ArchHiero.app
tools/arch-diagrams/build.sh                  # this app's own architecture as a diagram zip
```

Before you call a change done, run `scripts/check.sh`. It runs everything CI runs (`.github/workflows/ci.yml`).

## Conventions

- Lints: `clippy::pedantic` is on and CI treats warnings as errors. Fix a lint rather than `#[allow]`ing it; if you must allow one, add a short reason.
- Add dependencies to `[workspace.dependencies]` in the root `Cargo.toml`, then use `dep.workspace = true`.
- Keep egui crate versions in lockstep (`egui`, `eframe`, and any `egui_*` add-ons share a minor version).
- Check the egui API against **0.37**, which changed a lot: `App::ui(&mut self, ui, frame)` replaced `App::update`, `egui::Panel::top/left/right` replaced `TopBottomPanel`/`SidePanel`, `Id::unique`/`IdSalt` replaced `Id::new`, and `egui::Role` replaced `WidgetType`. Read `~/.cargo/registry/src/*/egui-0.37*/` when unsure. The same goes for `rmcp` 3.6.
- Generated files: `hiero-deployed/src/tech_stack_data.rs` and `assets/tech/` come from `scripts/extract-tech-stack.py`, and `hiero-physical/assets/icons/` from `scripts/extract-icon-packs.py`. `hiero-core/src/export/stencils.rs` holds draw.io stencils copied from the prototype.
- Modules keep their tests in a sibling `tests.rs` once a file grows past about 500 lines, and split their sections into a folder of the same name (`engine/`, `editor/`, `pages/`, `look/`, `arrow_path/`, `archimate/`, `c4/`) when a file grows past 600 lines (`scripts/split.py` moves items with their imports). A function stays within 150 lines: give each step or case its own. `scripts/file-sizes.py` checks both. Every diagram crate separates `drawio.rs` from `scene.rs`.
- Commits: small, [Conventional Commits](https://www.conventionalcommits.org/), lower-case imperative subjects (`feat(editor): add edge selection`). The `commit` skill in `.agents/skills/commit/` has the steps.
- Skills: put agent skills in `.agents/skills/<name>/SKILL.md` ([Agent Skills](https://agentskills.io/specification) format), with a symlink in `.claude/skills/`.

## Upgrading Rust / egui

- Rust: bump `channel` in `rust-toolchain.toml` and `rust-version` in the root `Cargo.toml` together.
- egui: bump `egui` and `eframe` together, then build and fix any API changes.
