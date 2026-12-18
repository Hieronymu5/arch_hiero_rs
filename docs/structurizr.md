# Structurizr import and export

[Structurizr](https://structurizr.com) describes software architecture as a C4 model, in its
DSL or as JSON, with views of it. Arch Hiero imports a whole workspace as a **C4 model**, to
edit and take snapshots of, or as a tree of **C4 diagrams**, and exports a C4 model, or a C4
diagram with the diagrams under it, as a workspace. This follows the prototype's Structurizr
help page.

The code: `hiero-core/src/structurizr/` (the workspace's types, its JSON, the DSL parser and
writer, and the C4 model's `model/`), `hiero-registry/src/structurizr_import.rs`,
`structurizr_export.rs`, `import_files.rs`, and `c4_model.rs`.

## Importing a workspace

Choose **Import Diagram** on the diagram list, and pick one of:

- a zip of the workspace's folder, with its `workspace.dsl` or `workspace.json` and the files
  it includes;
- a `.dsl` file, with the files it includes, picked together (a `workspace.json` picked with it
  gives the layout);
- a `workspace.json`, as Structurizr saves it.

The DSL is read as Structurizr 6.2 reads it (checked against a corpus of 88 workspaces), and a
mistake in it is named with its line. Nothing is fetched from the internet: a URL in `!include`
or `workspace extends` isn't followed, and themes and icons on the web aren't fetched.
`!script`, `!plugin`, and `!components` run code, so a workspace using them isn't imported.

The import asks how to bring the workspace in:

- **C4 diagrams, one for each view:** the tree of diagrams below, each a drawing of its own. It
  also asks which views, filtered views as scenes or diagrams, dynamic views as sequence or C4
  diagrams, and, when the workspace says where its elements are, whether to keep its layout.
- **One C4 Model:** the whole workspace as one diagram: its model, views, deployment, and
  styles, edited there, its DSL and JSON shown and changed there (see
  [diagrams/c4-model.md](diagrams/c4-model.md)).

Importing the same workspace again updates what an earlier import made, unless you ask for
copies. The dialog previews the diagrams, and lists what won't come over as it was.

### What each view becomes

| Structurizr view | Arch Hiero diagram |
| --- | --- |
| System landscape | The C4 diagram at the top. Without one, the default view, or the only view of the whole model or a system, is at the top; with several, a landscape of the whole model is made for them. |
| System context | A C4 context diagram, under the landscape. The system opens it. |
| Container | A C4 container diagram, under the system's context diagram. |
| Component | A C4 component diagram, under the container diagram. The container opens it. |
| Deployment | A C4 deployment diagram, with deployment nodes as boundaries. |
| Dynamic | A sequence diagram, or, if you choose, a C4 diagram with numbered steps. |
| Filtered | Scenes on the diagram it filters, with an Everything scene last, or, if you choose, diagrams of their own. |
| Custom | A C4 diagram of its custom elements. |

Styles come over as colors, borders, opacity, and shapes. A relationship's routing on a view, or its style's (Direct, Orthogonal, or Curved), becomes its line style (straight, elbowed, or curved), and its vertices its corners, kept where the view's elements are placed; exported, each arrow's line style and corners go back on its view. Animation steps become scenes. Tags,
links, properties, and perspectives are kept on each element and relationship, and can be
changed in its properties. While viewing, choose a perspective to see each element's value from
it. On a deployment view, an instance has the perspectives of the container or system it's an
instance of too, as Structurizr shows them, its own winning over those of the same name;
exported, it keeps only its own. Icons a workspace holds, as data, come over too.

### Not imported

- Image views, documentation, and decision records.
- Themes and icons on the web.
- Health checks, users, visibility, and scope.
- Relationship styles' thickness and color.
- Text longer than Arch Hiero keeps, which is shortened.

## Exporting to Structurizr

On a C4 diagram or a C4 model, choose **DSL** or **JSON** in the toolbar's Download menu: its Structurizr `.dsl`
file, or its `.json` workspace, which holds where each element is. Structurizr Lite and
on-premises read either. A C4 diagram's DSL lays every view out automatically, as it holds no
positions. What wasn't exported as drawn is counted in the message the download shows.

- **A C4 diagram:** it and every diagram under it become one model. An element's place in it
  comes from the boundaries round it, or from the element that opens its diagram. The same
  element on several diagrams is one element: those with the same model id, else those of the
  same kind and name in the same place. Each C4 diagram becomes a view, and each sequence
  diagram a dynamic view. Colors, container types, and shapes become tags with styles. Scenes
  become animation steps, each adding what its scene shows.
- **A C4 model:** its workspace, with the relationships its model implies written out (as
  `!impliedRelationships false`), so Structurizr shows what Arch Hiero shows.

### Not exported

- Sizes of elements, and how thick lines are.
- Diagrams that aren't C4 or sequence diagrams.
- Arrows to or from a group.
- Elements a Structurizr view of their kind can't show, such as a person on a deployment
  diagram.

The top of `workspace.dsl` lists what wasn't exported as it was drawn.

## Agents

`import_structurizr` takes a `path` or the DSL or JSON as `text`, with `views`, `filtered`,
`dynamic`, `layout`, `copies`, and `as_model`. `export_structurizr` returns a C4 diagram's or
C4 model's workspace as DSL (laid out automatically, as the DSL holds no positions) or JSON, or
writes the zip. A C4 model's own tools are listed in [diagrams/c4-model.md](diagrams/c4-model.md).

## Example

This workspace imports as two C4 diagrams, the context diagram at the top and the container
diagram under it, or as one C4 model with those two views:

```
workspace "Shop" {
    model {
        customer = person "Customer"
        shop = softwareSystem "Shop" {
            web = container "Web" "Takes orders" "Angular"
            db = container "Orders" "Keeps orders" "PostgreSQL" {
                tags "Database"
            }
        }
        customer -> web "Places orders with"
        web -> db "Saves orders in"
    }
    views {
        systemContext shop "Context" {
            include *
            autoLayout
        }
        container shop "Containers" {
            include *
            autoLayout
        }
        styles {
            element "Database" {
                shape Cylinder
            }
        }
    }
}
```
