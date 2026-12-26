"""Starts a new diagram type: a crate that builds, with one kind of element and labelled arrows,
listed everywhere a type is, so what's left is what makes it its own.

  python3 -I scripts/new-type.py <id> <Type> "<Label>"     such as: gantt Gantt "Gantt Chart"

The crate comes from scripts/new-type/. An entry it can't place stops it before anything is
written.
"""
import os
import re
import sys

if len(sys.argv) != 4 or not re.fullmatch(r"[a-z][a-z0-9-]*", sys.argv[1]) \
        or not re.fullmatch(r"[A-Z][A-Za-z0-9]*", sys.argv[2]):
    sys.exit(__doc__)
ID, TYPE, LABEL = sys.argv[1:]
CRATE, MODULE = f"hiero-{ID}", f"hiero_{ID.replace('-', '_')}"
CONST = ID.replace("-", "_").upper()
root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
writes = {}


def read(path):
    if path not in writes:
        with open(os.path.join(root, path), encoding="utf-8") as f:
            writes[path] = f.read()
    return writes[path]


def edit(path, *changes):
    """Applies each (pattern, replacement), which must match, to the file at `path`."""
    for pattern, new in changes:
        text, count = re.subn(pattern, lambda m: m.expand(new), read(path), count=1, flags=re.S)
        if not count:
            sys.exit(f"nothing written: {path} has no {pattern!r}; fix scripts/new-type.py")
        writes[path] = text


def fill(name):
    with open(os.path.join(root, "scripts", "new-type", name + ".txt"), encoding="utf-8") as f:
        text = f.read()
    for key, value in {"ID": ID, "TYPE": TYPE, "LABEL": LABEL, "CRATE": CRATE}.items():
        text = text.replace(f"@{key}@", value)
    return text


crate = f"crates/diagrams/{CRATE}"
if os.path.exists(os.path.join(root, crate)):
    sys.exit(f"{crate} is already there")
writes[f"{crate}/Cargo.toml"] = fill("Cargo.toml")
for part in ("lib", "model", "rules", "scene", "drawio", "ui"):
    writes[f"{crate}/src/{part}.rs"] = fill(f"{part}.rs")
writes[f"docs/diagrams/{ID}.md"] = fill("spec.md")

count = int(re.search(r"pub const ALL: \[Self; (\d+)\]", read("crates/hiero-core/src/model/diagram_type_id.rs"))[1])
arm = rf"(pub const fn {{}}\(self\).*?match self \{{{{\n)"
edit("crates/hiero-core/src/model/diagram_type_id.rs",
     (r"(pub enum DiagramTypeId \{.*?)\n\}", rf"\1\n    /// {LABEL}. TODO: what it shows.\n    {TYPE},\n}}"),
     (r"(DiagramTypeId::\w+) => DiagramTypeId::Conceptual,",
      rf"\1 => DiagramTypeId::{TYPE},\n            DiagramTypeId::{TYPE} => DiagramTypeId::Conceptual,"),
     (r"(pub const ALL: \[Self; )\d+(\].*?)\n    \];", rf"\g<1>{count + 1}\2\n        Self::{TYPE},\n    ];"),
     (arm.format("as_str"), rf'\1            Self::{TYPE} => "{ID}",\n'),
     (arm.format("label"), rf'\1            Self::{TYPE} => "{LABEL}",\n'),
     (arm.format("summary"), rf'\1            Self::{TYPE} => "TODO: what a {LABEL} diagram shows",\n'),
     (arm.format("arrows_summary"), rf'\1            Self::{TYPE} => "TODO: what its arrows are",\n'),
     (r"(fn default_line_weight.*?)( => LineWeight::Medium)", rf"\1 | Self::{TYPE}\2"))
edit("Cargo.toml", (r"(\nhiero-erd = )",
                    rf'\n{CRATE} = {{ path = "{crate}", default-features = false }}\1'))
edit("crates/hiero-registry/Cargo.toml", (r"(\nhiero-erd\.)", rf"\n{CRATE}.workspace = true\1"))
edit("crates/hiero-app/Cargo.toml",
     (r"(\nhiero-erd = )", rf'\n{CRATE} = {{ workspace = true, features = ["default", "ui"] }}\1'))
edit("crates/hiero-registry/src/lib.rs",
     (r"(\nuse hiero_erd::Erd;)", rf"\1\nuse {MODULE}::{TYPE};"),
     (r"(\nimpl Drawn for Erd \{)", rf"""
impl Drawn for {TYPE} {{
    fn drawio(eng: &Engine<Self>, title: &str, heading: &Heading, _: Option<&Stamp>) -> String {{
        {MODULE}::drawio::to_drawio(eng, title, Some(heading))
    }}
    fn scene(eng: &Engine<Self>) -> Scene {{
        {MODULE}::scene::scene(eng)
    }}
}}
\1"""),
     (r"(\nstatic ERD: )", rf"\nstatic {CONST}: Entry<{TYPE}> = Entry(PhantomData);\1"),
     (r"(\n +DiagramTypeId::Erd => &ERD,)", rf"\1\n        DiagramTypeId::{TYPE} => &{CONST},"))
edit("crates/hiero-registry/src/props_doc_tests.rs",
     (r'(\n +\("erd", check)', rf'\n        ("{ID}", check::<{MODULE}::{TYPE}>()),\1'))
edit("crates/hiero-app/src/editors.rs",
     (r"(\nuse hiero_erd::Erd;)", rf"\1\nuse {MODULE}::{TYPE};"),
     (r"(\n +DiagramTypeId::Erd => )",
      rf"\n        DiagramTypeId::{TYPE} => Box::new(Editor::<{TYPE}>::from_stored(content, colors, salt)?),\1"),
     (r"(\n +check_every_layout::<Erd>,)", rf"\1\n            check_every_layout::<{TYPE}>,"))
edit("crates/hiero-app/src/brand.rs",
     (r"(pub const fn of\(id: DiagramTypeId\).*?)( => Self::Blue)", rf"\1 | DiagramTypeId::{TYPE}\2"),
     (r"(\n +\(D::Erd, TypeTone::\w+\),)", rf"\1\n            (D::{TYPE}, TypeTone::Blue),"))
edit("crates/hiero-mcp/src/server.rs",
     (r"(const SPECS: .*?)\n\];", rf"""\1
    (
        DiagramTypeId::{TYPE},
        include_str!("../../../docs/diagrams/{ID}.md"),
    ),
];"""))

for path, text in writes.items():
    path = os.path.join(root, path)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as f:
        f.write(text)
    print(os.path.relpath(path, root))
print(f"""
Next:
  1. cargo fmt && scripts/regen.sh && scripts/check.sh   it builds and passes as it is
  2. {crate}/src/   its kinds, props, rules, look, and properties
  3. the TODOs: git grep -n TODO -- docs/diagrams/{ID}.md crates/hiero-core/src/model/diagram_type_id.rs
  4. a sample, a fixture in crates/hiero-registry/tests/fixtures/valid/, and its own tests""")
