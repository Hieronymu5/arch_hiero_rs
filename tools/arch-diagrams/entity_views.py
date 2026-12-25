"""Entity diagrams: each entity of the Arch Hiero views as its Rust struct or enum, with the
structs and enums it holds as sub entities: one to many through a list or map, one to one
otherwise. Built from an index of the workspace's types (rust_types.py)."""

import re

# Names that aren't the workspace's own types, or that say nothing about what's held.
NOT_ENTITIES = set("""String str bool f64 f32 i64 i32 u8 u16 u32 u64 usize isize char Option Vec
Box Arc Mutex Rc RefCell Cow BTreeMap HashMap BTreeSet HashSet Value Map Sender Receiver Result
Self T K P A Instant PathBuf Path Color32 Vec2 egui ThemePreference dyn FnMut Fn Send Sync static
crate std collections hiero_editor hiero_core editor PhantomData Kind Props Arrow Colors""".split())
ALIASES = {"El": "Element", "Conn": "Connection"}
# An id names what it identifies: a field holding one relates to that.
ID_REFS = {"ElementId": "Element@model.rs", "ConnectionId": "Connection@model.rs",
           "DiagramId": "StoredDiagram"}
MANY = re.compile(r"\b(Vec|BTreeMap|HashMap|BTreeSet|HashSet)\s*<|&\s*(?:'static\s*)?\[|^\[")
SLOT, BOX_WIDTH, ROW = 250, 220, 240
MAX_ENTITIES = 12
# A root holding more types than this shows only those, not what they hold in turn.
MAX_WIDE = 6
# What a box shows of its description: three lines of about 30 characters.
DESCRIPTION_SHOWN = 90
# How far along its line a relationship's text sits: near the entity it names.
LABEL_AT = 75


class Types:
    def __init__(self, index, kinds=None):
        self.index = index
        self.kinds = kinds or {}

    def entry(self, spec, near=None):
        """The type named by `spec`, "Name" or "Name@crate-or-file", nearest to `near`."""
        name, _, hint = spec.partition("@")
        name = ALIASES.get(name, name)
        found = [e for e in self.index.get(name, []) if "fields" in e or "variants" in e]
        if not found:
            return None
        if hint:
            hinted = [e for e in found if hint in (e["crate"], e["file"].split("/")[-1])]
            found = hinted or found
        if near:
            for test in (lambda e: e["file"] == near["file"],
                         lambda e: e["crate"] == near["crate"],
                         lambda e: e["crate"] == "hiero-core"):
                close = [e for e in found if test(e)]
                if close:
                    return dict(close[0], name=name)
        return dict(found[0], name=name)

    def refs(self, type_text, near):
        """The workspace types `type_text` holds, and whether it holds many."""
        many = bool(MANY.search(type_text.strip()))
        # A channel to answer on isn't something held.
        if "Sender<" in type_text or "Receiver<" in type_text:
            return []
        out = []
        for ident in re.findall(r"[A-Za-z_]\w*", type_text):
            ident = ALIASES.get(ident, ident)
            if ident in NOT_ENTITIES or not ident[0].isupper():
                continue
            e = self.entry(ID_REFS[ident]) if ident in ID_REFS else self.entry(ident, near)
            # A fieldless enum, such as a line weight, is a value, not an entity.
            if e and "variants" in e and not any(v["payload"] for v in e["variants"]):
                continue
            if e and all(o["name"] != e["name"] for o in out):
                out.append(e)
        return [(e, many) for e in out]

    def holds(self, e):
        """What a struct, or an enum's variant, holds: (label, type text) for each field."""
        return [(f["name"], f["type"]) for f in e.get("fields", [])]

    def variants(self, e):
        """An enum's variants that carry something, each as an entity of its own, with its
        fields: named ones, or 0, 1, … for a tuple's."""
        out = []
        for v in e.get("variants", []):
            payload = v["payload"].strip()
            if not payload or payload[0] not in "{(":
                continue
            fields = []
            for i, part in enumerate(split_top(payload[1:-1])):
                part = part.strip()
                if not part:
                    continue
                if payload[0] == "{" and ":" in part:
                    name, type_text = part.split(":", 1)
                    fields.append({"name": name.strip(), "type": type_text.strip()})
                else:
                    fields.append({"name": str(i), "type": part})
            out.append({"name": v["name"], "doc": v["doc"] or f"A kind of {e['name']}.",
                        "file": f"{e['file']}#{v['name']}", "crate": e["crate"],
                        "fields": fields, "variant": v["name"]})
        return out


