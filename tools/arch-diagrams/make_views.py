"""Builds the Arch Hiero Application View and its Component / Module views as one diagram zip."""

import importlib.util
import json
import os
import sys
import uuid
import zipfile
from datetime import datetime, timezone
from pathlib import Path

HERE = os.path.dirname(os.path.abspath(__file__))
_spec = importlib.util.spec_from_file_location("entity_views", os.path.join(HERE, "entity_views.py"))
entity_views = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(entity_views)

NOW = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%S.000Z")


def uid():
    return str(uuid.uuid4())


# The components: key -> (name, description).
COMPONENTS = {
    "pages": ("Diagram Pages", "The window: the diagram list, editing page, toolbar, settings, and history"),
    "editor": ("Diagram Editor", "The canvas, palette, and properties panel; each change one undo step"),
    "engine": ("Editing Engine", "Applies every change by the type's rules and keeps the layout"),
    "types": ("Diagram Types", "Eight types, each with its own kinds, rules, and look"),
    "layout": ("Layout & Routing", "Nests and sizes elements, lays them out, and routes arrows"),
    "scenes": ("Scenes & Exports", "One scene per diagram: painted on screen, written as SVG and draw.io"),
    "files": ("Diagram Files", "Zips a diagram with its sub diagrams; checks and imports files"),
    "c4": ("C4 Model & Structurizr", "Reads and writes Structurizr DSL and JSON; draws a C4 model's views"),
    "worker": ("Store Thread", "Saves off the UI thread and reloads changes made by the MCP server"),
    "store": ("Diagram Store", "SQLite tables of diagrams, elements, arrows, and versions"),
    "registry": ("Type Registry", "One table of types; applies agent edits with each type's rules"),
    "mcp": ("MCP Server", "arch-hiero-mcp: tools over stdio to read, edit, and export diagrams"),
}
ORDER = ["pages", "editor", "engine", "types", "layout", "scenes",
         "files", "c4", "worker", "store", "registry", "mcp"]

# Each component's role, shown as its "Role" perspective: (value, badge colour, description).
ROLES = {
    "View": ("blue", "Draws the UI people work in: windows, pages, and the canvas"),
    "Service": ("green", "Serves requests from other code or agents, applying the rules"),
    "Persistence": ("red", "Keeps diagrams and their versions on disk"),
    "Domain": ("yellow", "The diagrams' model and rules: what they hold and how they change"),
    "Library": ("grey", "Shared, UI-free code the rest builds on"),
}
ROLE_OF = {
    "pages": "View", "editor": "View",
    "engine": "Domain", "types": "Domain", "c4": "Domain",
    "layout": "Library", "scenes": "Library", "files": "Library",
    "worker": "Service", "registry": "Service", "mcp": "Service",
    "store": "Persistence",
}


def role(key):
    value = ROLE_OF[key]
    color, description = ROLES[value]
    return [{"name": "Role", "value": value, "description": description, "color": color}]



