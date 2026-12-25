# Physical diagram

**Type id:** `physical` · **Has arrows:** yes (protocol + port) · **Custom colors:** yes (12) · **Line weight:** medium by default
**Rust crate:** `crates/diagrams/hiero-physical`
**Prototype source:** `arch_hiero/src/app/diagrams/physical/`, `model/physical-diagram.ts`,
`utils/physical-figures.ts`, `utils/physical-diagram.ts`

Shows the infrastructure: networks divided into zones, the users, servers, databases, appliances,
and storage inside them, and the traffic between them with its protocol and port.

## Elements

The figure kinds take a 120×100 area: a 40 px tall figure at the top, with room for a name of up
to two lines underneath. Each figure's name, and a server's or database's instance count, is
in the *labels* color with no background, so whatever is behind it, such as its zone, shows
through, in the editor and the SVG and draw.io exports. Figures are drawn on top of zones and
networks (`onTop`).

| Kind | Label | Figure | Fill | Can contain | Extra properties |
|---|---|---|---|---|---|
| `user` | User | Person (same as the conceptual actor) | users | – | – |
| `server` | Server | Tall box with three lines (physical) / cube (virtual machine) / container ship carrying squares (container) | servers | – | Server type, Instance count |
| `database` | Database | Cylinder with an abbreviation (PSQL, MySQL, ORCL, Mongo, MSSQL, Cass, DB) | data | – | Database type, Node count |
| `firewall` | Firewall | Brick wall | appliances | – | – |
| `load-balancer` | Load Balancer | Circle with a small circle on its left joined to three on its right | appliances | – | – |
| `gateway` | Gateway | Box with three small ports on its left | appliances | – | – |
| `storage` | Storage | Three stacked disks | data | – | – |
| `network` | Network | Square region, name top-left (16 px) centred in its 40 px header, outline half a pixel thinner than the line weight (at least 1 px) | networks | zone | – |
| `zone` | Zone | Square region, name bottom-left (14 px) in a network, with the line between it and the next as thin as the network's outline; on its own, rounded and dashed, its name top-left (16 px) and no footer. 20 px header and footer | zones | user, server, database, load-balancer, gateway, storage | Color (only when outside a network) |

Every figure kind (user through storage) can have arrows to every other figure kind. A figure's
name is 13 px bold, 16 px a line, on at most two lines under it. A figure is selected and picked
in a box round it and its name, as drawn (at least 56 px wide, or the figure's width and 16 px,
or its name's and 14 px, but never wider than its area, and down to 6 px under its name), rather
than its whole area; its link mark, the perspective badge, and the round handle for drawing an
arrow go on that box. In a zone, a figure counts only down to its name's end (on a 10 px grid),
unless it was given a height, so a zone fits round what's drawn of it.

**Instances:** when a server's instance count or a database's node count is more than 1, it's
shown in a small black box with round ends and white text beside the figure's bottom-right
corner, level with its bottom (never lower), and far enough right to clear the head of an arrow
coming in at the figure's right (a physical server's and a container ship's move out past it): "3" (a circle), "50+", or "50-100". A count can also be a minimum or a range (new in Rust; the prototype shows "×3" to
the right of the figure).

**Database types:**

| Value | Label | Abbreviation | Default port |
|---|---|---|---|
| (unset) | Database | DB | 5432 |
| `postgresql` | PostgreSQL | PSQL | 5432 |
| `mysql` | MySQL | MySQL | 3306 |
| `oracle` | Oracle | ORCL | 1521 |
| `mongodb` | MongoDB | Mongo | 27017 |
| `mssql` | Microsoft SQL Server | MSSQL | 1433 |
| `cassandra` | Cassandra | Cass | 9042 |

**Zone colors** (only for a zone outside a network). The zone is drawn with rounded corners, a
dashed border, and its name top-left. The fills are reused from the deployed component
diagram's colors, so they live in `hiero-core::palette`.

| Value | Fill | Border/name |
|---|---|---|
| blue (default, unset) | `#dae8fc` | `#2d5f9e` |
| `red` | `#f8cecc` | `#9c3530` |
| `yellow` | `#fff2cc` | `#806614` |
| `green` | `#d5e8d4` | `#356b24` |

## Layout rules (the hard part)

These are the type-specific `rules` hooks. They're all UI-free and unit-testable.