# A type's kind enum, and the type it's the kinds of, as the MCP server's list_diagram_types
# names it: kinds.json holds each type's kinds as that tool returns them (see build.sh).
KIND_ENUMS = {"ConceptualKind": "conceptual", "PhysicalKind": "physical",
              "DeployedKind": "deployed-component", "C4Kind": "c4", "FlowchartKind": "flowchart",
              "SequenceKind": "sequence", "HighLevelKind": "high-level-conceptual",
              "ArchimateKind": "archimate"}


def kebab(name):
    return re.sub(r"(?<!^)(?=[A-Z])", "-", name).lower()


def kind_doc(kinds, enum, variant):
    """What a kind can hold and connect to, from its type's rules."""
    listed_kinds = kinds.get(KIND_ENUMS.get(enum, ""), [])
    info = next((k for k in listed_kinds if k["kind"] == kebab(variant)), None)
    if not info:
        return ""
    label = {k["kind"]: k["label"] for k in listed_kinds}
    parts = []
    for title, key in (("Holds", "canContain"), ("Connects to", "connectsTo")):
        names = [label.get(k, k) for k in info[key]]
        if names:
            parts.append(listed(title, names, DESCRIPTION_SHOWN // 2 + 10))
    return " ".join(parts) or "Holds nothing, and connects to nothing."


def split_top(text):
    """`text` split at its top-level commas."""
    parts, depth, cur = [], 0, ""
    for ch in text:
        if ch in "<([{":
            depth += 1
        elif ch in ">)]}":
            depth -= 1
        if ch == "," and depth == 0:
            parts.append(cur)
            cur = ""
        else:
            cur += ch
    return parts + [cur]


def key_of(e):
    return (e["name"], e["file"])


def first_sentence(doc, limit=150):
    doc = re.sub(r"\[`([^`]+)`\]", r"\1", doc).replace("`", "")
    m = re.match(r"(.+?[.!?])(\s|$)", doc)
    text = m.group(1) if m else doc
    return text if len(text) <= limit else text[:limit - 1].rsplit(" ", 1)[0] + "…"


def listed(title, names, room):
    """Such as "Fields: id, name, +3", within `room` characters."""
    shown = []
    for i, name in enumerate(names):
        more = len(names) - i - 1
        text = f"{title}: " + ", ".join(shown + [name]) + (f", +{more}" if more else "") + "."
        if len(text) > room:
            break
        shown.append(name)
    if not shown:
        return ""
    rest = len(names) - len(shown)
    return f"{title}: " + ", ".join(shown) + (f", +{rest}" if rest else "") + "."


def describe(e, shown_fields):
    """What a box shows: its doc's first sentence, then what it has that isn't drawn, in about
    three lines."""
    if e.get("summary"):
        return e["summary"]
    doc = first_sentence(e["doc"], DESCRIPTION_SHOWN) if e["doc"] else ""
    if doc and not doc.endswith((".", "…", "!", "?")):
        doc += "."
    room = DESCRIPTION_SHOWN - len(doc) - 1
    if "fields" in e:
        # Its fields are listed in it, as its attributes.
        rest = ""
    else:
        rest = listed("Variants", [v["name"] for v in e["variants"]], room)
    where = f"In {e['crate']}, {e['file'].split('/src/')[-1].split('#')[0]}." \
        if e.get("crate") else ""
    return " ".join(p for p in (doc, rest) if p) or where or e["name"]


def crate_perspective(e):
    """Where it's defined, as a perspective: its crate, and its file."""
    if e.get("custom"):
        return None
    return [{"name": "Crate", "value": e["crate"],
             "description": f"Defined in {e['file'].split('/src/')[1]}"}]


def attributes_of(e):
    """A struct's, or a variant's, fields as the entity's attributes: each name, its type
    without an outer Option, and required unless it's an Option."""
    out = []
    for f in e.get("fields", []):
        type_text = re.sub(r"\s+", " ", f["type"]).strip()
        # Without module paths, such as crate::entity_attributes::.
        type_text = re.sub(r"\b(?:[a-z_][a-z0-9_]*::)+", "", type_text)
        m = re.fullmatch(r"Option\s*<(.*)>", type_text)
        attribute = {"name": f["name"][:80]}
        shown = (m.group(1).strip() if m else type_text)[:80]
        if shown:
            attribute["type"] = shown
        if not m:
            attribute["required"] = True
        out.append(attribute)
    return out


# How the app sizes an entity listing attributes (hiero_core::entity_attributes), at the
# default 16 px name: rows in a 12 px font on 17 px lines, under the name and description and
# a line, as wide as the widest row (to 400 px), all on the 20 px grid. Characters are taken
# at 7 px, a little wider than Inter's average, so a box is never drawn bigger than it's laid
# out.
def on_grid(v):
    return -(-int(v) // 20) * 20


def size_for(name, description, attributes):
    height = height_for(name, description)
    if not attributes:
        return BOX_WIDTH, height
    widest = max(len(a["name"]) + (len(a.get("type", "")) + 2 if a.get("type") else 0)
                 + (0 if a.get("required") else 1) for a in attributes)
    width = min(400, on_grid(max(BOX_WIDTH, widest * 7 + 24)))
    lines = min(3, -(-len(description) * 7 // (width - 24))) if description else 0
    text = 22 + 19 * lines
    return width, on_grid(max(height, text + 12 + 1 + 13 + len(attributes) * 17 + 4))


def height_for(name, description):
    # About 30 characters a line in 220 px at the description's 14 px, at most three shown.
    lines = min(3, -(-len(description) // 30))
    return max(80, -(-(44 + 19 * lines + 10) // 20) * 20)


def graph(types, spec):
    """The entities and relationships of one entity diagram, from `spec`: a type name, or a
    dict with a `name` and `description` of its own, `children`, `incoming`, or `override`."""
    nodes, edges = {}, {}

    def add_node(e, depth):
        k = key_of(e)
        if k not in nodes:
            nodes[k] = {"e": e, "depth": depth, "shown": set()}
        return k

    def add_edge(parent, child, label, many):
        if parent == child:
            return
        # Between two entities the tree already has elsewhere, a line would cross it.
        if child in nodes and child != root_key and parent != root_key and \
                not any(p == parent and c == child for (p, c) in edges) and \
                nodes[child]["depth"] <= nodes[parent]["depth"]:
            return
        pair = (parent, child)
        if pair in edges:
            edges[pair]["labels"].append(label)
            edges[pair]["many"] |= many
        else:
            edges[pair] = {"labels": [label], "many": many}

    if isinstance(spec, str):
        spec = {"type": spec}
    if "type" in spec:
        root = types.entry(spec["type"])
        assert root, spec
        root_key = add_node(root, 0)
    else:
        root = {"name": spec["name"], "doc": spec["description"], "file": "custom/" + spec["name"],
                "crate": "", "custom": True}
        root_key = add_node(root, 0)
        for child, label, many in spec.get("children", []):
            e = types.entry(child)
            assert e, child
            add_edge(root_key, add_node(e, 1), label, many)
        for parent, label in spec.get("incoming", []):
            e = types.entry(parent)
            assert e, parent
            add_edge(add_node(e, 1), root_key, label, False)
    override = spec.get("override", {})
    # A type's fields two levels down; a custom root's children one level further. Entities
    # pointing in aren't followed.
    plain = "type" in spec and "variants" in root and \
        not any(v["payload"] for v in root["variants"])
    if plain:
        # An enum of plain values, such as a type's kinds: each value is a sub entity, one of
        # which it is; past the most a diagram shows, its description lists the rest.
        for v in root["variants"][:MAX_ENTITIES - 1]:
            add_edge(root_key, add_node({"name": v["name"], "doc": v["doc"] or
                                         f"A kind of {root['name']}.",
                                         "summary": kind_doc(types.kinds, root["name"],
                                                             v["name"]),
                                         "file": f"{root['file']}#{v['name']}",
                                         "crate": root["crate"], "fields": []}, 1), "", False)
        frontier, levels = [], ()
    elif "type" in spec:
        held = {key_of(c) for _, t in types.holds(root) for c, _ in types.refs(t, root)}
        held |= {key_of(v) for v in types.variants(root)}
        frontier, levels = [root_key], (1, 2) if len(held) <= MAX_WIDE else (1,)
    elif spec.get("incoming"):
        frontier, levels = [], ()
    else:
        children = [k for k in nodes if k != root_key]
        frontier, levels = children, (2,) if len(children) <= 3 else ()
    for depth in levels:
        nxt = []
        for k in frontier:
            e = nodes[k]["e"]
            if e.get("custom"):
                continue
            # An enum's variants that carry something are its sub entities, one of which it is.
            for variant in types.variants(e):
                vk = key_of(variant)
                if vk not in nodes and len(nodes) >= MAX_ENTITIES:
                    continue
                add_node(variant, nodes[k]["depth"] + 1)
                add_edge(k, vk, "", False)
                nxt.append(vk)
            for label, type_text in types.holds(e):
                if depth == 1 and k == root_key and label in override:
                    target, many = override[label]
                    found = [(types.entry(target), many)]
                else:
                    found = types.refs(type_text, e)
                for child, many in found:
                    ck = key_of(child)
                    if ck not in nodes and len(nodes) >= MAX_ENTITIES:
                        continue
                    # Only the tree's own lines: a type found again further down isn't joined
                    # to what holds it there.
                    if ck in nodes and k != root_key:
                        continue
                    new = ck not in nodes
                    add_node(child, nodes[k]["depth"] + 1)
                    nodes[k]["shown"].add(label)
                    add_edge(k, ck, label, many)
                    if new:
                        nxt.append(ck)
        frontier = nxt
    return root_key, nodes, edges


GAP_X, GAP_Y = 40, 110


def layout(root_key, nodes, edges, size):
    """A tidy tree: each entity over its sub entities, the first parent it's found under,
    spaced by each box's size."""
    children = {k: [] for k in nodes}
    placed = {root_key}
    order = [root_key]
    for k in order:
        for (p, c) in edges:
            if p == k and c not in placed:
                placed.add(c)
                children[k].append(c)
                order.append(c)
    # Entities only pointing in (a custom root's `incoming`) go above it.
    above = [k for k in nodes if k not in placed]
    pos = {}
    # Many sub entities holding nothing shown go in a column on each side of it, so the lines
    # run sideways without crossing a box.
    leaves = children[root_key]
    if len(leaves) > MAX_WIDE and all(not children[c] for c in leaves) and not above:
        half = -(-len(leaves) // 2)
        columns = [leaves[:half], leaves[half:]]
        left_w = max(size[c][0] for c in columns[0])
        gap = 230
        root_x = 40 + left_w + gap
        right_x = root_x + size[root_key][0] + gap
        heights = [sum(size[c][1] for c in col) + 40 * (len(col) - 1) for col in columns]
        tall = max(max(heights), size[root_key][1])
        for col, x, h in ((columns[0], None, heights[0]), (columns[1], right_x, heights[1])):
            y = 40 + (tall - h) / 2
            for c in col:
                cx = x if x is not None else 40 + left_w - size[c][0]
                pos[c] = (int(cx), int(y))
                y += size[c][1] + 40
        pos[root_key] = (root_x, int(40 + (tall - size[root_key][1]) / 2))
        return pos
    width = {}

    def measure(k):
        own = size[k][0]
        kids = sum(measure(c) for c in children[k]) + GAP_X * max(0, len(children[k]) - 1)
        width[k] = max(own, kids)
        return width[k]

    measure(root_key)
    depth_of = {root_key: 0}
    for k in order:
        for c in children[k]:
            depth_of[c] = depth_of[k] + 1
    row_h = {}
    for k, d in depth_of.items():
        row_h[d] = max(row_h.get(d, 0), size[k][1])
    above_w = sum(size[k][0] for k in above) + GAP_X * max(0, len(above) - 1)
    above_h = max((size[k][1] for k in above), default=0)
    top = 40 + (above_h + GAP_Y if above else 0)
    row_y = {0: top}
    for d in range(1, max(row_h) + 1):
        row_y[d] = row_y[d - 1] + row_h[d - 1] + GAP_Y
    total = max(width[root_key], above_w)

    def place(k, left):
        pos[k] = (40 + int(left + (width[k] - size[k][0]) / 2), row_y[depth_of[k]])
        kids = sum(width[c] for c in children[k]) + GAP_X * max(0, len(children[k]) - 1)
        at = left + (width[k] - kids) / 2
        for c in children[k]:
            place(c, at)
            at += width[c] + GAP_X

    place(root_key, (total - width[root_key]) / 2)
    at = (total - above_w) / 2
    for k in above:
        pos[k] = (40 + int(at), 40 + above_h - size[k][1])
        at += size[k][0] + GAP_X
    return pos


# A parent with this many sub entities, or more, joins those beyond its left or right edge from
# that side, not all from its bottom.
MANY_CHILDREN = 4


def anchors(p, c, pos, size, many, columns=False, side_at=0.5, bottom_at=0.5):
    """Where a relationship's line from `p` to `c` leaves and meets them, each a side and how
    far along it. A child below joins at its top centre: straight down from the parent's bottom
    when it's under it, else from the bottom at `bottom_at`, or, for a parent with many sub entities,
    from the side it's beyond, `side_at` down it. Side by side, the sides facing each other."""
    (px, py), (pw, ph) = pos[p], size[p]
    (cx, cy), (cw, ch) = pos[c], size[c]
    middle = {"offset": 0.5}
    centre = cx + cw / 2
    # In a column beside it, each joins the side facing it, however low it is.
    beside = cx + cw <= px or cx >= px + pw
    if cy >= py + ph and not (columns and beside):
        if many and centre < px:
            source = {"side": "left", "offset": side_at}
        elif many and centre > px + pw:
            source = {"side": "right", "offset": side_at}
        else:
            source = {"side": "bottom", "offset": bottom_at}
        return source, {"side": "top", **middle}
    if cx + cw <= px:
        return {"side": "left", **middle}, {"side": "right", **middle}
    if cx >= px + pw:
        return {"side": "right", **middle}, {"side": "left", **middle}
    return {"side": "top", **middle}, {"side": "bottom", **middle}


def bottom_offsets(edges, pos, size):
    """Where a parent's one line out of its bottom leaves: over the child when it's under the
    parent, so the line drops straight down, else at the bottom's centre."""
    found = {}
    for (p, c) in edges:
        (px, py), (pw, ph) = pos[p], size[p]
        centre = pos[c][0] + size[c][0] / 2
        if pos[c][1] >= py + ph and px + 20 <= centre <= px + pw - 20:
            found[p] = round((centre - px) / pw, 3)
    return found


def spread(ends, pos, size):
    """Where two or more lines meet one side of an entity, they meet it apart, evenly along it,
    in the order of the entities at their other ends, so none crosses another: `ends` maps
    each (line, end) to [entity, other entity, anchor], whose offsets this sets. A line down to
    an entity under it keeps straight where the order allows."""
    groups = {}
    for key, (k, other, anchor) in ends.items():
        groups.setdefault((k, anchor["side"]), []).append(key)
    for (k, side), keys in groups.items():
        if len(keys) < 2:
            continue
        (x, y), (w, h) = pos[k], size[k]

        def along(key):
            ox, oy = pos[ends[key][1]]
            ow, oh = size[ends[key][1]]
            cx, cy = ox + ow / 2, oy + oh / 2
            if side in ("top", "bottom"):
                return cx
            # Down a side to entities below it, the farthest leaves highest; to entities
            # beside it, in the order they stand.
            if oy >= y + h:
                return -abs(cx - (x + w / 2))
            return cy

        keys.sort(key=along)
        n = len(keys)
        offsets = [round((i + 1) / (n + 1), 3) for i in range(n)]
        if side in ("top", "bottom"):
            for i, key in enumerate(keys):
                straight = (along(key) - x) / w
                low = offsets[i - 1] + 0.1 if i else 0.1
                high = offsets[i + 1] - 0.1 if i + 1 < n else 0.9
                if low <= straight <= high:
                    offsets[i] = round(straight, 3)
        for key, offset in zip(keys, offsets):
            ends[key][2]["offset"] = offset


def label_at(p, c, pos, size):
    """How far along a line from `p` to a child in a column beside it its text goes, in
    percent: halfway along the last piece, which runs straight to the child."""
    (px, py), (pw, ph) = pos[p], size[p]
    (cx, cy), (cw, ch) = pos[c], size[c]
    dx = cx - (px + pw) if cx >= px + pw else px - (cx + cw)
    dy = abs((cy + ch / 2) - (py + ph / 2))
    total = dx + dy
    return round(100 * (total - dx / 4) / total) if total else LABEL_AT


def entity_diagram(types, spec, element, arrow, links):
    """The elements and arrows of one entity diagram. `links` maps a type's key to the id of
    the entity diagram it has, for its sub entities to open."""
    root_key, nodes, edges = graph(types, spec)
    text, size = {}, {}
    for k, node in nodes.items():
        e = node["e"]
        description = e["doc"] if e.get("custom") else describe(e, node["shown"])
        attributes = attributes_of(e)
        text[k] = (description, attributes)
        size[k] = size_for(e["name"], description, attributes)
    pos = layout(root_key, nodes, edges, size)
    made = {}
    for k, node in nodes.items():
        e = node["e"]
        description, attributes = text[k]
        x, y = pos[k]
        made[k] = element("entity", e["name"], x, y, width=size[k][0],
                          height=height_for(e["name"], description), description=description,
                          attributes=attributes or None,
                          perspectives=crate_perspective(e),
                          subDiagramId=links.get(k) if k != root_key else None)
    connections = []
    children = {}
    for (p, _c) in edges:
        children[p] = children.get(p, 0) + 1
    # The sub entities in columns on each side of the root, as `layout` puts many leaves.
    (rx, _), (rw, _) = pos[root_key], size[root_key]
    beside = [c for (p, c) in edges if p == root_key]
    columns = len(beside) > MAX_WIDE and all(
        pos[c][0] + size[c][0] <= rx or pos[c][0] >= rx + rw for c in beside)
    bottom_at = bottom_offsets(edges, pos, size)
    lines, made_lines = {}, {}
    for (p, c), edge in edges.items():
        relation = "one-to-many" if edge["many"] else None
        source, target = anchors(p, c, pos, size, children[p] >= MANY_CHILDREN,
                                 columns and p == root_key, 0.5, bottom_at.get(p, 0.5))
        lines[(p, c)] = (source, target)
        at = label_at(p, c, pos, size) if columns and p == root_key else LABEL_AT
        labels = edge["labels"]
        label = ", ".join(labels[:2]) + (f", +{len(labels) - 2}" if len(labels) > 2 else "")
        made_lines[(p, c)] = arrow(made[p], made[c], label[:100], entityRelation=relation,
                                 labelPosition=at if label else None,
                                 routing="elbow", sourceAnchor=source, targetAnchor=target)
        connections.append(made_lines[(p, c)])
    # The anchors are the lines' own, so spreading them moves the lines' ends.
    ends = {}
    for (p, c), (source, target) in lines.items():
        ends[((p, c), "source")] = [p, c, source]
        ends[((p, c), "target")] = [c, p, target]
    spread(ends, pos, size)
    # Where several lines come into one side, they're close there: each one's text, the name
    # of the field it is, goes near the entity it leaves instead.
    arriving = {}
    for (p, c), (_, target) in lines.items():
        arriving.setdefault((c, target["side"]), []).append((p, c))
    for group in arriving.values():
        if len(group) > 1:
            for line in group:
                if made_lines[line].get("labelPosition") is not None:
                    made_lines[line]["labelPosition"] = 100 - LABEL_AT
    return nodes[root_key]["e"], list(made.values()), connections, key_of(nodes[root_key]["e"])