# What each component runs in, whether it uses egui, and how big it is (lines counted
# 24 Dec 2026).
FACTS = {
    "pages": {"runs": "App", "ui": ("egui", "Draws with egui"), "lines": 10079,
              "where": "hiero-app, but for its store thread and C4 model pages"},
    "editor": {"runs": "App", "ui": ("egui", "Draws with egui"), "lines": 10849,
               "where": "hiero-editor"},
    "engine": {"runs": "Both", "ui": ("UI-free", "No egui: unit-tested without a window"),
               "lines": 6585,
               "where": "hiero-core's engine, model, history, clipboard, tags, and stored"},
    "types": {"runs": "Both", "ui": ("Mixed", "Model, rules, and scene UI-free; egui only in "
                                     "each type's ui module, which the MCP server leaves out"),
              "lines": 27479, "where": "the eight crates in crates/diagrams"},
    "layout": {"runs": "Both", "ui": ("UI-free", "No egui: unit-tested without a window"),
               "lines": 6669,
               "where": "hiero-core's layout, auto_layout, routing, arrow_path, arrow_jumps"},
    "scenes": {"runs": "Both", "ui": ("UI-free", "No egui: the editor paints the scene, and "
                                      "the exports write it"),
               "lines": 13543,
               "where": "hiero-core's scene, look, figures, legend, shapes, and export"},
    "files": {"runs": "Both", "ui": ("UI-free", "No egui: unit-tested without a window"),
              "lines": 3288,
              "where": "hiero-core's file and file_check; hiero-registry's file imports"},
    "c4": {"runs": "Both", "ui": ("Mixed", "Workspace logic UI-free in hiero-core and "
                                  "hiero-registry; its pages in hiero-app use egui"),
           "lines": 30135,
           "where": "hiero-core's structurizr, hiero-registry's C4 model and Structurizr, and "
                    "hiero-app's C4 model pages"},
    "worker": {"runs": "App", "ui": ("egui", "Draws nothing: uses egui only to wake the window "
                                     "when the store answers"),
               "lines": 276, "where": "hiero-app's worker.rs"},
    "store": {"runs": "Both", "ui": ("UI-free", "No egui: unit-tested without a window"),
              "lines": 2819, "where": "hiero-store"},
    "registry": {"runs": "Both", "ui": ("UI-free", "No egui: unit-tested without a window"),
                 "lines": 2369, "where": "hiero-registry's lib and edit"},
    "mcp": {"runs": "MCP server", "ui": ("UI-free", "No egui: cargo tree finds none in it"),
            "lines": 1948, "where": "hiero-mcp"},
}

RUNS_IN = {
    "App": ("blue", "Only in arch-hiero, the desktop app"),
    "MCP server": ("green", "Only in arch-hiero-mcp, the MCP server agents run"),
    "Both": ("yellow", "In both arch-hiero and arch-hiero-mcp"),
}
UI_COLORS = {"egui": "blue", "UI-free": "green", "Mixed": "yellow"}


def size_value(lines):
    if lines < 3000:
        return "Small", "green"
    if lines < 8000:
        return "Medium", "blue"
    if lines < 20000:
        return "Large", "yellow"
    return "Very large", "red"


# Commits touching each module's files, renames followed (git log --follow), out of 342 on
# main, counted 24 Dec 2026.
TOTAL_COMMITS = 342
COMMITS = {
    "engine": 56,
    "layout": 23,
    "scenes": 84,
    "files": 33,
    "c4": 46,
    "registry": 77,
    "worker": 6,
    "editor": 134,
    "store": 46,
    "mcp": 41,
    "types": 152,
    "pages": 120,
}


def commits_perspective(key):
    n = COMMITS[key]
    if n < 25:
        color, pace = "grey", "rarely changed"
    elif n < 60:
        color, pace = "blue", "changed now and then"
    elif n < 120:
        color, pace = "yellow", "changed often"
    else:
        color, pace = "red", "changed most"
    return {"name": "Commits", "value": f"{n} commits", "color": color,
            "description": f"{n} of {TOTAL_COMMITS} commits touch its files: {pace}. "
                           f"Renames followed; counted 24 Dec 2026"}


# The crates each component's code is in, as its "Crate" perspective: (value, description).
# The entities' come from where their types are defined, as in the entity diagrams.
DIAGRAM_CRATES = sorted(p.name for p in (Path(__file__).resolve().parents[2]
                                         / "crates" / "diagrams").iterdir() if p.is_dir())
CRATES = {
    "pages": ("hiero-app", "The app's pages, toolbar, and settings, in hiero-app"),
    "editor": ("hiero-editor", "The generic egui editor, in hiero-editor"),
    "engine": ("hiero-core", "Its engine, model, history, clipboard, and tags, in hiero-core"),
    "types": (f"{len(DIAGRAM_CRATES)} diagram crates", "One crate per type, in crates/diagrams: "
              + ", ".join(DIAGRAM_CRATES)),
    "layout": ("hiero-core", "Its layout, auto_layout, routing, arrow_path, and arrow_jumps, "
               "in hiero-core"),
    "scenes": ("hiero-core", "Its scene, look, figures, legend, shapes, and export, "
               "in hiero-core"),
    "files": ("hiero-core +1", "In hiero-core and hiero-registry: hiero-core's file and file_check, and "
              "hiero-registry's file imports"),
    "c4": ("hiero-core +2", "In hiero-core, hiero-registry, and hiero-app: hiero-core's structurizr, "
           "hiero-registry's C4 model and Structurizr, and hiero-app's C4 model pages"),
    "worker": ("hiero-app", "hiero-app's worker.rs"),
    "store": ("hiero-store", "The SQLite store, in hiero-store"),
    "registry": ("hiero-registry", "Its lib and edit, in hiero-registry"),
    "mcp": ("hiero-mcp", "The arch-hiero-mcp binary, in hiero-mcp"),
}


