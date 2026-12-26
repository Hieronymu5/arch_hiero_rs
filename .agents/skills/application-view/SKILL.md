---
name: application-view
description: Generate a linked set of architecture diagrams of a codebase in Arch Hiero, through its local MCP server - an Application View of its modules in horizontal layers, a view of each module, an entity diagram for each core type, a database ERD when there's a real database, and engineering perspectives (Layer, Domain, Size & Complexity, Velocity, Tests, and Security). Use when the user asks for an application view, a module architecture overview, or a drill-down set of architecture diagrams of a codebase.
argument-hint: "[the repo to draw, and where to save the diagrams]"
---

# Application View

Builds a linked overview of an application in Arch Hiero, saved in its database and exported as a `.zip` with every diagram, plus SVG and draw.io. Read the `arch-hiero-app` skill first: it has the MCP tools, the edits, and how arrows attach. (This repo's own overview comes from `tools/arch-diagrams/build.sh` instead.)

## The views

1. **Application View** (`conceptual`), the root: actors and what they do along the top, the application in the middle with its modules in layers, and its core entities and storage along the bottom.
2. **A view of each module** (`conceptual`), opened from the module's component: its callers above, the module with its main parts in the middle, and what it depends on below. Entities in it open their entity views.
3. **An entity view of each core entity** (`conceptual`, with `show_entity_attributes`), opened from the entity, in the Application View and wherever else it's drawn: the entity among those related to it, each with its attributes and their types.
4. **Database ERD** (`erd`), only when the code defines a real database schema (migrations, ORM entities, SQL DDL): opened from the Database component, with every table and view.

`references/layouts.md` has the positions, sizes, and arrows, and `references/perspectives.md` the perspectives and their colors.

## 1. Learn the codebase

Map it into 8 to 14 modules that match its real structure. Then find:

- **Actors and actions:** 4 to 8 distinct things users or agents do with it.
- **Core entities:** 3 to 6 main types, with their key fields and relations.
- **Storage:** files, browser storage, or a cache is `componentType: "storage"`, and a database with a schema is `"database"`. For a database, list its tables, columns, keys, and cardinalities.
- **Security**, where it applies: sign-in, input checks, trust boundaries, sandboxing, and secrets.

## 2. Measure it

Write the modules to a JSON file outside the repo, as the script's first lines show, and run:

```bash
python3 -I .agents/skills/application-view/scripts/collect_metrics.py --repo <repo-root> --modules <modules.json>
```

It prints each module's files, lines, commits, tests, and which modules it calls and is called by (`fanOut`, `fanIn`). It also prints the cognitive complexity of its functions, for Rust and Python only: the worst score (`maxCognitive`), how many are over 15 (`functionsOverLimit`), and the three worst (`worstFunctions`). For other languages it's `null`, with the files counted in `cognitiveUnmeasuredFiles`: `references/perspectives.md` says what to do then. Calls come from relative JavaScript and TypeScript imports only: when `importsRead` is 0, read the code's own imports or manifests to work them out. Check `unmatched` for files no module holds.

Place the modules by them: entry points, with a low `fanIn`, in the top row; features and domain logic in the middle; services and storage many others call at the bottom; and support, tools, and adapters in a column on the right.

## 3. Build the diagrams

1. `create_diagram` the root (`conceptual`), and keep its id.
2. Create each other diagram with `parent_id` set to the root's id, so it's a sub diagram of it: the entity views, the ERD if there is one, then the module views. Build each with one `edit_diagram` batch. For the entity views, also call `update_diagram_details` with `show_entity_attributes: true`.
3. Fill in the root: add the `application` and `resize_element` it before adding what goes inside with `parent_id`. Give each module a description and `perspectives`.
4. Link them: `update_element` with `sub_diagram_id` on each module and the Database, and on every entity that has an entity view, in every diagram but that view itself.
5. `save_version` on each diagram.

## 4. Check and export

1. Look at each diagram, as `arch-hiero-app` says under "Check, fix, and export". Look for boxes that overlap, text that's cut off, and arrows that bend for no reason or cross an element.
2. Check each diagram against the modules file and the metrics:
   - Every entity with an entity view opens it, in every diagram but that view.
   - Every component is a real module, storage, or database. A summary box such as "6 more modules" fails.
   - Each module view's arrows match the module's `calledBy` and `calls`, or what you read in the code when `importsRead` is 0, with none missing or extra, and each has a label.
3. `export_diagram` the root as `zip`, which holds its sub diagrams too, and as `svg` and `drawio`, to a folder of its own in the user's Downloads, such as `/Users/<name>/Downloads/shop-application-view/`, unless they named another place. Create the folder first, and give each `path` in full. If the folder already exists, replace its files (`overwrite: true`) only when making the same set again; otherwise add a number to the name. Never export into the repo, and keep working files, such as the modules file, in a temporary folder. Check that the result lists every view.
4. Tell the user which diagrams there are, and which numbers were counted and which you judged.
