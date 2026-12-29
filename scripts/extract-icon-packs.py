#!/usr/bin/env python3
"""Extracts the physical diagram's icon packs from the Angular prototype.

Writes each pack to crates/diagrams/hiero-physical/assets/icons/<pack>.tsv, which
hiero-physical's icons.rs reads: a line for each category (category, value, label, colour), then
one for each icon (icon, id, label, category, SVG). Ids, labels, categories, and order are kept
exactly, so diagrams from the prototype keep their icons.

Usage: python3 -I scripts/extract-icon-packs.py ../arch_hiero/src/app/model
"""
import base64
import pathlib
import re
import sys

model = pathlib.Path(sys.argv[1])
root = pathlib.Path(__file__).resolve().parent.parent
assets = root / "crates/diagrams/hiero-physical/assets/icons"

TEXT = r"(?:'((?:[^'\\]|\\.)*)'|\"((?:[^\"\\]|\\.)*)\")"


def texts(source):
    """Every string literal in `source`, in order."""
    return [re.sub(r"\\(.)", r"\1", a or b) for a, b in re.findall(TEXT, source)]


def read(name):
    return (model / f"{name}.ts").read_text(encoding="utf-8")


def block(source, name):
    """What the constant `name` is set to, up to the end of its statement."""
    return re.search(rf"\b{name}\b[^=]*=\s*(.*?)\n[\]}}];", source, re.S)[1]


def rows(source, name, width):
    """The constant `name`, a list of lists of `width` strings."""
    found = texts(block(source, name))
    assert len(found) % width == 0, name
    return [tuple(found[i:i + width]) for i in range(0, len(found), width)]


def objects(source, name, keys):
    """The constant `name`, a list of objects, each as its values for `keys`."""
    return [
        tuple(texts(re.search(rf"\b{key}:\s*{TEXT}", item)[0])[0] for key in keys)
        for item in re.findall(r"\{(.*?)\}", block(source, name), re.S)
    ]


def resources(source):
    """The AWS resources, listed as 'slug|label' under each category."""
    found, category = [], None
    for line in block(source, "ICON_ENTRIES").splitlines():
        if heading := re.match(r"\s*'?([a-z0-9-]+)'?: \[", line):
            category = heading[1]
        for entry in texts(line.partition("[")[2] if heading else line):
            slug, label = entry.split("|", 1)
            found.append((f"aws-res:{slug}", label, category))
    return found


services, res, groups, gcp = map(read, ["aws-icons", "aws-resource-icons", "aws-group-icons", "gcp-icons"])
category_keys, icon_keys = ("value", "label", "color"), ("id", "label", "category")
packs = {
    "aws": (
        rows(services, "CATEGORY_ROWS", 3),
        [(f"aws:{slug}", label, category) for slug, label, category in rows(services, "ICON_ROWS", 3)],
        "aws-icon-svgs",
    ),
    "aws-resources": (rows(res, "CATEGORY_ROWS", 3), resources(res), "aws-resource-icon-svgs"),
    "aws-groups": (
        objects(groups, "AWS_GROUP_ICON_CATEGORIES", category_keys),
        objects(groups, "AWS_GROUP_ICONS", icon_keys),
        "aws-group-icon-svgs",
    ),
    "gcp": (
        objects(gcp, "GCP_ICON_CATEGORIES", category_keys),
        objects(gcp, "GCP_ICONS", icon_keys),
        "gcp-icon-svgs",
    ),
}

assets.mkdir(parents=True, exist_ok=True)
for pack, (categories, icons, svgs) in packs.items():
    data = dict(re.findall(r"'([^']+)':\s*'data:image/svg\+xml;base64,([^']+)'", read(svgs)))
    values = {value for value, _, _ in categories}
    lines = [("category", *c) for c in categories]
    for icon_id, label, category in icons:
        if category not in values:
            sys.exit(f"{icon_id} is in no category")
        # On one line, as its line breaks mean no more than spaces.
        svg = re.sub(r"\s+", " ", base64.b64decode(data.pop(icon_id)).decode()).strip()
        lines.append(("icon", icon_id, label, category, svg))
    if data:
        sys.exit(f"{pack}: not listed: {sorted(data)}")
    (assets / f"{pack}.tsv").write_text("".join("\t".join(line) + "\n" for line in lines), encoding="utf-8")
    print(f"{pack}: {len(categories)} categories, {len(icons)} icons")
