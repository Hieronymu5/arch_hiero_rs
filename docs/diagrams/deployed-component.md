# Deployed component diagram

**Type id:** `deployed-component` · **Has arrows:** no · **Custom colors:** no (fixed scheme) · **Line weight:** medium by default
**Rust crate:** `crates/diagrams/hiero-deployed`
**Prototype source:** `arch_hiero/src/app/diagrams/deployed-component/`,
`model/deployed-component-diagram.ts`, `model/tech-stack.ts`,
`utils/deployed-component-{layout,svg,drawio}.ts`

Shows how a system is deployed: horizontal **layers** (such as Web, API, Data), each holding its
**components** side by side. Each component shows how it's reached and secured, a bulleted
description, its tech stack logos, and its instance count.

## Elements

| Kind | Label | Can contain | Notes |
|---|---|---|---|
| `layer` | Layer | component | Header is 50 (40 with no characteristics), and 10 more when any of its components has protocols, so the protocols bar standing over a component's top keeps the gap under the layer's name that a component without one has. Padding 20. Sized by its contents, so it can't be resized. |
| `component` | Component | – | Has a description. Sized by its description. |

This type has no free placement. Everything is **arranged** automatically:

- Layers stack from the top-left (20,20), one grid cell in, with a 20 px gap. They're all as
  wide as the widest one needs, and at least 860 px wide.
- The order of layers is by vertical middle, and the order of components within a layer is by
  horizontal middle. Ties keep the list order, so the list order must be stored.
- Components in a layer sit side by side with 20 px gaps, all as tall as the tallest.
- A component outside any layer goes into the nearest layer. With no layers at all, components
  stay where they are.
- **Component size:** 260 px per description column. A description goes to two columns when it
  has more than 4 bullets, and the first column takes the extra one if the count is odd. Height
  = protocol-bar inset (10) + name (40) + 2×10 padding + rows×20 (at least 4 rows) + footer (40).

## Component anatomy (top to bottom)

1. **Protocol bar:** 20 px high, raised 10 px so it straddles the top edge. The protocols are
   side by side, separated by slanted dividers.
2. **Name:** 40 px, with a divider under it.
3. **Description:** one bullet per non-empty line, in 1 or 2 columns.
4. **Footer:** 40 px, with a divider over it.
   - Tech-stack logos: 24 px boxes holding an 18 px logo, with 6 px gaps. Only as many as fit.
   - The instance count, in an oval against the right edge, only when it's more than 1. A
     count can also be a minimum, shown as "50+", or a range, shown as "50–100" (new in Rust).

**Layer anatomy:** a characteristics bar straddling the top edge (only when the layer has
characteristics), then the layer name.

## Colors (fixed in the editor and in exports, regardless of app theme)

| Use | Color |
|---|---|
| Layer fill / border | `#e6e6e6` / `#b3b3b3` |
| Bars and the instance oval | `#f5f5f5` |
| Characteristics bar border and separators | the layer's border |
| Protocol bar border and separators | the component's border |
| Logo boxes | `#ffffff`, white on the dark canvas too, so dark logos show |
| Text | `#1b1f24` |

Each component's own colors depend on its **Type**:

| Type (`dependency`) | Label | Fill | Border |
|---|---|---|---|
| (unset) | Core Component | `#d5e8d4` | `#82b366` |
| `internal` | Internal Dependency | `#fff2cc` | `#d6b656` |
| `external` | External Dependency | `#f8cecc` | `#b85450` |

These fills are also used by physical zone colors, so the table lives in
`hiero-core::palette`.

## Line weight

Settings, on its Appearance tab, offers **Line thickness**: *Thin* (1 px), *Medium* (1.5 px), or *Thick* (2 px),
stored as the diagram's `lineWeight`. New diagrams, the samples, and imported files that don't
set it start at *Medium*; a diagram from before the setting existed keeps its old look (*Thin*)
until it's changed, and exports always write it. Every line of its elements is drawn that thick,
the same in every diagram type, in the editor and the exports: layers, components and their
dividers, characteristics and protocol bars with their separators, logo boxes, and the instance
oval.

## Canvas

The area elements can be placed on grows and shrinks with what's on it, in every direction:
while editing, the editor's paper is what's drawn with 120 px of room on all four sides, out to
whole grid steps, and at least 1600 × 1000 px. It starts at the top-left corner while what's
drawn does, so dropping a shape on an empty diagram never moves it, and grows up and to the
left, past it, when elements are moved there; what's on screen stays put as it grows. The
paper always fills the window, and dragging something near or past the window's edge scrolls
that way, so there's always room to take it further. Nothing is stored for it: a
`canvasWidth` or `canvasHeight` in a file from before is ignored, and left out of the file
written. Exports are cropped to what's drawn, as before.