0. **Half grid steps (shared):** positions snap to 10 px, half the grid, when an element is
   placed, dragged, dropped, pasted, moved with the arrow keys (Shift still moves five whole
   squares), or moved by an agent, so a figure such as a load balancer can be centred over two
   servers. Sizes still change in whole grid steps. Every type does this.

1. **New diagram:** starts with an **End User** zone across the top (at 40,40). Under it is an
   **Intranet** network divided into **Perimeter**, **Business**, and **Restricted** zones,
   each 600×200.
2. **Zones fill their network:** they're stacked from under the network's header, in order,
   across its full width, with the last zone taking any room left at the bottom. Whatever a zone
   holds moves with it.
3. **New network:** starts with copies of the zones in the first network on the diagram, at that
   network's size, or the default three zones if there's none. It's placed to the right of the
   last network, level with the first. The first network goes under anything stacked across the
   top, such as End User. Zones stacked above a new network (End User) are widened to span it.
4. **Zone dropped on a network:** divides the network, under its other zones.
5. **Resizing:** resizing a network shares its new height among its zones in proportion,
   snapped to the grid (`distribute`). Resizing a zone inside a network resizes the network to
   match, from either corner. A network can't shrink past what its zones need to hold their
   contents. A zone, in a network or on its own, can shrink from either corner down to room for
   what it holds, all together, with its header, padding, and footer, wherever in it they were:
   what it holds moves along, all together, only as far as keeps it inside. A zone resized from
   its top-left corner keeps what it holds as far from its top as it was.
6. **Moving zones:** a zone stays inside its network, across its full width, and only moves up
   and down. Dragging it takes the place in the stack where its middle lands, swapping with the
   zones it passes. Up and down arrow keys swap it with its neighbour. Left and right do
   nothing.
7. **Figures in zones:** an element dropped in a zone stays within the room the zone has (inside
   its padding, below its header, above its footer), so the zone and its network keep their
   size. If an arrow key moves an element that's already against a zone edge, it crosses into
   the next zone (or onto the canvas), within that zone's room.
8. **Firewalls stand alone:** they're never inside a zone or network, so one can sit across the
   edge between two zones or two networks, and doesn't move with them. A legacy firewall saved
   with a parent is drawn on its own.
9. **Removing** a network's last zone removes the network too.
10. **Zone firewalls:** a zone with **Firewall** ticked shows a firewall figure on its edge where
    each arrow from outside the zone enters it, centred on the line and drawn over it. It's two
    bricks tall, half a Firewall element's height, and has no name. An arrow drawn both ways
    counts as coming in. Arrows within the zone or going out don't get one. These firewalls
    aren't elements: they can't be selected or moved, and follow the arrows. They're in the SVG
    and draw.io exports too. (Not in the prototype.)

## Element properties

| Field | Applies to | Rule |
|---|---|---|
| Name | all | Required, at most 100 characters |
| Server type | server | Select: (Physical) / Virtual Machine / Container |
| Instance count | server | A whole number from 1 to 9999, a minimum such as `50+`, or a range such as `50-100` (first number smaller). Unset means 1. |
| Database type | database | Select: (Database (DB)) / the table above |
| Node count | database | As instance count |
| Color | zone outside a network | Select: (Blue) / Red / Yellow / Green |
| Firewall | zone | Checkbox: a firewall where each arrow comes in (rule 10) |
| Parent | figures that can be held | A select of the zones |
| Arrows list and Add arrow to | figure kinds | Same as conceptual |

## Arrows

- Routing is the shared `route_connections` (facing sides, straight where they overlap, else
  spread evenly). There's no manual straightening.
