//! Resizing networks and zones: how small each can be, and what else changes size or moves along.

use std::collections::HashMap;

use hiero_core::engine::{El, ResizeLimits, descendant_ids};
use hiero_core::geometry::{GRID, MOVE_STEP, Point, Rect, Size, max_of, min_of};
use hiero_core::layout::{MIN_CONTAINER_SIZE, distribute};
use hiero_core::model::ElementId;

use super::{PEngine, PLaid, holds_stack, stack_holder_of, stacked_in};
use crate::model::{Physical, PhysicalKind};

/// What `zone` holds, each as big as it counts in it (see [`Physical::fit_height`]).
fn held_by(eng: &PEngine, zone: &PLaid) -> Vec<Rect> {
    eng.layout()
        .iter()
        .filter(|c| c.el.parent_id.as_ref() == Some(zone.id()))
        .map(|c| Rect::from_parts(c.rect.position(), eng.fit_size(c)))
        .collect()
}

/// `value` rounded up to the grid.
fn on_grid(value: f64) -> f64 {
    (value / GRID).ceil() * GRID
}

/// The smallest a zone can be: room for what it holds, all together, with its header, padding,
/// and footer, wherever in it they are, as resizing moves them along to fit; and no smaller
/// than any container.
fn minimum_of(eng: &PEngine, zone: &PLaid) -> Size {
    let children = held_by(eng, zone);
    if children.is_empty() {
        return MIN_CONTAINER_SIZE;
    }
    let span_width = max_of(f64::NEG_INFINITY, children.iter().map(Rect::right))
        - min_of(f64::INFINITY, children.iter().map(|c| c.x));
    let span_height = max_of(f64::NEG_INFINITY, children.iter().map(Rect::bottom))
        - min_of(f64::INFINITY, children.iter().map(|c| c.y));
    Size::new(
        MIN_CONTAINER_SIZE
            .width
            .max(on_grid(span_width + zone.padding * 2.0)),
        MIN_CONTAINER_SIZE.height.max(on_grid(
            zone.header + span_height + zone.padding + zone.footer,
        )),
    )
}

/// How far what `zone` holds moves, all together, when it's resized to `next`: by `base`, then
/// as little more as keeps it inside `next`'s padding, header, and footer, such as when the
/// zone shrinks into room it wasn't using.
fn zone_child_shift(eng: &PEngine, zone: &PLaid, next: Rect, base: Point) -> Point {
    let children = held_by(eng, zone);
    if children.is_empty() {
        return base;
    }
    let left = min_of(f64::INFINITY, children.iter().map(|c| c.x)) + base.x;
    let right = max_of(f64::NEG_INFINITY, children.iter().map(Rect::right)) + base.x;
    let top = min_of(f64::INFINITY, children.iter().map(|c| c.y)) + base.y;
    let bottom = max_of(f64::NEG_INFINITY, children.iter().map(Rect::bottom)) + base.y;
    let allow_left = next.x + zone.padding;
    let allow_right = next.right() - zone.padding;
    let allow_top = next.y + zone.header;
    let allow_bottom = next.bottom() - zone.padding - zone.footer;
    let nudge = |low: f64, high: f64, allow_low: f64, allow_high: f64| {
        if high > allow_high {
            allow_high - high
        } else if low < allow_low {
            allow_low - low
        } else {
            0.0
        }
    };
    Point::new(
        base.x + nudge(left, right, allow_left, allow_right),
        base.y + nudge(top, bottom, allow_top, allow_bottom),
    )
}

/// The grid an element of `kind` is sized on: half a grid square for a network or a zone.
pub fn resize_step(kind: PhysicalKind) -> f64 {
    if kind.stacks() || kind.holds_stack() {
        MOVE_STEP
    } else {
        GRID
    }
}