def crate_of(key):
    value, description = CRATES[key]
    return {"name": "Crate", "value": value, "description": description}


def perspectives_of(key):
    """The Role, Runs in, UI, Size, Commits, and Crate perspectives of a component."""
    found = role(key)
    runs = FACTS[key]["runs"]
    found.append({"name": "Runs in", "value": runs, "description": RUNS_IN[runs][1],
                  "color": RUNS_IN[runs][0]})
    ui, why = FACTS[key]["ui"]
    found.append({"name": "UI", "value": ui, "description": why, "color": UI_COLORS[ui]})
    lines, where = FACTS[key]["lines"], FACTS[key].get("where")
    size, color = size_value(lines)
    about = f"About {round(lines, -2):,} lines of Rust, tests included"
    found.append({"name": "Size", "value": size,
                  "description": f"{about}: {where}" if where else about, "color": color})
    found.append(commits_perspective(key))
    found.append(crate_of(key))
    return found


# Each component's view: who calls it (with why), what it calls (with why), the entities it
# manages, and what it does with the database and the file system.
VIEWS = {
    "pages": {
        "callers": [("@user", "Lists, opens, views, and edits diagrams")],
        "callees": [
            ("editor", "Shows the open diagram, viewing or editing"),
            ("worker", "Autosaves, saves versions, loads and deletes"),
            ("files", "Imports and exports .zip and ArchiMate files"),
            ("c4", "Opens C4 models; imports workspaces"),
        ],
        "entities": [
            ("Page", "Diagram list, editing, settings, history, about"),
            ("Diagram Summary", "Name, type, and Release or Draft status"),
            ("Trail", "The diagrams the open one was reached through"),
            ("App Settings", "Theme, brightness, grid, and panel layout"),
        ],
        "storage": "Save / Load settings and files",
    },
    "editor": {
        "callers": [("pages", "Shows and edits the open diagram")],
        "callees": [
            ("engine", "Applies each change as one undo step"),
            ("types", "Draws the palette, properties, and toolbar"),
            ("scenes", "Paints the type's scene on the canvas"),
        ],
        "entities": [
            ("View", "Zoom, scroll, and the canvas's corner"),
            ("Selection", "The elements or the arrow selected"),
            ("Formatting", "Toolbar controls for what's selected"),
            ("Palette", "The kinds offered, by group"),
        ],
    },
    "engine": {
        "callers": [
            ("editor", "Applies a person's change"),
            ("registry", "Applies an agent's edit"),
        ],
        "callees": [
            ("types", "Asks what fits, connects, and where it goes"),
            ("layout", "Lays out nesting, sizes, and arrows"),
        ],
        "entities": [
            ("Element", "Kind, name, place, size, and props"),
            ("Arrow", "Two ends and the type's arrow props"),
            ("Laid Element", "Where it's drawn, its header and padding"),
            ("Undo History", "Each diagram's undo and redo, in memory"),
            ("Clipboard", "Copied elements and arrows to paste"),
        ],
    },
    "types": {
        "callers": [
            ("engine", "Checks rules, arranges, and names changes"),
            ("editor", "Draws its palette, properties, and toolbar"),
            ("registry", "Looks up its kinds, props, and rules"),
        ],
        "callees": [
            ("layout", "Routes arrows and lays out elements"),
            ("scenes", "Draws its look as a scene and draw.io"),
        ],
        "entities": [
            ("Kind", "What an element holds and connects to"),
            ("Element Props", "The type's fields, kept as JSON"),
            ("Arrow Props", "The type's arrow fields, such as mode"),
            ("Sub Type", "Such as a C4 diagram's level"),
        ],
    },
    "layout": {
        "callers": [
            ("engine", "Lays out after every change"),
            ("types", "Routes arrows; auto-lays out"),
            ("c4", "Lays out views without positions"),
        ],
        "callees": [],
        "entities": [
            ("Laid Out Rect", "An element's place, grown round what it holds"),
            ("Arrow Route", "Straight, elbowed, or curved, with corners"),
            ("Bridge Jump", "Where one arrow hops over another"),
            ("Layered Layout", "Elements in rows by what points where"),
        ],
    },
    "scenes": {
        "callers": [
            ("editor", "Paints the scene on screen"),
            ("types", "Turns elements into scene nodes"),
            ("registry", "Exports SVG and draw.io for agents"),
        ],
        "callees": [],
        "entities": [
            ("Scene", "Nodes, bounds, and colours of one diagram"),
            ("Node", "A rect, path, line, or text to draw"),
            ("Look", "An element's shape, fill, and text sizes"),
            ("Legend", "What the lines and colours mean"),
        ],
    },
    "files": {
        "callers": [
            ("pages", "Imports and exports a diagram"),
            ("mcp", "import_diagram and zip exports"),
        ],
        "callees": [
            ("registry", "Checks each file by its type's rules"),
        ],
        "entities": [
            ("Diagram File", "diagram.json, then each sub diagram"),
            ("Sub Diagram File", "A sub diagram with its parent's id"),
            ("ArchiMate Model", "An Open Group exchange .xml file"),
            ("Import Result", "What wasn't imported as it was"),
        ],
        "storage": "Read / Write .zip and .xml",
    },
    "c4": {
        "callers": [
            ("pages", "Opens C4 model pages; imports workspaces"),
            ("mcp", "Edits models; imports and exports workspaces"),
        ],
        "callees": [
            ("types", "Draws its views as C4 diagrams"),
            ("layout", "Lays out views without positions"),
        ],
        "entities": [
            ("Workspace", "A Structurizr model and its views"),
            ("Model Element", "A person, system, container, or component"),
            ("Relationship", "Who uses whom, and how"),
            ("View", "A context, container, or component view"),
        ],
        "storage": "Read / Write workspace DSL and JSON",
    },
    "worker": {
        "callers": [("pages", "Autosaves, saves versions, imports, deletes")],
        "callees": [
            ("store", "Writes so the window never waits on the disk"),
        ],
        "entities": [
            ("Request", "Save, create, delete, import, or version"),
            ("Event", "Saved, changed elsewhere, or a conflict"),
        ],
    },
    "store": {
        "callers": [
            ("worker", "Saves records and versions for the app"),
            ("mcp", "Reads and writes diagrams for agents"),
        ],
        "callees": [],
        "entities": [
            ("Diagram Record", "Name, type, parent, revision"),
            ("Element Row", "Common columns, and props as JSON"),
            ("Connection Row", "Two ends, and props as JSON"),
            ("Diagram Version", "Numbered content and its hash"),
        ],
        "database": "Save / Load, checking revisions",
    },
    "registry": {
        "callers": [
            ("mcp", "Validates and applies agent edits"),
            ("pages", "Creates a new diagram of a type"),
            ("files", "Checks a file by its type"),
        ],
        "callees": [
            ("types", "Each type's kinds and rules"),
            ("engine", "Applies edits through the engine"),
            ("scenes", "Builds SVG and draw.io"),
        ],
        "entities": [
            ("Type Ops", "Every type's operations, by id"),
            ("Edit Op", "Add, update, move, connect, or delete"),
            ("Kind Description", "A kind's fields, for agents"),
            ("Edit Outcome", "What each edit did, and new ids"),
        ],
    },
    "mcp": {
        "callers": [("@agent", "Calls tools to read, edit, and export")],
        "callees": [
            ("registry", "Applies edits with the type's rules"),
            ("store", "Reads diagrams; saves edits and versions"),
            ("files", "Imports and exports diagram files"),
            ("c4", "Edits C4 models and workspaces"),
        ],
        "entities": [
            ("Tool", "Such as edit_diagram or export_diagram"),
            ("Edit Batch", "Edits applied all or nothing"),
            ("Revision", "Passed back with edits, for conflicts"),
        ],
        "storage": "Write exports to a path",
    },
}

