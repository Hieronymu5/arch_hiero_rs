# Entity relationship diagram

**Type id:** `erd` · **Has arrows:** yes (relationships) · **Custom colors:** no · **Line weight:** medium by default
**Rust crate:** `crates/diagrams/hiero-erd`; its tables are in `hiero-core`'s `table.rs`, its crow's feet in `crows_foot.rs`
**Reference:** the prototype's `model/erd-diagram.ts`, `utils/erd/`, and `utils/diagram-drawio/table.ts`

A database's tables and views, each listing its attributes with their types and keys, joined by
relationships with a crow's foot at each end for how many rows they join there.

## Elements

| Kind | Fill | Border |
|---|---|---|
| `table` | `#dae8fc` | `#6c8ebf` |
| `view` | `#d5e8d4` | `#82b366`, dashed (`6 4`) |

- A band 34 px tall in the kind's fill holds the name (15 px, bold, centred). Under it, each
  attribute has a row 20 px tall, on white, and 6 px are free under the last.
- A row has a column for its keys (`PK`, `FK`, or `PK, FK`), with a line after it, when any
  attribute has one; then its name; then its type. Types line up halfway across the table, or
  further right after a long name, or further left for a long type.
- A required attribute's name is semibold. An optional one's has `?` after it, and its row's
  text is dimmed to 70%. A primary key's name is underlined, and it's always required.
- The height always follows the attributes and is never stored. Only the width can be resized,
  down to what the text needs (at least 120); until it is, a table is at least 160 wide.
- A new table starts with `id`, an `int` primary key. A new view starts with no attributes.

Properties list the attributes: name, type, PK, FK, Required (ticked and disabled for a primary
key), Move Up, Move Down, and Remove, then Add Attribute. An attribute with a type or a tick
needs a name.

## Relationships

- Any table or view joins any other, as often as needed, such as an order's billing and shipping
  address. One can also join itself, such as an employee's manager, from Add relationship in its
  properties; dragging never does that.
- A new one is elbowed, from one and only one to zero or many. It usually runs from the table
  referred to, with its primary key, to the one with the foreign key.
- The round handle to draw one from is on the middle of the table's right edge. The handles that
  resize it, across only, are on its top-left and bottom-right corners, clear of it.
- The cardinality at each end is chosen in the toolbar or its properties.
- Its text (at most 100 characters) wraps, sits on the middle of its line, and can be moved
  along it.
- Elbowed ones between the same two tables turn up to 26 px apart, so they don't run over each
  other. One with corners set by hand, or a pinned end, keeps its own way.
- One from a table to itself loops round a corner, 30 px out: top right, bottom right, top left,
  bottom left, then round again 14 px further out. It's elbowed or curved, never straight.

| Cardinality | At the table | draw.io |
|---|---|---|
| `zero-or-one` | a circle over a bar | `ERzeroToOne` |
| `many` | a fork | `ERmany` |
| `one` | a bar | `ERone` |
| `one-only` (the source's default) | two bars | `ERmandOne` |
| `zero-or-many` (the target's default) | a fork and a circle | `ERzeroToMany` |
| `one-or-many` | a fork and a bar | `ERoneToMany` |

## Export

- **SVG:** the scene, with the crow's feet drawn as shapes, not markers.
- **draw.io:** draw.io's own table shape, with a row for each attribute and a cell for its keys,
  name, and type, so it can be edited there. A curved relationship from a table to itself keeps
  its corner as a waypoint.

## Data

What `props` hold is in
[the generated reference](../../.agents/skills/arch-hiero-app/references/types/erd.md).
A key flag, `required`, or a cardinality at its default is left out. Conceptual entities have
attributes too, but no keys.