/// Resizing a network resizes its zones too, in proportion. Resizing a zone in a network
/// resizes the network to match.
pub fn resized(
    eng: &PEngine,
    elements: Vec<El<Physical>>,
    id: &ElementId,
    rect: Rect,
) -> Vec<El<Physical>> {
    let Some(target) = eng.laid(id).cloned() else {
        return eng.base_resized(elements, id, rect);
    };
    let holder = if holds_stack(eng, &target.el) {
        Some(target.clone())
    } else {
        target
            .el
            .parent_id
            .as_ref()
            .and_then(|p| eng.laid(p))
            .filter(|p| holds_stack(eng, &p.el))
            .cloned()
    };
    let Some(holder) = holder else {
        if !target.el.kind.stacks() {
            return eng.base_resized(elements, id, rect);
        }
        // A zone on its own moves what it holds only as far as keeps it inside.
        let shift = zone_child_shift(eng, &target, rect, Point::new(0.0, 0.0));
        let inside = if shift.x != 0.0 || shift.y != 0.0 {
            descendant_ids(&elements, id)
        } else {
            std::collections::HashSet::default()
        };
        return elements
            .into_iter()
            .map(|mut e| {
                if e.id == *id {
                    e.x = rect.x;
                    e.y = rect.y;
                    e.width = Some(rect.width);
                    e.height = Some(rect.height);
                } else if inside.contains(&e.id) {
                    e.x += shift.x;
                    e.y += shift.y;
                }
                e
            })
            .collect();
    };
    let stack: Vec<PLaid> = stacked_in(eng, holder.id()).into_iter().cloned().collect();
    let room = |height: f64| height - holder.header - holder.padding - holder.footer;
    let (holder_rect, heights) = if holder.id() == target.id() {
        let heights = distribute(
            &stack.iter().map(|z| z.rect.height).collect::<Vec<_>>(),
            &stack
                .iter()
                .map(|z| minimum_of(eng, z).height)
                .collect::<Vec<_>>(),
            room(rect.height),
            MOVE_STEP,
        );
        (rect, heights)
    } else {
        let heights: Vec<f64> = stack
            .iter()
            .map(|z| {
                if z.id() == id {
                    rect.height
                } else {
                    z.rect.height
                }
            })
            .collect();
        let height: f64 = heights.iter().sum();
        (
            Rect::new(
                rect.x - holder.padding,
                holder.rect.y,
                rect.width + holder.padding * 2.0,
                height + holder.header + holder.padding + holder.footer,
            ),
            heights,
        )
    };
    // The zones stacked in it again, and what each holds moved with it, and as little more
    // as keeps it inside. A zone resized from its top-left corner keeps what it holds as far
    // from its top as it was.
    let zone_x = holder_rect.x + holder.padding;
    let zone_width = holder_rect.width - holder.padding * 2.0;
    let mut zone_rects: HashMap<ElementId, Rect> = HashMap::new();
    let mut shifts: HashMap<ElementId, Point> = HashMap::new();
    let mut y = holder_rect.y + holder.header;
    for (zone, height) in stack.iter().zip(heights) {
        let next = Rect::new(zone_x, y, zone_width, height);
        let base_dy = if holder.id() != target.id() && zone.id() == id {
            target.rect.y - rect.y
        } else {
            next.y - zone.rect.y
        };
        let shift = zone_child_shift(eng, zone, next, Point::new(0.0, base_dy));
        if shift.x != 0.0 || shift.y != 0.0 {
            for child in descendant_ids(&elements, zone.id()) {
                shifts.insert(child, shift);
            }
        }
        zone_rects.insert(zone.id().clone(), next);
        y += height;
    }
    elements
        .into_iter()
        .map(|mut e| {
            let placed = if e.id == *holder.id() {
                Some(holder_rect)
            } else {
                zone_rects.get(&e.id).copied()
            };
            if let Some(r) = placed {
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

/// A network can't shrink past what its zones need, nor past anything else it holds. A
/// zone can shrink down to room for what it holds, all together, which moves along to fit.
pub fn resize_limits(eng: &PEngine, element: &PLaid) -> ResizeLimits {
    if !holds_stack(eng, &element.el) {
        if let Some(holder) = stack_holder_of(eng, element) {
            // The network grows and shrinks round it, so its corner can go past it.
            return ResizeLimits {
                min_size: Size::new(
                    max_of(
                        MIN_CONTAINER_SIZE.width,
                        stacked_in(eng, holder.id())
                            .into_iter()
                            .map(|z| minimum_of(eng, z).width),
                    ),
                    minimum_of(eng, element).height,
                ),
                children: Vec::new(),
                unbounded: true,
            };
        }
        if element.el.kind.stacks() {
            return ResizeLimits {
                min_size: minimum_of(eng, element),
                children: Vec::new(),
                unbounded: false,
            };
        }
        return eng.base_resize_limits(element);
    }
    let minimums: Vec<Size> = stacked_in(eng, element.id())
        .into_iter()
        .map(|z| minimum_of(eng, z))
        .collect();
    ResizeLimits {
        min_size: Size::new(
            max_of(
                MIN_CONTAINER_SIZE.width,
                minimums.iter().map(|m| m.width + element.padding * 2.0),
            ),
            MIN_CONTAINER_SIZE.height.max(
                minimums.iter().map(|m| m.height).sum::<f64>()
                    + element.header
                    + element.padding
                    + element.footer,
            ),
        ),
        children: eng
            .layout()
            .iter()
            .filter(|c| c.el.parent_id.as_ref() == Some(element.id()) && !c.el.kind.stacks())
            .map(|c| c.rect)
            .collect(),
        unbounded: false,
    }
}
