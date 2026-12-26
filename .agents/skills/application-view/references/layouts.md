# Diagram Layout Conventions

Positions snap to 10 pixels and sizes to 20. Resize a container before adding elements inside it
with `parent_id`.

## 1. Application View (Root — `type: "conceptual"`)

```text
  [Actor 1]   [Actor 2]   [Actor 3]   [Actor 4]   [Agent / Bot]     y = 20
      |           |           |           |             |           (vertical arrows)
      v           v           v           v             v
+---------------------------------------------------------------------------------+  y = 180
|                                  Application                                    |
|                          <concise app description>                              |
|                                                                                 |
|  TOP ROW (UI / Entry / Low fan-in, High fan-out)            | SIDE COLUMN       |  y = 260
|  [Shell / Routes]  [Feature Views]  [Page / Shell]          | (Support & Utils) |
|                                                             | [Support / Prefs] |
|  MIDDLE ROW (Domain / Feature Logic / Editors)              |                   |  y = 370
|  [Domain Mod A]    [Domain Mod B]   [Domain Mod C]          | [Export & Utils]  |
|                                                             |                   |
|  BOTTOM ROW (Core Services / High fan-in / Storage-facing)  | [API / MCP / Ext] |  y = 480
|  [Core Services]   [Shared Engine]  [Data Access / Repo]    |                   |
|                                                                                 |
|  ENTITIES & STORAGE STRIP                                                       |  y = 630
|  [Entity 1]  [Entity 2]  [Entity 3]  [Entity 4]      [Storage]  [Database*]     |
+---------------------------------------------------------------------------------+
```

- **Actors row (`y = 20`)**: One `actor` per distinct user/agent capability (use
  `props: { agent: true }` for bots/AI agents, `group: true` for teams). Space centers at
  least 140–150 px apart so vertical arrows into the `application` container stay straight
  (`mode: "manual"` for human actions, default solid for automated/agent calls).
- **Application container (`x = 20, y = 180`)**: Width spans all module columns + side column +
  60 px margins; height fits all module rows + 60 px gap + bottom entity/storage strip + 40 px
  bottom padding.
- **Module boxes (`kind: "component"`, `240 × 80`)**:
  - Main layer columns on the left (3 columns × 240 px, 20 px horizontal gaps, 110 px row pitch).
  - Support & utilities column separated on the right by an extra 40 px visual gutter so
    cross-cutting modules stand out cleanly from the primary horizontal layers.
  - Every module has a short, functional 1-line description (≤ 55 chars so it never clips),
    perspectives, and `sub_diagram_id` linking to its Module View.
- **Entities & Storage strip (`y = bottomModuleRowY + 140`)**:
  - Core domain `entity` boxes (`160 × 80`, 20 px gap), each linking via `sub_diagram_id` to its
    Entity Detail View.
  - Storage (`kind: "component"`, `props: { componentType: "storage" }`) and/or Database
    (`kind: "component"`, `props: { componentType: "database" }`) on the bottom right.
    When an ERD exists, link `Database` via `sub_diagram_id` to the ERD diagram.

## 2. Component / Module View (`type: "conceptual"`)

One sub-diagram per module (`<Module Name> — Module View`), wrapped inside an `application`
container named after the application:

```text
+-----------------------------------------------------------------------------+  x = 20, y = 20
|                                Application                                  |
|                                                                             |
|   UPSTREAM CALLERS (modules calling this module)                            |  y = 90
|   [Caller 1]          [Caller 2]          [Caller 3]                        |
|       |                   |                   |                             |
|       v                   v                   v                             |
|   +---------------------------------------------------------------------+   |  y = 240
|   |                        <Focused Module>                             |   |  (w = 960+, h = 160)
|   |   [Internal Entity / Sub-part 1]   [Internal Entity / Sub-part 2]   |   |  y = 300
|   +---------------------------------------------------------------------+   |
|       |                   |                   |                |            |
|       v                   v                   v                v            |
|   DOWNSTREAM DEPENDENCIES                                 STORAGE / DB      |  y = 470
|   [Dep 1]             [Dep 2]             [Dep 3]         [Storage / DB]    |
+-----------------------------------------------------------------------------+
```

- **Upstream callers (`y = 90`, `180 × 80`)**: Space 200 px apart horizontally; arrows point down
  into the focused module with concise 1–2 line action labels (e.g., `"Route to\neditor"`).
- **Focused module (`y = 240`, `kind: "component"`, height `160–180`)**: Wide enough to span all
  callers above and dependencies below so every arrow runs vertically straight! Put 2–4 key
  internal `entity` (data class/struct) or `process` (class, service, or function) elements
  inside it with `parent_id`. A component can't hold another component, except a database or
  storage.
- **Entity links:** Put each core entity inside the module that defines it, and link it to its
  Entity Detail View via `sub_diagram_id`, as on the Application View. Entities without a view of
  their own stay unlinked.
- **Downstream dependencies (`y = 470`, `180 × 100`)**: Left side for internal module calls;
  right side for `Storage` / `Database` (`componentType: "storage" | "database"`), labeled
  `"Save / Load"` or specific read/write actions.
