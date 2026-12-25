# Structurizr

- **Import:** `import_structurizr` takes a `workspace.dsl` (with the files it includes, from a
  zip or beside it), a `workspace.json`, or a zip, by `path`, or the DSL or JSON as `text`.
  Without `as_model`, each view becomes a C4 diagram in a tree: the landscape at the top,
  context diagrams under it, container and component diagrams under those, which the elements
  that open them link to; `views` picks which, `filtered` makes filtered views `"scenes"` (the
  default) or `"diagrams"`, `dynamic` makes dynamic views `"sequence"` diagrams (the default) or
  `"c4"` diagrams with numbered steps, and `layout` keeps the workspace's `"json"` positions
  (the default) or lays out `"auto"`. Importing the same workspace again updates what it made,
  unless `copies: true`. The result's `report` says what didn't come over as it was.
- **Export:** `export_structurizr` exports a C4 diagram with every diagram under it as one
  model, a view each (sequence diagrams as dynamic views), or a C4 model's workspace: `dsl`
  (every view laid out automatically) or `json` as text, or `zip` (both, the DSL headed by what
  wasn't exported as drawn, the JSON holding the layout) to `path`. Elements on several
  diagrams with the same `modelId`, or the same kind and name in the same place, are one
  element. Structurizr Lite reads the zip's DSL and takes the layout from its JSON.