APP_ENTITIES = [
    ("Diagram", "Its type, name, colours, tags, and scenes"),
    ("Element", "A box or figure, with its type's props"),
    ("Arrow", "Joins two elements, with its type's props"),
    ("Version", "A numbered snapshot, never changed"),
    ("Diagram File", "A .zip with its sub diagrams"),
    ("Workspace", "A Structurizr model and views"),
]

USER_ACTIONS = [
    ("Create diagrams", None),
    ("View and present", None),
    ("Edit diagrams", None),
    ("Save versions", None),
    ("Restore versions", None),
    ("Export files", "file"),
    ("Import files", "file"),
]

# The Rust type behind each entity, by view ("app" for the Application View) and name: a type,
# "Type@crate-or-file" where the name is used twice, or a dict for an entity that isn't one type.
ENTITY_TYPES = {
    ("app", "Diagram"): "StoredDiagram",
    ("app", "Element"): {"type": "Element@model.rs", "override": {"kind": ("KindInfo", False), "props": ("ConceptualProps", False), "tags": ("DiagramTag", True)}},
    ("app", "Arrow"): {"type": "Connection@model.rs", "override": {"props": ("ConceptualArrow", False), "tags": ("DiagramTag", True)}},
    ("app", "Version"): "DiagramSnapshot",
    ("app", "Diagram File"): "DiagramFile",
    ("app", "Workspace"): "Workspace@workspace.rs",
    ("pages", "Page"): "Page",
    ("pages", "Diagram Summary"): "Summary",
    ("pages", "Trail"): {
        "name": "Trail",
        "description": "The app's back stack of pages, which the breadcrumbs show.",
        "children": [("Page", "back", True)],
    },
    ("pages", "App Settings"): "Settings@hiero-app",
    ("editor", "View"): "View@hiero-editor",
    ("editor", "Selection"): {
        "name": "Selection",
        "description": "The elements selected, or the one arrow, in the engine.",
        "children": [("Element@model.rs", "selection", True),
                     ("Connection", "selected_connection", False)],
    },
    ("editor", "Formatting"): "Formatting",
    ("editor", "Palette"): {
        "name": "Palette",
        "description": "The kinds a type offers to place, and any extra entries.",
        "children": [("KindInfo", "palette", True), ("PaletteExtra", "palette_extras", True)],
    },
    ("engine", "Element"): {"type": "Element@model.rs", "override": {"kind": ("KindInfo", False), "props": ("ConceptualProps", False), "tags": ("DiagramTag", True)}},
    ("engine", "Arrow"): {"type": "Connection@model.rs", "override": {"props": ("ConceptualArrow", False), "tags": ("DiagramTag", True)}},
    ("engine", "Laid Element"): "Laid",
    ("engine", "Undo History"): {"type": "UndoStack", "override": {"past": ("DiagramSnapshot", True), "future": ("DiagramSnapshot", True)}},
    ("engine", "Clipboard"): "Clip",
    ("types", "Kind"): "KindInfo",
    ("types", "Element Props"): "ConceptualProps",
    ("types", "Arrow Props"): "ConceptualArrow",
    ("types", "Sub Type"): "Subtype",
    ("layout", "Laid Out Rect"): "ContainerRect",
    ("layout", "Arrow Route"): "ArrowRoute",
    ("layout", "Bridge Jump"): "Crossing",
    ("layout", "Layered Layout"): {
        "name": "layered_layout",
        "description": "Places nodes in rows by what points where, with its options.",
        "children": [("LayoutNode", "nodes", True), ("LayoutEdge", "edges", True),
                     ("LayoutOptions", "options", False)],
    },
    ("scenes", "Scene"): "Scene",
    ("scenes", "Node"): "Node",
    ("scenes", "Look"): "Look",
    ("scenes", "Legend"): "Legend",
    ("files", "Diagram File"): "DiagramFile",
    ("files", "Sub Diagram File"): "SubDiagram",
    ("files", "ArchiMate Model"): "XmlImport",
    ("files", "Import Result"): "ImportSource",
    ("c4", "Workspace"): "Workspace@workspace.rs",
    ("c4", "Model Element"): "Element@workspace.rs",
    ("c4", "Relationship"): "Relationship@workspace.rs",
    ("c4", "View"): "Views",
    ("worker", "Request"): "Request",
    ("worker", "Event"): "Event",
    ("store", "Diagram Record"): "Record",
    ("store", "Element Row"): "StoredElement",
    ("store", "Connection Row"): "StoredConnection",
    ("store", "Diagram Version"): {
        "name": "Diagram Version",
        "description": "A row of diagram_versions: its number, date, and snapshot.",
        "children": [("DiagramSnapshot", "snapshot", False),
                     ("VersionSummary", "listed as", False)],
    },
    ("registry", "Type Ops"): {
        "name": "TypeOps",
        "description": "The trait each type implements, so the registry handles any type.",
        "children": [("StoredContent", "new_content, validate", False),
                     ("StoredDiagram", "layout, scene, apply", False),
                     ("Scene", "scene", False),
                     ("KindDescription", "palette", True),
                     ("EditOp", "apply", True),
                     ("EditOutcome", "apply", False)],
    },
    ("registry", "Edit Op"): "EditOp",
    ("registry", "Kind Description"): "KindDescription",
    ("registry", "Edit Outcome"): "EditOutcome",
    ("mcp", "Tool"): {
        "name": "HieroServer",
        "description": "The MCP server: its tools, each taking a params struct.",
        "children": [("Store", "store", False), ("EditParams", "edit_diagram", False),
                     ("ExportParams", "export_diagram", False),
                     ("ImportParams", "import_diagram", False),
                     ("CreateParams", "create_diagram", False),
                     ("SaveVersionParams", "save_version", False),
                     ("RevertParams", "revert_to_version", False),
                     ("ModelEditParams", "edit_c4_model", False)],
    },
    ("mcp", "Edit Batch"): {"type": "EditParams", "override": {"ops": ("EditOp", True)}},
    ("mcp", "Revision"): {
        "name": "Revision",
        "description": "Raised by every save; a save naming an old one is a conflict.",
        "incoming": [("Record", "revision"), ("Summary", "revision"),
                     ("EditParams", "expected_revision")],
    },
}

