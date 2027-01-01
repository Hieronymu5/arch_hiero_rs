# State diagram

**Type id:** `state` · **Has arrows:** yes (transitions) · **Custom colors:** no (five fixed colors per element) · **Line weight:** medium by default
**Rust crate:** `crates/diagrams/hiero-state`; its circles and bars are in `hiero-core`'s `state_shapes.rs`
**Reference:** the prototype's `model/state-diagram.ts` and `diagrams/state/state-diagram/`

The states one thing can be in, such as an order, and the actions that take it from one to
another.

## Elements

| Kind | Default size | Resizable | Drawn as |
|---|---|---|---|
| `state` | 160×80 | yes | A box with round corners (radius 12), its name in bold in the middle. With a description, a line across its middle parts the name, in the upper half, from the description, in the lower. |
| `start` | 40×40 | no | A solid circle |
| `end` | 40×40 | no | A ring round a dot (55% of it) |
| `fork`, `join` | 120×20 | yes, down to 20×20 | A bar 8 px thick in the middle of its area |
| `group` | 320×200 | yes | A dashed area, its fill 30% opaque, behind everything else |

- Starts, ends, forks, and joins are black, and white on the dark canvas. Their names aren't
  drawn, so they're only typed in the properties.
- A group is laid over the states that belong together. It holds nothing, so moving it leaves
  them where they are.
- Only a state can link to another diagram.

## Properties

| Field | Applies to | Rule |
|---|---|---|
| Name | all | Required, at most 100 characters |
| Font size | state, group | The name's, 16 px unless set. A description is 94% of it, at least 11 px. |
| Description | state | At most 500 characters |
| Vertical position | group | *Top* (the default) or *Bottom* |
| Horizontal position | group | *Left* (the default), *Center*, or *Right* |
| Color | state, group | *Blue* (a state's default), *Green*, *Red*, *Yellow*, or *Grey* (a group's) |
| Orientation | fork, join | *Horizontal* (the default) or *Vertical*. Changing it swaps the width and height round the middle, to the 10 px grid. |

The toolbar has the color, font size, and a group's two positions.

## Transitions

- They go from a state, start, fork, or join to a state, fork, join, or end, as often as needed
  between the same two.
- A fork takes one in, and a join lets one out. Files and agents are refused more, with the
  reason.
- Only a state can lead to itself, from Add transition in its properties; dragging never does
  that. It loops round a corner as an [entity relationship diagram](erd.md#relationships)'s does.
- A transition has an action (at most 100 characters, 16 px), on the middle of its line, which
  can be moved along it.
- Straight and curved ones point at the middle of a start or end and stop at its edge. They meet
  a fork or join at its bar, not at the edge of its area.
- Ones that leave or reach the same element don't jump over each other.

## Export

- **SVG:** the scene.
- **draw.io:** a state with a description is a two-row table in its box; an end is a ring with its
  dot in it.

## Data

What `props` hold is in
[the generated reference](../../.agents/skills/arch-hiero-app/references/types/state.md).
Everything at its default is left out.
