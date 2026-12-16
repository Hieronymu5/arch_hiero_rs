//! Placement and sizing rules shared by every diagram type. A port of the prototype's
//! `utils/diagram-layout.ts`.

use crate::geometry::{
    CANVAS_MARGIN, GRID, MIN_CANVAS, Point, Rect, Size, max_of, min_of, snap, snap_by,
};
use crate::name_size::on_grid_by;

/// `value` with a negative zero made positive, so it's written as `0`.
fn unsigned_zero(value: f64) -> f64 {
    value + 0.0
}

/// The drawing area needed to edit `rects`: their bounding box with `CANVAS_MARGIN` on all four
/// sides, out to whole grid steps, and at least `MIN_CANVAS` wide and tall. It starts at the
/// origin while what's drawn starts within the first `MIN_CANVAS` of it, so dropping a shape on
/// an empty canvas never moves it, and grows up and to the left past the origin with what's
/// moved there. With nothing drawn, it's `MIN_CANVAS` at the origin.
pub fn canvas_bounds(rects: impl IntoIterator<Item = Rect>) -> Rect {
    let mut rects = rects.into_iter().peekable();
    if rects.peek().is_none() {
        return Rect::from_parts(Point::default(), MIN_CANVAS);
    }
    let (left, top, right, bottom) = rects.fold(
        (
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ),
        |(l, t, r, b), rect| {
            (
                l.min(rect.x),
                t.min(rect.y),
                r.max(rect.right()),
                b.max(rect.bottom()),
            )
        },
    );
    let down = |value: f64| (value / GRID).floor() * GRID;
    let up = |value: f64| (value / GRID).ceil() * GRID;
    let start = |low: f64, room: f64| {
        if low < 0.0 || low >= room {
            unsigned_zero(down(low - CANVAS_MARGIN))
        } else {
            0.0
        }
    };
    let x = start(left, MIN_CANVAS.width);
    let y = start(top, MIN_CANVAS.height);
    Rect::new(
        x,
        y,
        (up(right + CANVAS_MARGIN) - x).max(MIN_CANVAS.width),
        (up(bottom + CANVAS_MARGIN) - y).max(MIN_CANVAS.height),
    )
}

/// The part of the canvas that shows a drawing covering `bounds`, as viewing shows it: the
/// drawing with a one-grid margin on all four sides, on whole grid steps, so there's no empty
/// paper to scroll to. An empty drawing shows `fallback`.
pub fn viewed_area(bounds: Rect, fallback: Rect) -> Rect {
    if bounds.width <= 0.0 && bounds.height <= 0.0 {
        return fallback;
    }
    let down = |value: f64| ((value - GRID) / GRID).floor() * GRID;
    let up = |value: f64| ((value + GRID) / GRID).ceil() * GRID;
    let left = unsigned_zero(down(bounds.x));
    let top = unsigned_zero(down(bounds.y));
    let right = up(bounds.right()).max(left);
    let bottom = up(bounds.bottom()).max(top);
    Rect::new(left, top, right - left, bottom - top)
}

/// Where elements are placed automatically when added from the palette: from near the top
/// left of what's drawn (or a grid step from the origin, with nothing drawn), at least a
/// screenful across, and as far down as needed.
pub fn placement_area(rects: &[Rect]) -> Rect {
    let across = MIN_CANVAS.width - GRID * 2.0;
    if rects.is_empty() {
        return Rect::new(GRID, GRID, across, f64::INFINITY);
    }
    let down = |value: f64| (value / GRID).floor() * GRID;
    let left = down(min_of(f64::INFINITY, rects.iter().map(|r| r.x)));
    let top = down(min_of(f64::INFINITY, rects.iter().map(|r| r.y)));
    let right = (max_of(f64::NEG_INFINITY, rects.iter().map(Rect::right)) / GRID).ceil() * GRID;
    let x = unsigned_zero(GRID.min(left));
    let y = unsigned_zero(GRID.min(top));
    Rect::new(x, y, across.max(right - x + GRID * 2.0), f64::INFINITY)
}

/// Size of a placed element when its kind doesn't set one. Both are multiples of the grid.
pub const DEFAULT_ELEMENT_SIZE: Size = Size::new(160.0, 60.0);

