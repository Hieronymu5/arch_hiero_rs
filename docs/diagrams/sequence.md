# Sequence

**Type id:** `sequence` · **Sub types:** none · **Has arrows:** yes (messages) · **Custom colors:** no (each participant picks one of four) · **Line weight:** medium by default
**Rust crate:** `crates/diagrams/hiero-sequence`
**Reference:** UML sequence diagrams (no prototype: new in the Rust app)

Shows how participants work together over time: they stand in a **row along the top**, each
with a **lifeline** running down from it, and the **messages** they send each other go across
between the lifelines, the first at the top and each later one below it. The participants are
the conceptual diagram's actors, applications, and components, drawn the same way.

## Participants

| Kind | Label | Default size | Drawn as | Props |
|---|---|---|---|---|
| `actor` | Actor | 120×80 | A person (or a bot) with its name under it | `color`, `agent: true` for a bot |
| `application` | Application | 160×80, resizable in width | A box with its name in bold, and any description under it | `color` |
| `component` | Component | 160×80, resizable in width | A box as an application is, or a database or storage figure (120×80) with its name under it | `color`, `componentType: "database" \| "storage"` |

Every participant has a **color**: blue (the default, left out), `green`, `red`, or
`yellow`, from the shared palette (`hiero_core::palette`). The participant is filled with its
light shade and bordered with its dark one, and its lifeline and activations take the same
color.

Every participant has a **name**: required, at most 100 characters, drawn in bold.
Applications and components also have an optional **description** (the element's
`description`, at most 500 characters, left out when blank), drawn under the name in regular
13 px type, keeping its line breaks and cut with "…" after three lines. A box is 80 px tall,
or taller when its name (up to two lines) and description need it, with 10 px above and below
them, rounded up to the next 20 px; it can't be made taller or shorter by hand. A component
drawn as a database or storage, like an actor, shows only its name, so its description is
kept but not drawn, and its properties panel offers none. The draw.io file has the name in
`<b>` and the description in a 13 px `<span>` under it.

A new diagram starts with an actor named *User* and an application named *Application*.

### The row

- Participants stand in one row: their tops are at y 40, and the first starts at x 40.
- Their order is the order of their centres. Dragging one left or right and letting it go
  between two others puts it there; it can't leave the row, so its y is ignored. The arrow
  keys (or **Move left** and **Move right** in its properties) swap it with its neighbour;
  up and down do nothing.
- Each stands at least 60 px from the one before. Where the messages between two neighbours,
  or the messages the left one sends itself, have text too wide for that, they're moved apart
  until it fits, so the row is arranged again whenever a message changes.
- A participant added with a click goes at the end of the row; one dropped from the palette
  goes where it's dropped.
- Removing a participant removes its messages, and the row closes up.

## Messages

Messages are the type's arrows. Any participant can send any number of messages to any
other, or to itself. The order of a diagram's messages (the order of its connections, kept
in the database's `ord` column and in files) is time: the first is drawn at the top.

| `kind` | Name | Drawn as |
|---|---|---|
| left out | Call | A solid line with a filled head: the sender waits for the answer |
| `async` | Asynchronous | A solid line with an open head: the sender carries on |
| `return` | Return | A dashed line with an open head: the answer to a call, back to its caller |

A message's `label` (≤ 100 characters) is shown centred above its line, over a gap in any
lifeline it crosses: the call, such as `getOrder(id)`, or for a return what comes back, such
as `Order`. A message a participant sends itself goes out 40 px to the right of its lifeline,
down 30 px, and back, with its text to the right of the loop.

