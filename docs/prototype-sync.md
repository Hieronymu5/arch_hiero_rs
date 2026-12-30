# Prototype sync

This app is a rewrite of the Angular prototype in `../arch_hiero`. The line below names the last
prototype commit whose changes have been checked against this app and ported where they apply.
`scripts/prototype-changes.sh` lists the prototype's commits since then. After porting, set it
to the hash the script prints at its end, and add a line for each commit to
`docs/prototype-sync-log.md`.

Last synced: 4c12d21

Also ported on 2026-12-30, from the prototype's working tree before it was committed: overlay zones,
zone layer order, and 10 px zone sizes. When they're committed there, compare that commit with
the log's entry, port any difference, and take this paragraph out.

## Where the prototype's code is here

Paths in the prototype are under `src/app/`, and here under `crates/`. Where a file isn't listed,
search for its name: modules that port one say so in their docs ("A port of `utils/colors.ts`").

| Prototype | Here |
| --- | --- |
| `diagrams/<type>/` (each type's editor component) | `diagrams/hiero-<type>/src/ui.rs`, its rules in `rules.rs`, its drawing in `scene.rs` |
| `model/<type>-diagram.ts` | `diagrams/hiero-<type>/src/model.rs` |
| `model/diagram.ts`, `diagram-element.ts`, `diagram-connection.ts` | `hiero-core/src/model.rs`, `stored.rs` |
| `common/diagram-editor/` (the shared canvas, `element-editor.ts`, its controllers) | `hiero-editor/src/editor.rs` and `editor/` (`pointer.rs`, `keyboard.rs`, `canvas.rs`, `inline.rs`, `layout.rs`, `palette_panel.rs`, `properties.rs`) |
| `common/diagram-page/`, `diagram-edit/`, `diagram-form/`, `diagrams/new/` | `hiero-app/src/pages/` (`editor_page.rs`, `details.rs`, `list.rs`, `history.rs`) |
| `common/notifications/`, `diagrams/about-dialog/`, `diagrams/structurizr-import-dialog/` | `hiero-app/src/notifications.rs`, `about.rs`, `structurizr_import.rs` |
| `diagrams/c4-model/`, `common/model-styles/` | `hiero-app/src/c4_model/`, `hiero-registry/src/c4_model.rs` and `c4_model/` |
| `services/` (storage), `services/web-mcp/` | `hiero-store`, `hiero-mcp` |
| `utils/structurizr/` | `hiero-structurizr/src/` (DSL, model, JSON), `hiero-registry/src/structurizr_import/` and `structurizr_export/` |
| `utils/diagram-layout.ts` | `hiero-core/src/layout.rs` |
| `utils/diagram-connections.ts`, `arrow-rules.ts` | `hiero-core/src/routing.rs`, `arrow_labels.rs` |
| `utils/arrow-path.ts`, `arrow-jumps.ts` | `hiero-core/src/arrow_path.rs`, `arrow_jumps.rs` |
| `utils/diagram-svg.ts`, `link-mark.ts` | `hiero-core/src/look.rs`, `export/svg.rs` |
| `utils/diagram-drawio.ts`, `drawio-pages.ts` | `hiero-core/src/export/drawio.rs`, `export/stencils.rs` |
| `utils/diagram-file.ts`, `zip.ts`, `diagram-file-check.ts` | `hiero-core/src/file.rs`, `file_check.rs` (C4's own rules in `diagrams/hiero-c4/src/file_rules.rs`) |
| `utils/c4-shapes.ts`, `flowchart-shapes.ts`, `archimate-shapes.ts` | `hiero-core/src/c4.rs`, `flowchart.rs`, `archimate.rs` |
| `utils/erd/{crows-foot,table-drawing}.ts`, `utils/diagram-drawio/table.ts` | `hiero-core/src/crows_foot.rs`, `table.rs` |
| `common/diagram-editor/entity-attributes-field.ts` | `hiero-editor/src/attributes_field.rs` |
| `utils/actor-figure.ts`, `component-figure.ts`, `cloud-shape.ts`, `physical-figures.ts` | `hiero-core/src/figures.rs` |
| `utils/c4-auto-layout.ts` | `hiero-core/src/auto_layout.rs` |
| `utils/deployed-component-layout.ts`, `-svg.ts`, `-drawio.ts`, `model/tech-stack.ts` | `diagrams/hiero-deployed/src/layout.rs`, `scene.rs`, `drawio.rs`, `tech_stack_data.rs` (generated) |
| `utils/sequence-dsl.ts`, `sequence-timeline.ts` | `diagrams/hiero-sequence/src/dsl.rs`, `timeline.rs` |
| `utils/diagram-tags.ts`, `diagram-scenes.ts` | `hiero-core/src/tags.rs`, `hiero-editor/src/editor/tags.rs` |
| `utils/perspectives.ts`, `legend.ts`, `colors.ts`, `dark-canvas.ts`, `element-clipboard.ts`, `instance-count.ts`, `base64.ts` | `hiero-core/src/perspectives.rs`, `legend.rs`, `color.rs`, `dark.rs`, `clipboard.rs`, `count.rs`, `base64.rs` |
| `utils/archimate-xml-import.ts` | `hiero-registry/src/archimate_xml.rs` |
| `utils/diagram-trail.ts`, `diagram-sort.ts` | `hiero-app/src/trail.rs`, `list_sort.rs` |
| `model/icon-packs.ts`, `aws-*.ts`, `gcp-*.ts` | `hiero-core/src/icon_packs.rs`, `diagrams/hiero-physical/src/icons.rs`, `assets/icons/` (generated) |
| `model/theme.ts` | `hiero-editor/src/theme.rs` |
| Styles (`*.scss`) | Nothing: the look is drawn in `scene.rs`/`look.rs` and egui. CSS-only fixes, such as hover borders, usually don't apply |

## Log

`docs/prototype-sync-log.md` has what each commit became here. It's long: search it for a hash or a
name (`rg -o '.{0,200}815edaf.{0,300}' docs/prototype-sync-log.md`) rather than read it. New
entries go at its end, a line for each prototype commit, at most about 300 characters: its hash,
what it does, the names that matter here, and the Rust commit, or why it needs no port.
