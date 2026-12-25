# C4 models

A C4 model (`c4-model`) keeps one model and draws every view from it, so a system renamed or a
relationship added shows on every view at once, and it exports to Structurizr whole. Prefer it
to separate C4 diagrams when the user wants the whole architecture, several levels, deployment,
or Structurizr; use `c4` diagrams for a one-off picture laid out by hand.

1. **Start it:** `create_diagram` with `type: "c4-model"` (it starts with a small starter model),
   or `import_structurizr` with `as_model: true` for a workspace the user has.
2. **Write the model as DSL:** for a model built from scratch, the quickest way is a whole
   Structurizr `workspace.dsl` given to `replace_c4_model_source` (`keep_layout` keeps where
   elements are in views of the same keys). It's read as Structurizr 6.2 reads it, and a
   mistake is named with its line. Give elements identifiers and relationships descriptions
   that read as sentences, tag containers by their shape (`tags "Database"`) and call
   `edit_c4_model` with `load_default_styles` to draw them so. A DSL can't include other files
   here, and nothing is fetched from the web.
3. **Change it:** `edit_c4_model` takes a batch of `ops`, all or nothing, as `edit_diagram` does,
   with `ref`s and `"$name"`: `add_element` (`type` `person`, `softwareSystem`, `container`,
   `component`, or `element`, with `parent_id` for a container's system or a component's
   container), `update_element`, `add_relationship` (one between what's inside systems or
   containers implies one between those too, and is copied onto their deployed instances),
   `update_relationship`, `delete` (elements with what they hold, and relationships),
   environments (`add_environment`, `rename_environment`, `duplicate_environment`,
   `delete_environment`), deployment (`add_deployment_node`, `add_infrastructure_node`,
   `add_instance`, `move_deployment`, `set_instance_of`, `hide_in_deployment`,
   `show_all_in_deployment`), and looks (`set_style`, `load_default_styles`, `set_display` for
   `compact` and `line_weight`). Ids are the model's, as `get_c4_model_source` (`json`) and
   `get_c4_model_view` give them.
4. **Check the views:** `get_c4_model_view` without `view` lists them by key (`context`,
   `container-<system id>`, `component-<container id>`, `deployment-<environment>`); with a key
   it gives the view as drawn: each element by model id, with where it's laid out, and each
   relationship, implied ones marked. Views without places are laid out automatically.
5. **Arrange:** `update_c4_model_view` with `lay_out: true` lays a view out again, and `places`
   (by model id, in the view's pixels) moves elements; positions are kept in the workspace, as
   Structurizr keeps them. Look at a view in the app with `ARCH_HIERO_OPEN` set to the model's
   name and `ARCH_HIERO_SELECT` to an element's name, which shows its most detailed view.
6. **Export and keep:** `export_c4_model_view` gives one view as SVG or every view as one draw.io
   file, `export_structurizr` the workspace, and `snapshot_c4_model` saves each view, as drawn
   now, as a C4 diagram under the model. Then `save_version`.
