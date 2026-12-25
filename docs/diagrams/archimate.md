# ArchiMate 4 diagram

**Type id:** `archimate` · **Has arrows:** yes (relationships) · **Custom colors:** no (each domain its own) · **Line weight:** medium by default
**Rust crate:** `crates/diagrams/hiero-archimate`; its shapes are in `hiero-core`'s `archimate.rs`
**Reference:** the prototype's `model/archimate-diagram.ts` and `utils/archimate-shapes.ts`

An enterprise architecture in [ArchiMate 4](https://www.opengroup.org/archimate-forum)'s
notation: elements of its seven domains, nested to show what's part of what, and joined by
its eleven kinds of relationship.

## Elements

Every element is 160×80 (at least 120×60), a grouping 280×180, and a junction 20×20 (not
resizable). Each is coloured by its domain and drawn in its aspect's outline, with its
type's 16 px symbol in its top-right corner, 6 px in: **square** for structure (active and
passive elements, and composites), **rounded** (radius 10) for behaviour, and **cut corners**
(8 px) for motivation, whose symbol sits 4 px further in. A grouping is a dashed frame
(`6 4`) with no fill, drawn behind what it's over; a junction a dot, filled for And and open
for Or, drawn in front, with no name.

| Domain | Fill | Fill holding others | Kinds (palette order) |
|---|---|---|---|
| Common | `#e4dfd4` | `#f3f0eb` | role, collaboration, path, process, function, service, event, grouping, location, junction |
| Business | `#e9d886` | `#f4e6aa` | business-actor, business-interface, business-object, product |
| Application | `#b6cfd8` | `#dde9ed` | application-component, application-interface, data-object |
| Technology | `#c1d8b2` | `#e2eddc` | node, technology-interface, device, system-software, equipment, facility, communication-network, distribution-network, artifact, material |
| Implementation & Migration | `#e9bdb8` | `#f5e1de` | work-package, deliverable, plateau |
| Motivation | `#cdbbd9` | `#e8ddef` | stakeholder, driver, assessment, goal, outcome, principle, requirement, meaning, value |
| Strategy | `#e7bf6c` | `#faebce` | resource, capability, value-stream, course-of-action |

Borders, symbols, and relationships are black. The palette lists the kinds under their
domains' headings, in the order above. Each heading opens and closes its domain, with a
chevron, and a stripe in the domain's colour where its kinds share one; all start closed, and
stay as they were left while the app runs, for every ArchiMate diagram. Filter elements, above
them, shows only the kinds whose names, or whose domain's names, hold what's typed (any case),
with their domains open, or "No matching elements.".

A name is 13 px regular, wrapped to four lines and centred, below a strip kept clear for the
symbol (14 px on an element at least 72 px tall, else 6). Any element but a junction can hold
others: nested inside it, with 20 px of padding and a 36 px header, it lightens to its
domain's lighter fill and its name moves to one line across its top. A grouping, a location,
or a plateau holds any element but a grouping; any other element holds any but a grouping or
a junction.

### Symbol notation

Twenty-five kinds can be drawn as their ArchiMate symbol in place of a box with a corner
symbol (the element's `notation: "symbol"`), set by **Display as symbol** in Properties or the
toolbar's button showing the kind's symbol: a role's cylinder, a process's arrow, a function's
chevron, a service's stadium, an event's notched box, a value stream's chevron, an object's
banded box (business and data objects), a product's tabbed box, a component's tabbed box, a
node's 3D box, a device's screen on a stand, a facility's factory, an artifact's folded page, a
deliverable's wavy page, a meaning's cloud, a value's oval, and a grouping's dashed frame with
its name in a tab. These hold their name inside, clear of the symbol's edges, and arrows meet
the oval, the stadium's flat sides, a component's body, a process's shaft, and a grouping's
frame beside its tab. An actor's stick figure, an interface's lollipop, a location's pin, a
collaboration's two circles, and system software's two circles are small figures with the name
under them (12.5 px, two lines); while one holds other elements it's drawn as a box, and its
button and checkbox are hidden. The palette always shows boxes. In draw.io, symbols are
draw.io's own ArchiMate 3 shapes (`mxgraph.archimate3.process` and the like; `cloud`, `note`,
`document`, an ellipse, or a stadium where it has none).

