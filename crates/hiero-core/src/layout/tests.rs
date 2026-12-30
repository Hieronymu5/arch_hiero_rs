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
        distribute(&[200.0, 200.0, 200.0], &[80.0, 80.0, 80.0], 900.0, GRID),
        vec![300.0, 300.0, 300.0]
    );
    // The minimum of the first is taken from the last.
    assert_eq!(
        distribute(&[20.0, 380.0], &[100.0, 100.0], 400.0, GRID),
        vec![100.0, 300.0]
    );
    // Rounded to half the grid.
    assert_eq!(
        distribute(&[200.0, 200.0], &[80.0, 80.0], 430.0, 10.0),
        vec![220.0, 210.0]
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