/// The smallest a container can be resized to when it's empty.
pub const MIN_CONTAINER_SIZE: Size = Size::new(200.0, 80.0);

/// The smallest any other resizable element can be.
pub const MIN_ELEMENT_SIZE: Size = Size::new(120.0, 60.0);

/// Height of a container's name header unless its kind sets one.
pub const CONTAINER_HEADER: f64 = 40.0;
/// The gap kept around a container's children unless its kind sets one.
pub const CONTAINER_PADDING: f64 = 20.0;

/// A container: an area, with the height of its header, the gap around its children, and the
/// space below them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContainerRect {
    pub rect: Rect,
    pub header: f64,
    pub padding: f64,
    pub footer: f64,
}

impl ContainerRect {
    /// A container with the usual header and padding and no footer.
    pub const fn plain(rect: Rect) -> Self {
        Self {
            rect,
            header: CONTAINER_HEADER,
            padding: CONTAINER_PADDING,
            footer: 0.0,
        }
    }
}

/// Rounds a position to the nearest grid point.
pub fn snap_to_grid(p: Point) -> Point {
    snap_to_grid_by(p, GRID)
}

/// `p` snapped to a grid of `step`, such as half a grid square.
pub fn snap_to_grid_by(p: Point, step: f64) -> Point {
    Point::new(
        unsigned_zero(snap_by(p.x, step)),
        unsigned_zero(snap_by(p.y, step)),
    )
}

/// The size an element can be resized to: snapped to multiples of `step` (usually a whole grid
/// square), and no smaller than `min_size` or than needed to hold its children (for a
/// container).
pub fn resize_element(
    element: &ContainerRect,
    desired: Size,
    min_size: Size,
    children: &[Rect],
    step: f64,
) -> Size {
    let min = fit_container(
        &ContainerRect {
            rect: element.rect.with_size(min_size),
            ..*element
        },
        children,
    );
    Size::new(
        snap_by(desired.width, step).max(on_grid_by(min.width, step)),
        snap_by(desired.height, step).max(on_grid_by(min.height, step)),
    )
}

/// Where an element goes when it's resized by moving its top-left corner to `desired`: its
/// bottom-right corner stays put. Its width and height change in multiples of `step` (usually a
/// whole grid square, so they stay whole even for an element at a half-grid position), and, when
/// there are `bounds` (such as the content area of the element's container), the corner stays
/// inside them. It can't come so
/// close to the bottom-right corner that the element is smaller than `min_size`, and a
/// container's corner stays clear of its children.
pub fn resize_from_top_left(
    element: &ContainerRect,
    desired: Point,
    min_size: Size,
    children: &[Rect],
    bounds: Option<Rect>,
    step: f64,
) -> Rect {
    let r = element.rect;
    let right = r.right();
    let bottom = r.bottom();
    let max_x = min_of(
        right - min_size.width,
        children.iter().map(|c| c.x - element.padding),
    );
    let max_x = right - on_grid_by(right - max_x, step);
    let max_y = min_of(
        bottom - min_size.height,
        children.iter().map(|c| c.y - element.header),
    );
    let max_y = bottom - on_grid_by(bottom - max_y, step);
    // The furthest whole steps from the far edges that stay inside the bounds.
    let (low_x, low_y) = bounds.map_or((f64::NEG_INFINITY, f64::NEG_INFINITY), |b| {
        (
            right - ((right - b.x) / step).floor() * step,
            bottom - ((bottom - b.y) / step).floor() * step,
        )
    });
    let snap_from = |origin: f64, value: f64| origin + snap_by(value - origin, step);
    let x = unsigned_zero(snap_from(r.x, desired.x).max(low_x).min(max_x));
    let y = unsigned_zero(snap_from(r.y, desired.y).max(low_y).min(max_y));
    Rect::new(x, y, right - x, bottom - y)
}

/// Moves an element of `size` the least distance needed to sit fully inside `area`.
pub fn clamp_into(p: Point, size: Size, area: Rect) -> Point {
    Point::new(
        p.x.max(area.x).min(area.x + area.width - size.width),
        p.y.max(area.y).min(area.y + area.height - size.height),
    )
}