Its text can take several lines (Shift+Enter when typed in place, or new lines in the
properties' Text field), 16 px apart: over a line, the last line where a single line would be
and the others above it, the message lower by them; beside a loop, the lines centred on it. The
participants are spaced for the widest line. The SVG draws each line as its own text, and
draw.io breaks them with `<br>`.

- A new message goes last. A message drawn straight back after a call (from the call's target
  to its sender) starts as a return; any other starts as a call.
- **Add return** on a call adds its return right after it.
- **Reordering:** drag a message up or down and let it go: it goes before the first other
  message below that height. Or select it and press the up and down arrow keys, or use **Move
  up** and **Move down** in its properties. An agent uses `move_connection {id, index}`.
- A message can be dropped anywhere on a lifeline, not only on its participant.

### Spacing

From the bottom of the tallest participant (a figure's name may go to a second line) to the
first message is 60 px, and each message is 50 px below the one before; a message to itself
takes 30 px more. The lifelines run 40 px past the last message, or 160 px when there are
none.

### Activations

A call opens an **activation** on its receiver: a 12 px bar on its lifeline, in its color,
from the call down to the receiver's next return, which closes it. A call that's never
answered lasts until the last message to or from its receiver. Activations nest: a call
received while one is open draws its bar 6 px to the right, over the first. Messages start and
end on the side of the innermost open activation facing the other participant. Asynchronous
messages, and messages to the sender itself, open none. Every bar is at least 20 px long.

## Notes

A **note** is a folded box of text, in yellow, with its place in time among the messages: it's
stored as a connection with `kind: "note"`, so it's in the same order, and can be in tags as
messages are. It's **over** its participant (its source and target are the same), **left of** or
**right of** it (`notePlacement: "left" | "right"`), or over every participant from its source
to its target, reaching past both.

- Its text (`label`, ≤ 500 characters) wraps to fit a box from 100 px to 180 px wide, or as
  wide as the participants it spans, plus 60 px; each line is 16 px, with 8 px above and below
  and 10 px either side. Its top is 16 px above where the next message would be, and the next
  message is 34 px below its bottom. Beside a participant it's 14 px from its lifeline, or its
  activation; the row moves apart to fit it, and the first participant moves right to fit a
  note left of it.
- Notes open no activation, but one never answered lasts until the last note on it too.
- **Adding**: the palette's Note entry (key 4), dropped on the canvas, goes beside or over the
  nearest lifeline (over it within 35 px of it) at the place in time where it's dropped; clicked,
  or a participant's **Add note**, goes over the selected (or first) participant, last.
- **Moving**: dragged any way, it goes beside or over the lifeline it's dragged to, a note
  over several keeping how many it spans, and in time as a message does. Up and down move it
  earlier or later; left and right step it through left of, over, and right of each
  participant in turn; Shift+Right makes it span one more participant, and Shift+Left one fewer.
- **Properties**: its text (several lines), its participant, its placement (over, left of, right
  of), and, over, the participant it spans to (**Span across**).
- Double-clicking it types its text in place, Shift+Enter starting a new line.
- The SVG draws its box and fold as paths, and its lines centred; draw.io has it as a `note`
  shape with its lines joined by `<br>`.

## Exports

The SVG export draws the scene. The draw.io file has the participants as cells (figures with
the same stencils as the conceptual diagram's), the lifelines as dashed edges between points,
the activations as boxes, and the messages as edges between points on the lifelines (`block`
heads for calls, `open` for the others, returns dashed), with loops for messages to the sender.

## DSL

The diagram can also be written in the DSL of
[js-sequence-diagrams](https://bramp.github.io/js-sequence-diagrams/) (`hiero-sequence`'s
`dsl.rs`, following the prototype's `sequence-dsl.ts`): `Title:` the diagram's name, then a
`participant` line for each participant from left to right, then a line for each message in
time order, `->` for a call, `->>` for an asynchronous message, and `-->>` for a return. A
participant whose name can't stand unquoted (an arrow's characters, `:`, `,`, `#`, quotes, a
leading keyword, a trailing ` as x`, or a name another has), or that shows a description, is
declared as `participant "Name\nDescription as Alias"`.

- **Viewing**: a Diagram / DSL tab bar under the toolbar. The DSL tab shows the DSL with line
  numbers and colours, and a copy button. DSL in the toolbar's Download menu, beside SVG and draw.io, saves it as
  a `.txt` file; History's Export offers it for a version too, and MCP's `export_diagram` as
  format `dsl`.
- **Editing on the DSL tab**: the DSL can be typed; Save (or Cmd+S) puts it in the diagram's
  place, as one undo step, before the version is asked for. Its title becomes the diagram's
  name. Participants keep their kind, colour, link, and tags when one with the same name and
  description, or else the same name, is already there; others are added as applications, and
  the row is arranged again. A line that can't be read stops the save and is marked, with why.
  `-->` and `--` (dashed with a filled head, which isn't drawn here) are marked as errors while
  typing. Undo Changes puts back the DSL; Upload File replaces the diagram from a `.txt` or
  `.dsl` file (at most 5 MB) at once, reading `-->` and `--` as returns.
- Notes are `Note left of A: text`, `Note right of A: text`, `Note over A: text`, or `Note over
  A,B: text` for a note over every participant from A to B, with `\n` for their line breaks,
  as in a message's text.

## Checklist

- [x] Actors, applications, and components in a row, colored blue, green, red, or yellow with
      their lifelines
- [x] Bold names, and optional descriptions on applications and components, their boxes
      growing to fit
- [x] Calls, asynchronous messages, and returns, with text, and messages to the sender
- [x] Reorder participants by dragging, arrow keys, and buttons
- [x] Reorder messages by dragging, arrow keys, and buttons; agents with `move_connection`
- [x] Activations
- [x] SVG and draw.io export; MCP server
- [x] js-sequence-diagrams DSL: a DSL tab, edited while editing, a file upload, and a download
- [x] Notes: left of, right of, or over participants, added from the palette or a participant,
      dragged and stepped with the arrow keys, in SVG, draw.io, the DSL, and MCP
- [ ] Fragments (`alt`, `loop`, `opt`)
- [ ] Creating and destroying participants partway down
- [x] While editing, the toolbar's formatting controls, before Download: a selected participant's Color, one undo step. Downloads are one menu
- [x] Move either end of a selected message onto another participant: drag the dot at its start or end along the message to another lifeline, or Tab to the dot and press arrow keys. It keeps its text, kind, and place in time; not a note's, which sits over participants. MCP: `reconnect_connection`
- [x] While editing with nothing selected: the toolbar's Line thickness (Thin, Medium, or Thick) before Download, each one undo step; and the Properties tab's Name and Description of the diagram, typed into at once, as Settings' are, typing in either one undo step
