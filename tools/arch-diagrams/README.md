# Architecture diagrams of Arch Hiero

Generates `Arch Hiero - Application View.zip`, a diagram of this app's own architecture that
Import Diagram opens:

- **Application View:** the app's parts (pages, editor, engine, store, MCP server, ...).
- **A view for each part:** its modules, opened from the part's box.
- **An entity diagram for each Rust type named in a view:** the type, the types it holds (one
  to many for a list or map), and each one's fields.
- **Perspectives:** Role, Runs in, UI, Size, Commits, and Crate.

```sh
tools/arch-diagrams/build.sh            # writes target/arch-diagrams/Arch Hiero - Application View.zip
tools/arch-diagrams/build.sh out.zip
```

Each import adds a new copy, so delete the old one in the app first.

## Files

- `rust_types.py`: indexes the workspace's structs and enums (docs, fields, variants) into
  `types.json`.
- `make_views.py`: the views, written by hand: what each part holds and does, and the
  perspectives' values (`ROLES`, `CRATES`, `CUSTOM_CRATES`, ...). Update it when parts are added,
  moved, or renamed.
- `entity_views.py`: lays out the entity diagrams: parents above children, elbowed lines, and
  ends spread along a shared side.
- The registry's `kinds` example (`crates/hiero-registry/examples/kinds.rs`) writes `kinds.json`,
  each diagram type's kinds of element and the name of its kind enum.

Run the Python with `python3 -I`. The Size and Commits values are written in `make_views.py`,
so they go stale. Recount them when they matter.