/// The part of a container where children sit: everything below its name header.
pub fn content_area(container: &ContainerRect) -> Rect {
    let r = container.rect;
    Rect::new(
        r.x,
        r.y + container.header,
        r.width,
        r.height - container.header,
    )
}

/// Where new children are placed automatically: inside the container's padding, under its
/// header, and as far down as needed, so the container can grow downwards.
pub fn child_placement_area(container: &ContainerRect) -> Rect {
    let r = container.rect;
    Rect::new(
        r.x + container.padding,
        r.y + container.header,
        r.width - container.padding * 2.0,
        f64::INFINITY,
    )
}

/// A container's size: at least its own, and big enough to hold its children plus padding,
/// and its footer below them.
pub fn fit_container(container: &ContainerRect, children: &[Rect]) -> Size {
    let r = container.rect;
    let below = container.padding + container.footer;
    Size::new(
        max_of(
            r.width,
            children
                .iter()
                .map(|c| c.x + c.width - r.x + container.padding),
        ),
        max_of(
            r.height,
            children.iter().map(|c| c.y + c.height - r.y + below),
        ),
    )
}

/// Where an element of a kind that stacks, such as a zone, goes in `container`: under the
/// lowest of `siblings`, or at the top of its content, spanning the width inside its padding.
pub fn stacked_placement(container: &ContainerRect, siblings: &[Rect], height: f64) -> Rect {
    let r = container.rect;
    let y = max_of(r.y + container.header, siblings.iter().map(Rect::bottom));
    Rect::new(
        r.x + container.padding,
        y,
        r.width - container.padding * 2.0,
        height,
    )
}

/// The first position, scanning `area` row by row from its top left, where an element of
/// `size` doesn't overlap any `occupied` area and keeps a one-grid gap from it. Falls back to
/// the area's top-left corner when it's full.
pub fn find_free_position(occupied: &[Rect], size: Size, area: Rect) -> Point {
    if size.width > area.width || size.height > area.height {
        return area.position();
    }
    let padded: Vec<Rect> = occupied
        .iter()
        .map(|r| {
            Rect::new(
                r.x - GRID,
                r.y - GRID,
                r.width + GRID * 2.0,
                r.height + GRID * 2.0,
            )
        })
        .collect();
    let mut y = area.y;
    while y + size.height <= area.y + area.height {
        let mut x = area.x;
        while x + size.width <= area.x + area.width {
            let candidate = Rect::new(x, y, size.width, size.height);
            if !padded.iter().any(|other| candidate.overlaps(other)) {
                return Point::new(x, y);
            }
            x += GRID;
        }
        y += GRID;
    }
    area.position()
}

