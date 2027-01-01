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
| `server` | Server | Tall box with three lines (physical) / cube (virtual machine) / container ship with 4 px squares stacked two or three high round its bridge (container) | servers | – | Server type, Instance count |
| `database` | Database | Cylinder with an abbreviation (PSQL, MySQL, ORCL, Mongo, MSSQL, Cass, DB) | data | – | Database type, Node count |
| `firewall` | Firewall | Brick wall | appliances | – | – |
| `load-balancer` | Load Balancer | Circle with a small circle on its left joined to three on its right | appliances | – | – |
| `gateway` | Gateway | Box with twelve tiny network ports, in two rows of six | appliances | – | – |
| `storage` | Storage | Three stacked disks | data | – | – |
| `icon` | Icon | An icon pack's icon, 40×40, such as Amazon EC2's; an empty rounded tile without one | – | – | Icon, Instance count |
| `network` | Network | Square region, name top-left (16 px) centred in its 40 px header, outline half a pixel thinner than the line weight (at least 1 px) | networks | zone | Icon |
| `zone` | Zone | Square region, name bottom-left (14 px) in a network, with the line between it and the next as thin as the network's outline; on its own, rounded and dashed, its name top-left (14 px) and no footer, or an overlay (below). 20 px header and footer | zones | user, server, database, load-balancer, gateway, storage, icon | Color, Overlay, and Layer order (only when outside a network), Font size, Vertical and Horizontal position, Icon |

Every figure kind (user through icon) can have arrows to every other figure kind. A figure's
name is 13 px bold, 16 px a line, on at most two lines under it. A figure is selected and picked
in a box round it and its name, as drawn (at least 56 px wide, or the figure's width and 16 px,
or its name's and 14 px, but never wider than its area, and down to 6 px under its name), rather
than its whole area; its link mark, the perspective badge, and the round handle for drawing an
arrow go on that box. In a zone, a figure counts only down to its name's end (on a 10 px grid),
unless it was given a height, so a zone fits round what's drawn of it.

**Icon packs:** a diagram's `iconPacks` (any of `aws`, `aws-resources`, `aws-groups`, and `gcp`,
in that order, left out when empty) add those icons to its palette. They're ticked on the Add
Diagram page, in Settings' Appearance, or in the diagram's properties with nothing selected. With
any, the palette is a filter over closed groups: *General* (the kinds above, with their keys), then
each pack's categories, each with its color and count. The filter finds an icon by its name, its
category, or its pack. Clicking an icon adds it, in the selected zone if there is one; dragging it
puts it where it's dropped. An AWS group, such as a VPC, adds a zone with its icon, an overlay when it's outside a network, and any other
icon an `icon` element, each named after it. The `icon` kind isn't in the palette by itself.
An element keeps its icon whichever packs the diagram has. The 829 icons are in the crate's
`assets/icons/`, written by `scripts/extract-icon-packs.py`, and read by `icons.rs`.

**Icons in regions:** a network's or zone's icon is 24×24 in its top-left corner (8, 6), and a name
in that corner starts beside it, 40 px in.

**Overlays:** a zone outside a network with *Overlay* ticked has its color's fill at 30%
opacity (`fill-opacity` in SVG, `fillOpacity` in draw.io), its border, name, and icon staying solid,
so it can go round other zones. It holds nothing: what's
dropped in it goes in the zone under it, or on the canvas, and ticking it lets go of what the zone
held. It's picked anywhere in it, as any zone, the topmost zone first and figures before zones. The
toolbar has an *Overlay* toggle too, for a zone outside a network. In a network, a zone fills its
part whether or not it's ticked.

**Layer order:** *Send backward* and *Bring forward*, in the toolbar and in the properties, change a
zone outside a network with the one drawn before or after it, among those outside networks. It's
their order in the file, so nothing else is stored.

**Instances:** when a server's or an icon's instance count or a database's node count is more than 1, it's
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