## Element properties

| Field | Applies to | Rule |
|---|---|---|
| Name | both | Required, at most 100 characters |
| Characteristics, separated by commas | layer | At most 200 characters, e.g. "Internet facing, PCI DSS". Stored as `string[]`. |
| Layer | component | A select of the layers |
| Type | component | Core Component / Internal Dependency / External Dependency |
| Protocols and security, separated by commas | component | At most 100 characters, e.g. "HTTPS, JWT, XSRF". Stored as `string[]`. |
| Description, a bullet on each line | component | At most 2000 characters |
| Instance count | component | A whole number from 1 to 9999, a minimum such as `50+`, or a range such as `50-100` (first number smaller). Unset means 1. |
| Tech stack | component | Checkboxes grouped by category (Cloud, Operating System, Database, Middleware, Frameworks, Languages, Browsers). Groups are collapsed until opened, and each group header shows how many are chosen. Stored as an array of tech ids. An id that isn't in the catalogue is refused. |

## Tech stack catalogue

The prototype has 92 technologies, each with an id, label, category, and 18×18 PNG logo stored as
a base64 data URL in `model/tech-stack.ts`. For Rust:

- A one-off script extracts them to `crates/diagrams/hiero-deployed/assets/tech/<id>.png`, plus a
  generated `tech_stack.rs` table (`id`, `label`, `category`, `include_bytes!`).
- The editor turns each logo into an egui texture once. Exports embed the PNG as a data URL, as
  the prototype does.
- The ids must match the prototype's exactly, so imported prototype files keep their logos.

## Interaction specific to this type

- Adding from the palette puts a component after the selected component, or at the end of the
  selected layer. A layer goes at the bottom.
- **Layers:** drag one up or down, or use the up and down arrow keys, to reorder it.
- **Components:** drag one to its new position. Left and right arrow keys swap it with its
  neighbour. Up and down arrow keys move it to the layer above or below, as close to its current
  position as it can go.
- Removing a layer removes its components.
- Multi-select can drag elements together and delete them together.
- The accessible description reads like "API, 2 of 3 in Web" or "Web, layer 1 of 2".

Implementation note: reordering is done by rewriting positions with `in_order(layers,
components)`, then re-running `arrange`. Order is derived from position, so storing positions
plus list order is enough.

## Export

This type has its own SVG and draw.io writers (`deployed_components_to_svg`,
`deployed_components_to_drawio`), because its anatomy doesn't match the shared element looks.
Text is fitted with `fit_text`, which truncates with an ellipsis.

Both exports, and viewing, put a legend 20 px to the right of the layers (the gap between
layers), its bottom level with the drawing's, or level with its top when the legend is the
taller: a 320 px wide card like the conceptual diagram's, its border as wide as the diagram's
lines, with the Core Component, Internal Dependency, and External Dependency colors one under
another, each in its own border, then, under a bold "Technology Stack" heading, each logo the
diagram shows, once, two to a row, in the catalogue's order, with its name (on the canvas, each
on a white chip, so dark logos show in the dark theme; exports have no chips). A logo that doesn't
fit in its component's bottom bar isn't shown, so it isn't listed. The bottom band has the date
and the version shown, as the conceptual legend's does. Editing shows no legend.

## Stored data

```jsonc
// layer props
{ "characteristics": ["Internet facing", "PCI DSS"] }
// component props
{ "description": "Line 1\nLine 2", "protocols": ["HTTPS", "JWT"],
  "techStack": ["java", "docker"], "dependency": "external", "instanceCount": 3 }
{ "instanceCount": "50+" }  { "instanceCount": "50-100" }  // a minimum or a range is text
```

There are no connections. The prototype leaves the `connections` key unset for this type; the
Rust version stores none and writes no `connections` key on export.

Rust shape: `Element<DeployedKind, DeployedProps>`, with `DeployedProps { characteristics, protocols, tech_stack, dependency, instance_count }` flattened beside the fieldless kind enum. There are no arrows: no kind connects to anything, so the arrow tools never appear, and the registry and MCP server refuse arrows for this type.

## Parity checklist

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
- [ ] Custom SVG and draw.io export that match the prototype — *the writers are line-by-line ports of the prototype's and are unit-tested, but haven't yet been compared with files the prototype exported*