/// Shares `total` among items of the given `sizes` in proportion. Where each meets the next is
/// rounded to the grid. Each stays no smaller than its minimum, with the last ones giving up
/// what that takes.
pub fn distribute(sizes: &[f64], minimums: &[f64], total: f64) -> Vec<f64> {
    let sum: f64 = sizes.iter().sum();
    let mut before = 0.0;
    let mut start = 0.0;
    let mut shared: Vec<f64> = sizes
        .iter()
        .enumerate()
        .map(|(i, size)| {
            before += size;
            let end = if i == sizes.len() - 1 {
                total
            } else {
                snap(before * total / sum)
            };
            let share = minimums[i].max(end - start);
            start = end;
            share
        })
        .collect();
    let mut excess = shared.iter().sum::<f64>() - total;
    for i in (0..shared.len()).rev() {
        if excess <= 0.0 {
            break;
        }
        let change = excess.min(shared[i] - minimums[i]);
        shared[i] -= change;
        excess -= change;
    }
    shared
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn viewing_shows_the_drawing_with_a_margin_on_the_grid() {
        let fallback = Rect::from_parts(Point::default(), MIN_CANVAS);
        assert_eq!(
            viewed_area(Rect::new(205.0, 100.0, 300.0, 150.0), fallback),
            Rect::new(180.0, 80.0, 360.0, 200.0)
        );
        // Past the origin too.
        assert_eq!(
            viewed_area(Rect::new(-205.0, 5.0, 100.0, 50.0), fallback),
            Rect::new(-240.0, -20.0, 160.0, 100.0)
        );
        assert_eq!(viewed_area(Rect::default(), fallback), fallback);
    }

    #[test]
    fn snapping_rounds_to_the_grid_anywhere() {
        assert_eq!(snap_to_grid(Point::new(31.0, 49.0)), Point::new(40.0, 40.0));
        assert_eq!(
            snap_to_grid(Point::new(-31.0, 3009.0)),
            Point::new(-40.0, 3000.0)
        );
        // Never a negative zero, which a file would show as -0.
        assert!(snap_to_grid(Point::new(-4.0, -4.0)).x.is_sign_positive());
    }

    #[test]
    fn the_canvas_grows_round_what_is_drawn() {
        let empty = Rect::from_parts(Point::default(), MIN_CANVAS);
        assert_eq!(canvas_bounds([]), empty);
        // Something near the origin keeps it there, at its smallest.
        assert_eq!(
            canvas_bounds([Rect::new(100.0, 100.0, 200.0, 100.0)]),
            empty
        );
        // Past its right, it grows with a margin.
        assert_eq!(
            canvas_bounds([Rect::new(1500.0, 100.0, 210.0, 100.0)]),
            Rect::new(0.0, 0.0, 1840.0, 1000.0)
        );
        // Moved up and left past the origin, it grows that way.
        assert_eq!(
            canvas_bounds([Rect::new(-50.0, -10.0, 100.0, 100.0)]),
            Rect::new(-180.0, -140.0, 1600.0, 1000.0)
        );
        // Everything far from the origin: it starts near what's drawn.
        assert_eq!(
            canvas_bounds([Rect::new(3000.0, 2000.0, 100.0, 100.0)]),
            Rect::new(2880.0, 1880.0, 1600.0, 1000.0)
        );
    }

    #[test]
    fn new_elements_go_near_the_top_left_of_what_is_drawn() {
        assert_eq!(
            placement_area(&[]),
            Rect::new(20.0, 20.0, 1560.0, f64::INFINITY)
        );
        let area = placement_area(&[Rect::new(-200.0, 40.0, 2000.0, 100.0)]);
        assert_eq!((area.x, area.y, area.width), (-200.0, 20.0, 2040.0));
    }

    #[test]
    fn find_free_position_keeps_a_grid_gap() {
        let occupied = [Rect::new(20.0, 20.0, 160.0, 60.0)];
        let p = find_free_position(&occupied, Size::new(160.0, 60.0), placement_area(&occupied));
        assert_eq!(p, Point::new(200.0, 20.0));
    }

    #[test]
    fn find_free_position_falls_back_to_the_corner() {
        let area = Rect::new(0.0, 0.0, 100.0, 100.0);
        let occupied = [Rect::new(0.0, 0.0, 100.0, 100.0)];
        assert_eq!(
            find_free_position(&occupied, Size::new(50.0, 50.0), area),
            Point::new(0.0, 0.0)
        );
    }

    #[test]
    fn fit_container_grows_around_children() {
        let container = ContainerRect::plain(Rect::new(0.0, 0.0, 200.0, 100.0));
        let size = fit_container(&container, &[Rect::new(100.0, 60.0, 200.0, 100.0)]);
        assert_eq!(size, Size::new(320.0, 180.0));
    }

    #[test]
    fn distribute_shares_in_proportion() {
        assert_eq!(
            distribute(&[200.0, 200.0, 200.0], &[80.0, 80.0, 80.0], 900.0),
            vec![300.0, 300.0, 300.0]
        );
        // The minimum of the first is taken from the last.
        assert_eq!(
            distribute(&[20.0, 380.0], &[100.0, 100.0], 400.0),
            vec![100.0, 300.0]
        );
    }

    #[test]
    fn resize_from_top_left_keeps_bottom_right() {
        let element = ContainerRect::plain(Rect::new(100.0, 100.0, 300.0, 200.0));
        let r = resize_from_top_left(
            &element,
            Point::new(60.0, 61.0),
            MIN_CONTAINER_SIZE,
            &[],
            None,
            GRID,
        );
        assert_eq!(r, Rect::new(60.0, 60.0, 340.0, 240.0));
        // With no container to stay in, it can go past the origin.
        let r = resize_from_top_left(
            &element,
            Point::new(-60.0, -40.0),
            MIN_CONTAINER_SIZE,
            &[],
            None,
            GRID,
        );
        assert_eq!(r, Rect::new(-60.0, -40.0, 460.0, 340.0));
    }

    #[test]
    fn resizing_from_a_half_grid_position_keeps_whole_grid_sizes() {
        let half = ContainerRect::plain(Rect::new(90.0, 90.0, 160.0, 80.0));
        // Grown left and up by a grid step, it stays on its half steps.
        let r = resize_from_top_left(
            &half,
            Point::new(70.0, 70.0),
            MIN_ELEMENT_SIZE,
            &[],
            None,
            GRID,
        );
        assert_eq!(r, Rect::new(70.0, 70.0, 180.0, 100.0));
        // Kept inside a lane on whole steps, it stops a whole number of steps from its far edges.
        let lane = Rect::new(40.0, 80.0, 400.0, 200.0);
        let r = resize_from_top_left(
            &half,
            Point::new(20.0, 40.0),
            MIN_ELEMENT_SIZE,
            &[],
            Some(lane),
            GRID,
        );
        assert_eq!(r, Rect::new(50.0, 90.0, 200.0, 80.0));
        // Its smallest is rounded up to whole steps too.
        let s = resize_element(
            &half,
            Size::new(10.0, 10.0),
            Size::new(110.0, 50.0),
            &[],
            GRID,
        );
        assert_eq!(s, Size::new(120.0, 60.0));
    }

    #[test]
    fn resize_element_respects_minimum_and_children() {
        let element = ContainerRect::plain(Rect::new(0.0, 0.0, 300.0, 200.0));
        let s = resize_element(
            &element,
            Size::new(10.0, 10.0),
            MIN_CONTAINER_SIZE,
            &[Rect::new(20.0, 40.0, 240.0, 60.0)],
            GRID,
        );
        assert_eq!(s, Size::new(280.0, 120.0));
    }

    #[test]
    fn resizing_in_half_steps() {
        let half = ContainerRect::plain(Rect::new(90.0, 90.0, 300.0, 200.0));
        // From the bottom right, sizes snap to 10 px, and the smallest is rounded up to it.
        let s = resize_element(
            &half,
            Size::new(334.0, 216.0),
            MIN_CONTAINER_SIZE,
            &[],
            GRID / 2.0,
        );
        assert_eq!(s, Size::new(330.0, 220.0));
        let s = resize_element(
            &half,
            Size::new(10.0, 10.0),
            Size::new(115.0, 55.0),
            &[],
            GRID / 2.0,
        );
        assert_eq!(s, Size::new(120.0, 60.0));
        // From the top left, it moves by half steps, its bottom right staying put.
        let r = resize_from_top_left(
            &half,
            Point::new(80.0, 80.0),
            MIN_CONTAINER_SIZE,
            &[],
            None,
            GRID / 2.0,
        );
        assert_eq!(r, Rect::new(80.0, 80.0, 310.0, 210.0));
        // Kept inside its container, it stops a whole number of half steps from its far edges.
        let r = resize_from_top_left(
            &half,
            Point::new(0.0, 0.0),
            MIN_CONTAINER_SIZE,
            &[],
            Some(Rect::new(35.0, 45.0, 500.0, 400.0)),
            GRID / 2.0,
        );
        assert_eq!(r, Rect::new(40.0, 50.0, 350.0, 240.0));
    }

    #[test]
    fn stacked_placement_goes_under_siblings() {
        let container = ContainerRect {
            rect: Rect::new(40.0, 40.0, 600.0, 240.0),
            header: 40.0,
            padding: 0.0,
            footer: 0.0,
        };
        let r = stacked_placement(&container, &[Rect::new(40.0, 80.0, 600.0, 200.0)], 200.0);
        assert_eq!(r, Rect::new(40.0, 280.0, 600.0, 200.0));
    }
}