These are the type-specific `rules` hooks. They're all UI-free and unit-testable. Elements move in
half grid steps, as in every type ([shared.md](shared.md#moving-and-sizing)).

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
   snapped to half the grid (`distribute`). Networks and zones are sized in 10 px steps, half a grid
   square, so they line up with the figures (`resize_step`). Resizing a zone inside a network resizes the network to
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
    each arrow from outside the zone enters it, centred on the line and drawn over it. On the
    zone's top or bottom edge it's 44×21, 3 rows of 4 bricks; on its left or right one it stands
    upright, 21×44, 6 rows of 2. It has no name. An arrow drawn both ways
    counts as coming in. Arrows within the zone or going out don't get one. What has
    its middle inside the zone counts as within it even when the zone doesn't hold it, as with an
    overlay or a zone drawn round others. These firewalls
    aren't elements: they can't be selected or moved, and follow the arrows. They're in the SVG
    and draw.io exports too. (Not in the prototype.)

## Element properties

| Field | Applies to | Rule |
|---|---|---|
| Name | all | Required, at most 100 characters |
| Server type | server | Select: (Physical) / Virtual Machine / Container |
| Instance count | server, icon | A whole number from 1 to 9999, a minimum such as `50+`, or a range such as `50-100` (first number smaller). Unset means 1. |
| Database type | database | Select: (Database (DB)) / the table above |
| Node count | database | As instance count |
| Color | zone outside a network | Select: (Blue) / Red / Yellow / Green |
| Overlay | zone outside a network | Checkbox, and a toggle in the toolbar |
| Layer order | zone outside a network | Buttons: Send backward, Bring forward, each off when there's none to pass |
| Font size | zone | Select; any whole size from 8 to 48 in a file. Unset means 14 |
| Vertical position | zone | Select: (Default) / Top / Bottom. Unset means the bottom in a network, or else the top |
| Horizontal position | zone | Select: (Left) / Center / Right |
| Icon | icon, network, zone | Select: (None) / the icons of the diagram's packs, or every pack's when it has none; for a network or zone, AWS's groups too |
| Firewall | zone | Checkbox: a firewall where each arrow comes in (rule 10) |
| Parent | figures that can be held | A select of the zones |
| Arrows list and Add arrow to | figure kinds | Same as conceptual |

## Arrows

- Routing and line styles are shared ([shared.md](shared.md#arrows)). There's no manual
  straightening. An arrow and the one back the other way share the first's line.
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
  - an icon: its service's, such as `TCP 5432` for Amazon RDS (`Icon::arrow_defaults`)
  - anything else: `HTTPS 443`
- Changing a database's type moves the arrows to it that use the old type's port to the new
  type's port. Arrows given another port keep it (new in Rust).
- Two arrows between the same elements in opposite directions, with the same protocol and port,
  are drawn as one line with a head at each end and one tag. Each is still its own arrow:
  clicking the line selects the first, and the other is selected from either element's list of
  arrows. Changing one's protocol or port draws them apart again (new in Rust).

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

Shared ([shared.md](shared.md#line-weight)); a diagram from before the setting existed is *Thick*.
It applies to networks, zones, figures, and zone firewalls, and to the protocol/port tags on
arrows. A physical diagram's arrows are as thick as its lines too, with 10 px heads; networks'
outlines and the lines between their zones are half a pixel thinner (at least 1 px).

## Export

Uses the shared SVG and draw.io writers. Networks and zones are square regions with their names
in a corner, and the figures map to `PhysicalFigure` looks. The exports use the same outline and
arrow colors as the editor.

## Stored data

The props, each with its values and what's left out for the default, are in the generated
[`references/types/physical.md`](../../.agents/skills/arch-hiero-app/references/types/physical.md#props),
from the type's `PROPS_DOC` (a test checks it names every Rust field).

Rust shape: `Element<PhysicalKind, PhysicalProps>`, a fieldless kind enum with `PhysicalProps { database_type, server_type, instance_count, zone_color, firewall, overlay, icon_id, font_size, name_position, name_align }` flattened beside it, and arrows as `Connection<PhysicalArrow { protocol, port }>`.

## Parity checklist

- [ ] SVG and draw.io export that match the prototype — *the writers are line-by-line ports of the prototype's and are unit-tested, but haven't yet been compared with files the prototype exported*

The 23 finished items are in [done.md](done.md#physical-diagram).