app_view_id = uid()
view_ids = {key: uid() for key in ORDER}

# The workspace's types, indexed by rust_types.py (the second argument), and each diagram type's
# kinds of element, as the registry's kinds example writes them (the third); build.sh makes both.
TYPES = entity_views.Types(
    json.load(open(sys.argv[2] if len(sys.argv) > 2 else os.path.join(HERE, "types.json"))),
    json.load(open(sys.argv[3] if len(sys.argv) > 3 else os.path.join(HERE, "kinds.json"))))

# One entity diagram per Rust type, opened from every entity box that names it, kept under the
# first view that has it. Keyed by the type: (name, file).
entity_key = {}
entity_ids, entity_specs, entity_parent, entity_names = {}, {}, {}, {}
for view, label in ENTITY_TYPES:
    spec = ENTITY_TYPES[(view, label)]
    root_key, _, _ = entity_views.graph(TYPES, spec)
    entity_key[(view, label)] = root_key
    if root_key not in entity_ids:
        entity_ids[root_key] = uid()
        entity_specs[root_key] = spec
        entity_parent[root_key] = app_view_id if view == "app" else view_ids[view]
        entity_names[root_key] = label
# Two types an entity of the same name stands for, such as the editor's View and a C4 model's,
# are told apart by where they're kept.
for root_key, label in list(entity_names.items()):
    if sum(1 for other in entity_names.values() if other == label) > 1:
        where = TYPES.entry(root_key[0] + "@" + root_key[1].split("/")[-1]) if not \
            root_key[1].startswith("custom/") else None
        entity_names[root_key] = f"{label} ({where['crate'] if where else 'custom'})"


