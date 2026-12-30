//! Zones: a network's zones fill it, stacked from top to bottom, and what's in a zone stays within
//! the room it has. Resizing, moving, and removing either keeps the two in step.
//!
//! The flowchart's swimlanes (its `lanes`) began as a copy of this. They're kept separate on
//! purpose, so the two can work differently.

use std::collections::HashMap;

use hiero_core::engine::{DiagramType, Dir, El, Engine, Laid, Placement, descendant_ids};
use hiero_core::geometry::{GRID, Point, Rect, Size, max_of, min_of};
use hiero_core::layout::{
    ContainerRect, MIN_CONTAINER_SIZE, clamp_into, fit_container, snap_to_grid_by,
    stacked_placement,
};
use hiero_core::model::{ElementId, KindInfo};
use hiero_core::text::MeasureText;

use crate::model::{DEFAULT_NETWORK_ZONES, Physical, PhysicalKind};

mod resizing;
mod standalone;

pub use resizing::{resize_limits, resize_step, resized};
pub use standalone::{ZoneOrder, is_overlay, reorder_zone, zone_order};

type PEngine = Engine<Physical>;
type PLaid = Laid<Physical>;

fn info(kind: PhysicalKind) -> &'static KindInfo<PhysicalKind> {
    Physical::info(kind)
}

/// Whether `element` is stacked in a container that holds a stack, as a zone in a network.
pub fn is_stacked(eng: &PEngine, element: &El<Physical>) -> bool {
    element.kind.stacks()
        && element
            .parent_id
            .as_ref()
            .and_then(|p| eng.element(p))
            .is_some_and(|parent| parent.kind.holds_stack())
}

/// Whether `element` holds any stacked elements, such as a network with zones.
pub fn holds_stack(eng: &PEngine, element: &El<Physical>) -> bool {
    element.kind.holds_stack()
        && eng
            .elements()
            .iter()
            .any(|e| e.parent_id.as_ref() == Some(&element.id) && e.kind.stacks())
}

/// The network a zone is stacked in, which it stays in.
pub fn stack_holder_of<'a>(eng: &'a PEngine, element: &PLaid) -> Option<&'a PLaid> {
    if !element.el.kind.stacks() {
        return None;
    }
    let parent = element.el.parent_id.as_ref()?;
    eng.layout()
        .iter()
        .find(|e| e.id() == parent && holds_stack(eng, &e.el))
}