- **Busy modules:** Draw every caller and every dependency as its own `component`, with its real
  name, a labelled arrow, and its perspectives, however many there are. Keep each side in one row,
  most imports first, and widen the focused module and the `application` container to fit
  (220 px per box). Never group modules into a summary box such as "6 more modules": it isn't a
  module, and it hides the ones readers came to find. The same goes for every other diagram.
- **Cross-links:** Optionally link caller/dependency boxes to their own Module Views via
  `sub_diagram_id` for seamless lateral navigation.

## 3. Entity Detail View (`type: "conceptual"`, `show_entity_attributes: true`)

One sub-diagram per core entity (`<Entity> — Entity View`), with `show_entity_attributes: true`
enabled so Arch Hiero renders the two-column attribute list (`name` left, `type` aligned halfway).

Link each related entity that has an Entity Detail View of its own to it via `sub_diagram_id`, so
readers can move from entity to entity. Don't link the focal entity to its own view.

### 3×3 Compass Grid & 1-Bend Routing Rule

Always place related entities on a **3-column × 3-row aligned compass grid** around the focal
entity so columns line up cleanly, **no line ever crosses another element**, and every arrow has
**0 bends (straight)** or **at most 1 bend (clean L-elbow)**:

```text
  [NW: col 0, row 0]        [N: col 1, row 0]         [NE: col 2, row 0]
          |                         |                         |
          +-------                  |                  -------+
                  |                 |                 |
  [W: col 0, row 1] --- [FOCAL ENTITY: col 1, row 1] --- [E: col 2, row 1]
                  |                 |                 |
          +-------                  |                  -------+
          |                         |                         |
  [SW: col 0, row 2]        [S: col 1, row 2]         [SE: col 2, row 2]
```

- **Align columns strictly:** All left-column entities (`NW`, `W`, `SW`) share the same left `x`;
  all center-column entities (`N`, `Focal`, `S`) share the same horizontal center (or left `x`);
  all right-column entities (`NE`, `E`, `SE`) share the same left `x`.
- **Fill cardinal & middle-side slots before adding a 4th box to any row:** Place up to 8
  neighbors around the focal entity using `N`, `S`, `W`, `E`, `NW`, `NE`, `SW`, `SE`—never pack
  4+ boxes into the bottom or top row where an outer arrow would have to cut across a neighbor.
- **0-bend straight arrows for cardinal neighbors (`N`, `S`, `W`, `E`):** Center-align `N`/`S`
  with the focal entity horizontally and `W`/`E` vertically so straight arrows run dead straight.
- **1-bend L-elbow arrows for corner neighbors (`NW`, `NE`, `SW`, `SE`):** Use `routing: "elbow"`
  with perpendicular `sourceAnchor` and `targetAnchor` so Arch Hiero draws a single crisp 90° bend
  that stays clear of `W` and `E`:
  - `SW`: `sourceAnchor: { side: "left", offset: 0.85 }`, `targetAnchor: { side: "top", offset: 0.5 }`
  - `SE`: `sourceAnchor: { side: "right", offset: 0.85 }`, `targetAnchor: { side: "top", offset: 0.5 }`
  - `NW`: `sourceAnchor: { side: "left", offset: 0.15 }` (or `"top"` at `0.15` when `W` sits high),
    `targetAnchor: { side: "bottom", offset: 0.5 }`
  - `NE`: `sourceAnchor: { side: "right", offset: 0.15 }` (or `"top"` at `0.85` when `E` sits high),
    `targetAnchor: { side: "bottom", offset: 0.5 }`
- **Vertical & horizontal spacing:** Leave ≥ 140 px open channel between rows (accounting for
  expanded attribute height: `~46 + 18 * attrCount` px) and ≥ 120 px between columns so labels
  (`labelPosition: 25–50`) sit cleanly on a straight segment with zero overlap.
- **Box widths:** Types start halfway across the box, so size each box to its longest type name:
  about `2 * (7 * characters + 20)` px, rounded up to 20. 300 px (neighbors) and 360 px (focal)
  suit most; names of 30+ characters need 460–480 px. Keep one width for all neighbors in a
  view, and widen the column pitch to match. Fix a type that's cut off by widening the box, not
  by abbreviating the type.
- **Keep `W` and `E` vertically centered on the focal entity** (or slightly above the `SW`/`SE`
  exit anchor) so `SW`/`SE` horizontal legs exit below `W`/`E` and `NW`/`NE` legs exit above
  `W`/`E` without ever touching them.

## 4. Database ERD (`type: "erd"`, when a real database exists)

One sub-diagram (`<App Name> — Database ERD`) linked from the `Database` component:

- Add one `table` (or `view`) per database table/view, passing full ordered `attributes`
  (`{ name, type, required, primaryKey, foreignKey }`).
- Lay out core aggregate tables in the center/top on aligned columns and lookup/join tables
  around them with generous spacing (≥ 260 px horizontal pitch, ≥ 240 px vertical clearance
  accounting for column count) so arrows never cross tables and keep to 0–1 bends where possible.
- Draw relationships from the **primary key's table** to the **foreign key's table** with
  explicit `sourceCardinality` and `targetCardinality` (`one-only`, `zero-or-one`,
  `zero-or-many`, `one-or-many`, `one`, `many`), `routing: "elbow"`, and perpendicular
  `sourceAnchor` / `targetAnchor` for clean 1-bend L-elbows on diagonal joins.