# Where an entity that isn't one type is kept, by the name its spec gives it.
CUSTOM_CRATES = {
    "Trail": ("hiero-app", "Defined in trail.rs"),
    "Selection": ("hiero-core", "Kept in engine.rs"),
    "Palette": ("hiero-editor", "Kept in editor.rs"),
    "layered_layout": ("hiero-core", "Defined in auto_layout.rs"),
    "Diagram Version": ("hiero-store", "Kept in lib.rs"),
    "TypeOps": ("hiero-registry", "Defined in lib.rs"),
    "HieroServer": ("hiero-mcp", "Defined in server.rs"),
    "Revision": ("hiero-store", "Kept in lib.rs"),
}


def entity_crate(view, label):
    """The Crate perspective of the entity `label` in `view`: where its type is defined."""
    spec = ENTITY_TYPES[(view, label)]
    root_key, nodes, _ = entity_views.graph(TYPES, spec)
    found = entity_views.crate_perspective(nodes[root_key]["e"])
    if found:
        return found
    value, description = CUSTOM_CRATES[spec["name"]]
    return [{"name": "Crate", "value": value, "description": description}]


def entity_link(view, label):
    """The entity diagram the entity `label` in `view` opens."""
    return entity_ids[entity_key[(view, label)]]


def element(kind, label, x, y, **extra):
    e = {"id": uid(), "kind": kind, "label": label, "x": x, "y": y}
    e.update({k: v for k, v in extra.items() if v is not None})
    return e