## Relationships

A relationship joins any two elements, straight, elbowed, or curved, through corners set by
hand. A new one starts as the one ArchiMate most often means between the two kinds:

1. From a grouping: aggregation. To or from a junction: triggering.
2. Motivation to motivation: influence; into motivation: realization; out of it: influence.
3. From implementation & migration to another domain, or a work package to a deliverable:
   realization.
4. Up the core domains (technology, application, business, strategy): realization between
   two passive elements, else serving.
5. Active to behaviour: assignment; behaviour to passive: access; behaviour to behaviour:
   serving if either is a service, else triggering.
6. Between two of the same kind: composition; otherwise serving.

| Kind | Line | Start | End |
|---|---|---|---|
| Composition | solid | filled diamond | – |
| Aggregation | solid | open diamond | – |
| Assignment | solid | dot | filled triangle |
| Realization | dashed | – | open triangle |
| Serving | solid | – | open arrowhead |
| Access | dotted | open arrowhead when it reads | open arrowhead when it writes |
| Influence | dashed | – | open arrowhead |
| Triggering | solid | – | filled triangle |
| Flow | dashed | – | filled triangle |
| Specialization | solid | – | open triangle |
| Association | solid | – | half arrowhead when directed |

A relationship can also start or end on another one between two elements, such as an
association from a business object to the flow it's carried on. Its end meets that line in
the middle, halfway along it wherever its element is, and they meet in a T, with no jump. Removing the relationship, or an element at its ends, removes those on
it. In a file, the end holds the other relationship's id.

Each end can have a multiplicity (at most 12 characters, such as `1` or `0..*`): 20 px along
from the end, below a level line or to the right of an upright one.

Its label (at most 60 characters) sits on the middle of its line and can be moved along it;
an influence's strength (at most 12, such as `+` or `--`) comes before it. Its properties
offer its kind, from a menu grouped into Structural, Dependency, Dynamic, and Other, then an
access's direction (Write, Read, Read / Write, or Unspecified), an influence's strength, or
whether an association is directed, then its label, its Source multiplicity and Target
multiplicity, and its line.

## Domain letters

A diagram can show each element's domain letter in its top-left corner (11 px, semibold, in
its border's colour): M for motivation, S strategy, C common, B business, A application, T
technology, and I implementation & migration. Junctions have none. It's turned on and off with
the toolbar's Domain letters button while nothing is selected, or Settings' Appearance; in a
file it's the diagram's `showDomainLetters: true`, left out when off.

## Export

- **SVG:** the scene; each relationship's ends are drawn as shapes of their own, not markers.
- **draw.io:** elements are draw.io's ArchiMate 3 shapes (`mxgraph.archimate3.application`
  with its `appType` and `archiType`), a junction an ellipse; relationships edges with
  draw.io's arrows for their ends (`diamondThin`, `oval`, `block`, `open`, `openAsync`);
  multiplicities are labels on their edge near each end, a domain letter a text cell in its
  element, and a relationship on another ends at a point on its line. Realization,
  specialization, and serving heads are a little larger than draw.io's own (`endSize` 12, 12,
  and 10).

## Import from ArchiMate XML

Import Diagram (and the MCP server's `import_diagram`) also reads an Open Group ArchiMate 3
Model Exchange file (`.xml`, as Archi and other tools export it), or a `.zip` holding one and
no `diagram.json` (`hiero-registry`'s `archimate_xml.rs`, after the prototype's
`archimate-xml-import.ts`):

- A model with one view becomes an ArchiMate diagram; a model with more becomes a Conceptual -
  High Level overview named after the model, with a block for each view, which opens the
  view's diagram, a sub diagram of the overview. Blocks are grouped by the view's folder under
  the model's Views, or by the domain at least 60% of its elements are in (Cross-Layer &
  Overview otherwise), the groups in two columns.