- Arrows take the shared line styles and corners (see the conceptual spec's *Line styles*). An
  arrow and the one back the other way share the first's line.
- An arrow at a figure's left or right side ends on its drawn outline (a database's cylinder, a
  virtual machine's cube; on a container ship, level with the ends of its hull), not on its box. Figures that can
  show an instance count take side arrows higher up (servers and container ships in the top
  32 px, databases and virtual machines in the top 24 px), so a level arrow and its head pass
  above the count. An end at a figure's bottom moves down to just under its name.
- Every arrow has a **protocol** and a **port**, both required and at most 20 characters. They
  appear in a tag on the middle of the line ("HTTPS:443"): 16 px tall, its text 10 px, with 5 px
  beside it, and at least 26 px wide. The tag is placed so it doesn't cover figure names.
- A new arrow starts with the target's defaults:
  - a database: `TCP` on the database type's port
  - storage: `TCP 445` (SMB)
  - anything else: `HTTPS 443`
- Changing a database's type moves the arrows to it that use the old type's port to the new
  type's port. Arrows given another port keep it (new in Rust).
- Two arrows between the same elements in opposite directions, with the same protocol and port,
  are drawn as one line with a head at each end and one tag. Each is still its own arrow:
  clicking the line selects the first, and the other is selected from either element's list of
  arrows. Changing one's protocol or port draws them apart again (new in Rust).
- Removing an element removes its arrows. Removing a zone or network keeps what it holds on the
  diagram, outside it, with its arrows: a removed network's zones keep their figures.

## Colors

| Key | Default | Used for |
|---|---|---|
| `users` | `#d0e6fb` | User figure |
| `servers` | `#c5e0b4` | Server figure |
| `data` | `#ffe599` | Database and storage |
| `appliances` | `#f8cecc` | Firewall, load balancer, and gateway (the prototype's is `#f6c6d7`) |
| `networks` | `#e0e0e0` | Network fill |
| `zones` | `#f5f5f5` | Zone fill, and the background behind figure names |
| `arrows` | `#333333` | Arrow lines and heads |
| `protocols` | `#eeeeee` | Protocol/port tag fill |
| `lines` | `#333333` | Outlines of figures, networks, zones, and tags |
| `labels` | `#0b3d91` | Names under figures |
| `networkNames` | `#0b3d91` | Network names |
| `zoneNames` | `#0b3d91` | Zone names |

## Line weight

Settings, on its Appearance tab, offers **Line thickness**: *Thin* (1 px), *Medium* (1.5 px), or *Thick* (2 px),
stored as the diagram's `lineWeight`. New diagrams, the samples, and imported files that don't
set it start at *Medium*; a diagram from before the setting existed keeps its old look (*Thick*)
until it's changed, and exports always write it. Every line of its elements (networks, zones,
figures, and zone firewalls) and of the protocol/port tags on arrows is drawn that thick, the
same in every diagram type, in the editor and the exports. A physical diagram's arrows are as
thick as its lines too, with 10 px heads; networks' outlines and the lines between their zones
are half a pixel thinner (at least 1 px).

## Canvas

The area elements can be placed on grows and shrinks with what's on it, in every direction:
while editing, the editor's paper is what's drawn with 120 px of room on all four sides, out to
whole grid steps, and at least 1600 × 1000 px. It starts at the top-left corner while what's
drawn does, so dropping a shape on an empty diagram never moves it, and grows up and to the
left, past it, when elements are moved there; what's on screen stays put as it grows. The
paper always fills the window, and dragging something near or past the window's edge scrolls
that way, so there's always room to take it further. Nothing is stored for it: a
`canvasWidth` or `canvasHeight` in a file from before is ignored, and left out of the file
written. Exports are cropped to what's drawn, as before.

## Export

Uses the shared SVG and draw.io writers. Networks and zones are square regions with their names
in a corner, and the figures map to `PhysicalFigure` looks. The exports use the same outline and
arrow colors as the editor.

## Stored data

```jsonc
// element props
{ "serverType": "virtual-machine", "instanceCount": 3 }   // server
{ "databaseType": "postgresql", "instanceCount": 2 }      // database
{ "instanceCount": "50+" }  { "instanceCount": "50-100" }  // a minimum or a range is text
{ "zoneColor": "red", "firewall": true }                  // zone
// connection props
{ "protocol": "HTTPS", "port": "443" }
```

Rust shape: `Element<PhysicalKind, PhysicalProps>`, a fieldless kind enum with `PhysicalProps { database_type, server_type, instance_count, zone_color, firewall }` flattened beside it, and arrows as `Connection<PhysicalArrow { protocol, port }>`.

## Parity checklist

- [x] Starting elements on a new diagram
- [x] All 9 figures, including the 3 server variants and the database abbreviations
- [x] Zone stacking, swapping, proportional resize, and network copying zones
- [x] Figures confined to a zone's room. Arrow keys cross zone edges.
- [x] Firewall stands alone. Removing the last zone removes the network.
- [x] Zone colors outside networks
- [x] Zone firewalls on incoming arrows (beyond the prototype)
- [x] Arrows with protocol and port tags and the default rules
- [x] 12 custom colors
- [x] Per-diagram line thickness for elements, thin or thick (beyond the prototype)
- [x] View mode, the default when opening from the list: no palette, properties, or grid; the paper fills the window to its edges but scrolls only as far as the drawing goes (with a one-grid margin), which starts in the top-left corner; drag with any button, scroll, zoom, and export (beyond the prototype)
- [x] Path in the top bar: the diagrams the open one was reached through, from "Diagrams" on, each a link back to it; names longer than 24 characters are cut short, with the full name on hover (beyond the prototype)
- [x] Sub diagrams and links: an element can link to any other diagram, picked in its properties, or add a new one as a sub diagram of its diagram, and opens it by clicking it in view mode; many elements can link to one diagram, and removing a link keeps the diagram. Settings lists a diagram's sub diagrams and removes them when its changes are saved; the list shows them under their diagram, and deleting a diagram deletes them. A link to a deleted diagram is dead: it counts as no link, exports leave it out, and saving a version drops it. draw.io exports add linked diagrams, then any other sub diagrams, as linked pages, and .zip exports hold the sub diagrams, which import back under their parents (beyond the prototype)
- [x] Perspectives: any element can have perspectives (a name, its own once, an optional value, and its badge's colour and border), added in its properties' Perspectives (Name, Value, Color, and Border); in the file, `perspectives`, as a C4 element's, whose description and link are kept but not offered. Viewing or editing, the toolbar's Perspective button (a cube, the perspective shown or None, and a chevron listing None and each perspective, beside the tag buttons and before Help) shows each element's value from the perspective chosen, on a badge centred on its top-right corner, fading those without it; a network or zone shows its value too, but isn't faded. A faded element's fade leaves out what's drawn over it, such as the components an application holds: each of those fades, or not, by its own perspectives. Only elements fade: the arrows and their labels stay as they are, over faded elements too. The perspective stays as viewing and editing switch. A badge without a colour is drawn in the canvas's text colour, not the accent; an element's link mark moves below its badge; and the view and a scene's framing hold the badges, so none is cut off at the edge. While editing, a badge of an element its tags hide is faint with it. While scenes are in play, nothing is faded for want of the perspective, and each badge is drawn as its element is: faint with it when a scene hides it, and fading in and out with it
- [x] Move an arrow's protocol and port tag along its line: drag it, or set Tag position (0–100%, with Reset) in its properties. In the file, `labelPosition`, left out on the middle (50); a tag moved by hand isn't shifted off a firewall. Kept in draw.io and SVG, and offered by MCP
- [ ] SVG and draw.io export that match the prototype — *the writers are line-by-line ports of the prototype's and are unit-tested, but haven't yet been compared with files the prototype exported*
- [x] While editing, the toolbar's formatting controls, before Download: a selected zone's Color (not a stacked one's), or a selected arrow's line style (Straight, Elbowed, Curved), each one undo step. Downloads are one menu
- [x] Move either end of a selected arrow onto another element: drag the dot at its start or end (the target is outlined), or Tab to the dot and press arrow keys to step through the elements it can go to. It keeps its protocol, port, and line style, but not corners drawn for its old ends; one undo step. MCP: `reconnect_connection`
- [x] Move either end of a selected arrow along its element's border, as a conceptual arrow's (see conceptual.md): drag the dot at its start or end near the border (`sourceAnchor`, `targetAnchor`); *Reset route* takes them away; in both exports, files, and the MCP server
- [x] Where two arrows cross, one hops over the other on a 6 px semicircle (a horizontal piece over a vertical one, else the one drawn later), on the canvas and in SVG; close crossings share one flat-topped bridge, and none come within 14 px of an arrow's ends. Two arrows that only touch where one turns, as where one leaves a trunk it shares with another, don't cross, so neither hops. draw.io: `jumpStyle=arc;jumpSize=6`
- [x] While editing with nothing selected: the toolbar's Line thickness (Thin, Medium, or Thick) before Download, each one undo step; and the Properties tab's Name and Description of the diagram, typed into at once, as Settings' are, typing in either one undo step