def arrow(source, target, label=None, **extra):
    a = {"id": uid(), "sourceId": source["id"], "targetId": target["id"]}
    if label:
        a["label"] = label
    a.update({k: v for k, v in extra.items() if v is not None})
    return a


def diagram(id_, name, description, elements, connections, **extra):
    d = {
        "name": name,
        "type": "conceptual",
        "description": description,
        "lineWeight": "medium",
        "id": id_,
        "createdAt": NOW,
        "updatedAt": NOW,
        "elements": elements,
        "connections": connections,
    }
    d.update(extra)
    return d


def application_view():
    elements, connections = [], []
    actors = []
    for i, (action, payload) in enumerate(USER_ACTIONS):
        actor = element("actor", "User", 20 + 150 * i, 20)
        actors.append((actor, action, payload, "manual"))
    agent = element("actor", "AI Agent", 20 + 150 * len(USER_ACTIONS), 20, agent=True)
    actors.append((agent, "Edit via MCP", None, None))
    app = element("application", "Arch Hiero", 20, 160, width=1200, height=440,
                  description="A native desktop app for architecture diagrams, with a local MCP server for agents")
    elements += [a[0] for a in actors] + [app]
    for (actor, action, payload, mode) in actors:
        connections.append(arrow(actor, app, action, mode=mode,
                                 payload=payload))
    for i, key in enumerate(ORDER):
        name, description = COMPONENTS[key]
        row, col = divmod(i, 6)
        elements.append(element(
            "component", name, 40 + 190 * col, 230 + 120 * row,
            width=170, description=description, fontSize=12, perspectives=perspectives_of(key),
            parentId=app["id"], subDiagramId=view_ids[key]))
    for i, (name, description) in enumerate(APP_ENTITIES):
        elements.append(element("entity", name, 40 + 145 * i, 490, width=135,
                                description=description, fontSize=12, parentId=app["id"],
                                perspectives=entity_crate("app", name),
                                subDiagramId=entity_link("app", name)))
    elements.append(element("component", "File System", 940, 480, componentType="storage",
                            parentId=app["id"]))
    elements.append(element("component", "SQLite Database", 1070, 480,
                            componentType="database", parentId=app["id"]))
    return diagram(app_view_id, "Arch Hiero - Application View",
                   "The Arch Hiero app: what people and agents do with it, its components, "
                   "the data it keeps, and where it keeps it. Each component opens its own view.",
                   elements, connections)