- Elements keep their places and sizes, 1.2 times larger (at least 120 × 60), and their
  nesting where ArchiMate 4 allows it. Types ArchiMate 4 merged become the common kinds (an
  application service a service, a business interaction a process), a constraint a
  requirement, a contract or representation a business object, a gap an assessment; notes,
  groups, and unknown types become groupings.
- Relationships keep their type, name, access, influence strength, direction, and bendpoints
  (as elbowed corners). Self references and a second relationship between the same two
  elements are left out.
- What wasn't imported as it was is listed after the import. Diagram ids come from the model's
  and view's identifiers, so importing the file again updates the diagrams it made.

## Stored data

```jsonc
// element props
{ "junctionType": "or" }      // junctions only; omit for And
{ "notation": "symbol" }     // kinds with a symbol; omit for a box
// connection props
{
  "relationType": "access",   // omit for association
  "accessType": "read",       // access only: "read" | "read-write" | "none"; omit for write
  "influenceStrength": "+",   // influence only
  "directed": true,           // association only
  "sourceMultiplicity": "1", "targetMultiplicity": "0..*",
  "label": "reads", "labelPosition": 30, "routing": "elbow", "vertices": [{ "x": 0, "y": 0 }]
}
// diagram
{ "showDomainLetters": true }  // omit when off
```

Rust shape: `Element<ArchimateKind, ArchimateProps>` and `Connection<ArchimateArrow>`.

## Checklist

- [x] Palette: the 43 kinds under their domains' headings, in their domains' colours
- [x] Square, rounded, and cut-corner outlines, a dashed grouping, And and Or junctions
- [x] Each kind's symbol in its top-right corner
- [x] Nesting: an element grows to hold others, lightens, and moves its name to its top
- [x] The eleven relationships, each with its line and ends, and the default between two kinds
- [x] An access's direction, an influence's strength, and a directed association
- [x] Straight, elbowed, and curved relationships, with corners, crossing with jumps
- [x] Either end of a selected relationship moved along its element's border, as a conceptual arrow's (see conceptual.md): drag the dot at its start or end near the border (`sourceAnchor`, `targetAnchor`); *Reset route* takes them away. Not for one that starts or ends on another relationship
- [x] SVG and draw.io (ArchiMate 3 shapes) export
- [x] MCP: `list_diagram_types`, `create_diagram`, `edit_diagram`
- [x] Relationships to and from relationships (such as an association to a flow): drawn
  onto its line, offered under Add relationship to and when dropped on a line, removed with it
- [x] Multiplicity at either end of a relationship
- [x] Domain letters (M, S, C, B, A, T, I) in elements' corners, turned on for the diagram
  from the toolbar (with nothing selected) or Settings' Appearance
- [x] The relationship menu grouped into Structural, Dependency, Dynamic, and Other, each kind drawn
  beside its name (44 × 14: its line, dashed `4 2.5` or dotted `1.5 2.5`, and its ends), the
  field showing the relationship as it's drawn; Access likewise. While a relationship is
  selected, the toolbar has the same two dropdowns, each showing only the line
- [x] Each kind's symbol, in its domain's colour, in the palette
- [x] Domains in the palette open and close, all closed at first, with Filter elements above
  them
- [x] Larger realization, specialization, and serving heads
- [x] Import an Open Group ArchiMate XML file: one view a diagram, several under an overview
- [x] Collapsed containers in an XML view (as BiZZdesign exports them) open a sub diagram of
  what they hold
- [x] Relationship and Access dropdowns (in Properties, and the toolbar's while one's selected)
  drawing each choice's line and ends
- [x] Symbol notation: 25 kinds can be drawn as their symbol (Display as symbol in Properties,
  or the toolbar's symbol button), in the editor, SVG, and draw.io