/// The stacked elements a container holds, such as a network's zones, from top to bottom.
pub fn stacked_in<'a>(eng: &'a PEngine, container: &ElementId) -> Vec<&'a PLaid> {
    let mut stack: Vec<&PLaid> = eng
        .layout()
        .iter()
        .filter(|e| e.el.parent_id.as_ref() == Some(container) && e.el.kind.stacks())
        .collect();
    stack.sort_by(|a, b| {
        a.rect
            .y
            .partial_cmp(&b.rect.y)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    stack
}

/// `position` moved so an element of `size` fits in `container` without it growing: inside
/// its padding, under its header, and above its footer. A container too small to hold it
/// leaves it where it is.
pub fn keep_inside(position: Point, size: Size, container: &PLaid) -> Point {
    let r = container.rect;
    let area = Rect::new(
        r.x + container.padding,
        r.y + container.header,
        r.width - container.padding * 2.0,
        r.height - container.header - container.padding - container.footer,
    );
    if area.width < size.width || area.height < size.height {
        position
    } else {
        clamp_into(position, size, area)
    }
}

/// Stacks the zones in `holder_id` to fill it.
pub fn fill_with_stack(
    elements: Vec<El<Physical>>,
    holder_id: &ElementId,
    measure: &dyn MeasureText,
) -> Vec<El<Physical>> {
    let Some(holder) = elements.iter().find(|e| e.id == *holder_id).cloned() else {
        return elements;
    };
    let kind = info(holder.kind);
    let (header, padding, footer) = (kind.header(), kind.padding(), kind.footer());
    let children: Vec<&El<Physical>> = elements
        .iter()
        .filter(|e| e.parent_id.as_ref() == Some(&holder.id))
        .collect();
    let mut stack: Vec<(usize, &El<Physical>)> = children
        .iter()
        .filter(|e| e.kind.stacks())
        .copied()
        .enumerate()
        .collect();
    stack.sort_by(|(ai, a), (bi, b)| {
        a.y.partial_cmp(&b.y)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(ai.cmp(bi))
    });
    let stack: Vec<El<Physical>> = stack.into_iter().map(|(_, z)| z.clone()).collect();
    if stack.is_empty() {
        return elements;
    }
    // Each as big as it counts in its container (see `Physical::fit_height`).
    let sized = |e: &El<Physical>| {
        let size = info(e.kind).size();
        let rect = Rect::new(
            e.x,
            e.y,
            e.width.unwrap_or(size.width),
            e.height.unwrap_or(size.height),
        );
        match Physical::fit_height(e, rect, measure) {
            Some(h) => Rect::new(rect.x, rect.y, rect.width, rect.height.min(h)),
            None => rect,
        }
    };
    let minimums: Vec<Size> = stack
        .iter()
        .map(|zone| {
            let zk = info(zone.kind);
            fit_container(
                &ContainerRect {
                    rect: Rect::from_parts(Point::new(zone.x, zone.y), MIN_CONTAINER_SIZE),
                    header: zk.header(),
                    padding: zk.padding(),
                    footer: zk.footer(),
                },
                &elements
                    .iter()
                    .filter(|e| e.parent_id.as_ref() == Some(&zone.id))
                    .map(sized)
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    let size = fit_container(
        &ContainerRect {
            rect: sized(&holder),
            header,
            padding,
            footer,
        },
        &children
            .iter()
            .filter(|e| !e.kind.stacks())
            .map(|e| sized(e))
            .collect::<Vec<_>>(),
    );
    let width = max_of(size.width - padding * 2.0, minimums.iter().map(|m| m.width));
    let mut heights: Vec<f64> = stack
        .iter()
        .zip(&minimums)
        .map(|(zone, min)| sized(zone).height.max(min.height))
        .collect();
    let room = size.height - header - padding - footer;
    let total: f64 = heights.iter().sum();
    if room > total
        && let Some(last) = heights.last_mut()
    {
        *last += room - total;
    }
    let mut placed: HashMap<ElementId, Rect> = HashMap::new();
    let mut y = holder.y + header;
    for (zone, height) in stack.iter().zip(&heights) {
        placed.insert(
            zone.id.clone(),
            Rect::new(holder.x + padding, y, width, *height),
        );
        y += height;
    }
    let mut shifts: HashMap<ElementId, Point> = HashMap::new();
    for zone in &stack {
        let r = placed[&zone.id];
        if r.x != zone.x || r.y != zone.y {
            for id in descendant_ids(&elements, &zone.id) {
                shifts.insert(id, Point::new(r.x - zone.x, r.y - zone.y));
            }
        }
    }
    elements
        .into_iter()
        .map(|mut e| {
            if let Some(r) = placed.get(&e.id) {
                e.x = r.x;
                e.y = r.y;
                e.width = Some(r.width);
                e.height = Some(r.height);
            } else if let Some(s) = shifts.get(&e.id) {
                e.x += s.x;
                e.y += s.y;
            }
            e
        })
        .collect()
}

/// Moves `zone` to `index` in its network's stack, restacking the zones in their new order.
fn move_in_stack(eng: &mut PEngine, zone_id: &ElementId, holder_id: &ElementId, index: usize) {
    let (Some(zone), Some(holder)) = (eng.laid(zone_id).cloned(), eng.laid(holder_id).cloned())
    else {
        return;
    };
    let stack: Vec<PLaid> = stacked_in(eng, holder_id).into_iter().cloned().collect();
    if stack.get(index).is_some_and(|s| s.id() == zone_id) {
        return;
    }
    let mut order: Vec<PLaid> = stack
        .iter()
        .filter(|e| e.id() != zone_id)
        .cloned()
        .collect();
    order.insert(index.min(order.len()), zone.clone());
    let mut shifts: HashMap<ElementId, f64> = HashMap::new();
    let mut y = holder.rect.y + holder.header;
    for each in &order {
        if each.rect.y != y {
            shifts.insert(each.id().clone(), y - each.rect.y);
            for id in descendant_ids(eng.elements(), each.id()) {
                shifts.insert(id, y - each.rect.y);
            }
        }
        y += each.rect.height;
    }
    let elements = eng
        .elements()
        .iter()
        .cloned()
        .map(|mut e| {
            if let Some(dy) = shifts.get(&e.id) {
                e.y += dy;
            }
            e
        })
        .collect();
    eng.set_elements(elements);
    eng.announcement = format!(
        "{} moved to {} of {} in {}.",
        zone.el.label,
        index + 1,
        order.len(),
        holder.el.label
    );
}

/// An arrow key on an element already against that edge of its zone moves it across the
/// edge into whatever is there, such as the next zone, or onto the canvas.
fn step_out_of_container(eng: &mut PEngine, element: &PLaid, dir: Dir) -> bool {
    let Some(parent) = element
        .el
        .parent_id
        .as_ref()
        .and_then(|p| eng.laid(p))
        .cloned()
    else {
        return false;
    };
    let (dx, dy) = match dir {
        Dir::Left => (-1.0, 0.0),
        Dir::Right => (1.0, 0.0),
        Dir::Up => (0.0, -1.0),
        Dir::Down => (0.0, 1.0),
    };
    let r = element.rect;
    let nudged = Point::new(r.x + dx, r.y + dy);
    let fit = eng.fit_size(element);
    let kept = keep_inside(nudged, fit, &parent);
    if kept.x != r.x || kept.y != r.y {
        return false;
    }
    let p = parent.rect;
    let out = Point::new(
        if dx > 0.0 {
            p.right()
        } else if dx < 0.0 {
            p.x - r.width
        } else {
            r.x
        },
        if dy > 0.0 {
            p.bottom()
        } else if dy < 0.0 {
            p.y - r.height
        } else {
            r.y
        },
    );
    let middle = Rect::from_parts(out, r.size()).center();
    let inside = descendant_ids(eng.elements(), element.id());
    let next = eng
        .containers_for(
            hiero_core::engine::Child::Element(&element.el),
            eng.layout(),
        )
        .into_iter()
        .rev()
        .find(|c| {
            c.id() != element.id() && !inside.contains(c.id()) && c.rect.contains_point(middle)
        })
        .cloned();
    let snapped = snap_to_grid_by(out, hiero_core::geometry::MOVE_STEP);
    let placement = Placement {
        position: next
            .as_ref()
            .map_or(snapped, |n| keep_inside(snapped, fit, n)),
        parent_id: next.map(|n| n.id().clone()),
    };
    eng.commit_move(element.id(), placement);
    true
}

/// The first network with zones, which a new one copies.
pub fn stack_template(eng: &PEngine, kind: PhysicalKind) -> Option<PLaid> {
    eng.layout()
        .iter()
        .find(|e| e.el.kind == kind && !stacked_in(eng, e.id()).is_empty())
        .cloned()
}

/// The zones a new network at `rect` starts with: copies of the first network's, or the
/// usual ones, stacked from the top.
pub fn starting_stack(
    eng: &PEngine,
    kind: PhysicalKind,
    rect: Rect,
) -> Vec<(PhysicalKind, String, Rect)> {
    if let Some(template) = stack_template(eng, kind) {
        return stacked_in(eng, template.id())
            .into_iter()
            .map(|child| {
                (
                    child.el.kind,
                    child.el.label.clone(),
                    Rect::new(
                        child.rect.x - template.rect.x + rect.x,
                        child.rect.y - template.rect.y + rect.y,
                        child.rect.width,
                        child.rect.height,
                    ),
                )
            })
            .collect();
    }
    if !kind.holds_stack() {
        return Vec::new();
    }
    let k = info(kind);
    let container = ContainerRect {
        rect,
        header: k.header(),
        padding: k.padding(),
        footer: 0.0,
    };
    let height = info(PhysicalKind::Zone).size().height;
    let mut placed: Vec<Rect> = Vec::new();
    DEFAULT_NETWORK_ZONES
        .iter()
        .map(|label| {
            let child = stacked_placement(&container, &placed, height);
            placed.push(child);
            (PhysicalKind::Zone, (*label).to_owned(), child)
        })
        .collect()
}

/// The elements, with each stacked element outside any container that sits above `rect`, such
/// as the End User zone, widened to span it as well.
pub fn span_across(eng: &PEngine, rect: Rect) -> Vec<El<Physical>> {
    eng.elements()
        .iter()
        .cloned()
        .map(|mut element| {
            let Some(shown) = eng.laid(&element.id) else {
                return element;
            };
            if element.parent_id.is_some() || !element.kind.stacks() || shown.rect.bottom() > rect.y
            {
                return element;
            }
            let left = shown.rect.x.min(rect.x);
            let right = shown.rect.right().max(rect.right());
            if left != shown.rect.x || right != shown.rect.right() {
                element.x = left;
                element.width = Some(right - left);
            }
            element
        })
        .collect()
}

/// A zone in a network stays in it, across its width, moving only up and down. Anything
/// else moved in a zone stays within the room the zone has.
pub fn constrain_move(eng: &PEngine, element: &PLaid, placement: Placement) -> Placement {
    let Some(holder) = stack_holder_of(eng, element) else {
        let parent = placement.parent_id.as_ref().and_then(|p| eng.laid(p));
        return match parent {
            Some(parent) => Placement {
                position: keep_inside(placement.position, eng.fit_size(element), parent),
                ..placement
            },
            None => placement,
        };
    };
    let top = holder.rect.y + holder.header;
    let bottom =
        holder.rect.y + holder.rect.height - holder.padding - holder.footer - element.rect.height;
    let y = placement.position.y.max(top).min(top.max(bottom));
    Placement {
        position: Point::new(element.rect.x, y),
        parent_id: Some(holder.id().clone()),
    }
}

/// A zone dragged within its network takes the place in its stack where its middle lands.
pub fn commit_move(
    eng: &mut PEngine,
    id: &ElementId,
    placement: Placement,
    with: Option<El<Physical>>,
) {
    let zone = eng.laid(id).cloned();
    let holder = zone.as_ref().and_then(|z| stack_holder_of(eng, z)).cloned();
    match (zone, holder) {
        (Some(zone), Some(holder))
            if placement.parent_id.as_ref() == Some(holder.id()) && with.is_none() =>
        {
            let middle = placement.position.y + zone.rect.height / 2.0;
            let index = stacked_in(eng, holder.id())
                .into_iter()
                .filter(|other| other.id() != id && other.rect.y + other.rect.height / 2.0 < middle)
                .count();
            move_in_stack(eng, id, holder.id(), index);
        }
        _ => eng.base_commit_move(id, placement, with),
    }
}

/// Up and down swap a zone in a network with its neighbour; left and right leave it. An
/// element at a zone's edge steps across it. Groups move as usual.
pub fn element_key(eng: &mut PEngine, id: &ElementId, dir: Dir) -> bool {
    if eng.in_group(id) {
        return false;
    }
    let Some(zone) = eng.laid(id).cloned() else {
        return false;
    };
    let Some(holder) = stack_holder_of(eng, &zone).cloned() else {
        return step_out_of_container(eng, &zone, dir);
    };
    let stack = stacked_in(eng, holder.id());
    let Some(position) = stack.iter().position(|e| e.id() == id) else {
        return true;
    };
    let step = match dir {
        Dir::Up => -1,
        Dir::Down => 1,
        Dir::Left | Dir::Right => 0,
    };
    let index = position as i64 + step;
    if step != 0 && index >= 0 && (index as usize) < stack.len() {
        move_in_stack(eng, id, holder.id(), index as usize);
    }
    true
}

/// Removing the last zone in a network removes the network too.
pub fn remove(eng: &mut PEngine, id: &ElementId) {
    let Some(element) = eng.laid(id).cloned() else {
        return;
    };
    let holder = stack_holder_of(eng, &element).cloned();
    let last = holder
        .as_ref()
        .is_some_and(|h| stacked_in(eng, h.id()).len() == 1);
    eng.base_remove(id);
    if let (Some(holder), true) = (holder, last) {
        let elements = eng
            .elements()
            .iter()
            .filter(|o| o.id != *holder.id())
            .cloned()
            .map(|o| {
                if o.parent_id.as_ref() == Some(holder.id()) {
                    o.with_parent(None)
                } else {
                    o
                }
            })
            .collect();
        eng.set_elements(elements);
        eng.remove_connections_of(holder.id());
        eng.announcement = format!(
            "{} and its network {} removed.",
            element.el.label, holder.el.label
        );
    }
}

/// A network goes to the right of the last one, level with the first; the first one goes
/// under anything stacked across the top, such as the End User zone.
pub fn preferred_position(eng: &PEngine, kind: &'static KindInfo<PhysicalKind>) -> Option<Point> {
    if let Some(template) = stack_template(eng, kind.kind) {
        let right = eng
            .layout()
            .iter()
            .filter(|e| e.el.kind == kind.kind)
            .map(|e| e.rect.right())
            .fold(f64::NEG_INFINITY, f64::max);
        return Some(Point::new(right + GRID * 2.0, template.rect.y));
    }
    if !kind.kind.holds_stack() {
        return None;
    }
    let across: Vec<&PLaid> = eng
        .layout()
        .iter()
        .filter(|e| e.el.parent_id.is_none() && e.el.kind.stacks())
        .collect();
    if across.is_empty() {
        return None;
    }
    Some(Point::new(
        min_of(f64::INFINITY, across.iter().map(|e| e.rect.x)),
        max_of(f64::NEG_INFINITY, across.iter().map(|e| e.rect.bottom())) + GRID * 2.0,
    ))
}