def module_view(key):
    spec = VIEWS[key]
    name, description = COMPONENTS[key]
    has_actor = any(c.startswith("@") for c, _ in spec["callers"])
    has_boxes = any(not c.startswith("@") for c, _ in spec["callers"])
    # Rows: callers, the component (its entities inside), then what it calls, each far enough
    # apart for two lines of arrow text.
    top = 160 if has_actor else 20
    callers_y = top + 60
    main_y = callers_y + 180 if has_boxes else top + 60
    callees_y = main_y + 160 + 90
    elements, connections = [], []
    app = element("application", "Arch Hiero", 20, top, width=1060,
                  height=callees_y + 120 - top)
    elements.append(app)
    main = element("component", name, 50, main_y, width=1000, height=160,
                   description=description, perspectives=perspectives_of(key), parentId=app["id"])
    elements.append(main)
    for i, (entity, about) in enumerate(spec["entities"]):
        elements.append(element("entity", entity, 70 + 195 * i, main_y + 70, width=170,
                                description=about, fontSize=12, parentId=main["id"],
                                perspectives=entity_crate(key, entity),
                                subDiagramId=entity_link(key, entity)))
    # Callers along the top, from the right; an actor above the application.
    for i, (caller, why) in enumerate(spec["callers"]):
        x = 870 - 210 * i
        if caller.startswith("@"):
            person = caller == "@user"
            actor = element("actor", "User" if person else "AI Agent", 900, 20,
                            agent=None if person else True)
            elements.append(actor)
            connections.append(arrow(actor, main, why, mode="manual" if person else None))
        else:
            other, other_description = COMPONENTS[caller]
            box = element("component", other, x, callers_y, width=180,
                          description=other_description, fontSize=14,
                          perspectives=perspectives_of(caller),
                          parentId=app["id"], subDiagramId=view_ids[caller])
            elements.append(box)
            connections.append(arrow(box, main, why))
    # What it calls along the bottom, from the left.
    for i, (callee, why) in enumerate(spec["callees"]):
        other, other_description = COMPONENTS[callee]
        box = element("component", other, 50 + 185 * i, callees_y, width=175,
                      description=other_description, fontSize=13,
                      perspectives=perspectives_of(callee),
                      parentId=app["id"], subDiagramId=view_ids[callee])
        elements.append(box)
        connections.append(arrow(main, box, why))
    if spec.get("storage"):
        storage = element("component", "File System", 800, callees_y,
                          componentType="storage", parentId=app["id"])
        elements.append(storage)
        connections.append(arrow(main, storage, spec["storage"], payload="file"))
    if spec.get("database"):
        database = element("component", "SQLite Database", 940, callees_y,
                           componentType="database", parentId=app["id"])
        elements.append(database)
        connections.append(arrow(main, database, spec["database"]))
    return diagram(view_ids[key], f"Arch Hiero - {name}",
                   f"The {name} component: what calls it (top right), what it calls (bottom "
                   f"left), the entities it manages, and what it keeps.",
                   elements, connections)


def file_text(d, parent=None):
    out = {"format": "arch-hiero-diagram", "version": 1}
    if parent:
        out["parentId"] = parent
    out["diagram"] = d
    return json.dumps(out, indent=2, ensure_ascii=False)


def main(path):
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("diagram.json", file_text(application_view()))
        for key in ORDER:
            z.writestr(f"sub-diagrams/{view_ids[key]}.json",
                       file_text(module_view(key), app_view_id))
        for root_key, id_ in entity_ids.items():
            root, elements, connections, _ = entity_views.entity_diagram(
                TYPES, entity_specs[root_key], element, arrow, entity_ids)
            name = entity_names[root_key]
            # An entity that isn't one type is kept where its box in the views says.
            spec = entity_specs[root_key]
            if isinstance(spec, dict) and spec.get("name") in CUSTOM_CRATES:
                value, about = CUSTOM_CRATES[spec["name"]]
                for e in elements:
                    if e["label"] == spec["name"] and not e.get("perspectives"):
                        e["perspectives"] = [{"name": "Crate", "value": value,
                                              "description": about}]
            what = "struct" if "fields" in root else "enum" if "variants" in root else "entity"
            held = "the values it can be" if root.get("variants") and \
                not any(v["payload"] for v in root["variants"]) else \
                "what it holds, a relationship for each field: one to many for a list or map, " \
                "one to one otherwise"
            z.writestr(f"sub-diagrams/{id_}.json", file_text(diagram(
                id_, f"Arch Hiero - {name} entity",
                f"{name}: the Rust {what} ({root['name']}) and {held}. Entities with a diagram "
                f"of their own open it. Each lists its fields: bold when required, with ? when "
                f"optional.",
                elements, connections, showEntityAttributes=True), entity_parent[root_key]))
    print(path)


if __name__ == "__main__":
    main(sys.argv[1])
