use super::*;

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

const SOURCE: Rect = Rect::new(80.0, 70.0, 120.0, 60.0);
const TARGET: Rect = Rect::new(400.0, 170.0, 120.0, 60.0);

#[test]
fn an_anchor_names_a_point_along_a_side() {
    let at = |side, offset| anchor_point_on_rect(SOURCE, ConnectionAnchor { side, offset }).0;
    assert_eq!(at(Side::Top, 0.25), Point::new(110.0, 70.0));
    assert_eq!(at(Side::Bottom, 1.0), Point::new(200.0, 130.0));
    assert_eq!(at(Side::Left, 0.5), Point::new(80.0, 100.0));
    assert_eq!(
        at(Side::Right, 2.0),
        Point::new(200.0, 130.0),
        "kept on the side"
    );
}

#[test]
fn a_dragged_end_snaps_along_the_nearest_side() {
    let snap = |x, y| snap_anchor_on_rect(SOURCE, Point::new(x, y), BEND_SNAP);
    // Near the middle of the top, it's on the middle.
    assert_eq!(
        snap(144.0, 60.0),
        ConnectionAnchor {
            side: Side::Top,
            offset: 0.5
        }
    );
    // Elsewhere, on the half grid along the side: 33 px along the right side is 30.
    assert_eq!(
        snap(230.0, 103.0),
        ConnectionAnchor {
            side: Side::Right,
            offset: 0.5
        }
    );
    assert_eq!(
        snap(195.0, 140.0),
        ConnectionAnchor {
            side: Side::Bottom,
            offset: 0.917
        }
    );
    // Clear of the corners: 8 px from them, then on the half grid.
    assert_eq!(
        snap(70.0, 75.0),
        ConnectionAnchor {
            side: Side::Left,
            offset: 0.167
        }
    );
    assert_eq!(
        snap_anchor_on_rect(SOURCE, Point::new(70.0, 75.0), 0.0),
        ConnectionAnchor {
            side: Side::Left,
            offset: 0.133
        }
    );
    assert!(is_near_rect_perimeter(
        SOURCE,
        Point::new(56.0, 70.0),
        ANCHOR_MARGIN
    ));
    assert!(!is_near_rect_perimeter(
        SOURCE,
        Point::new(55.0, 70.0),
        ANCHOR_MARGIN
    ));
}

#[test]
fn a_pinned_end_is_where_it_was_put_and_the_other_aims_at_it() {
    let base = BaseRoute {
        from: Point::new(200.0, 100.0),
        from_side: Side::Right,
        to: Point::new(400.0, 200.0),
        to_side: Side::Left,
        context: Some(AnchorContext::new(SOURCE, TARGET).pinned(&ArrowRoute {
            target_anchor: Some(ConnectionAnchor {
                side: Side::Top,
                offset: 0.5,
            }),
            ..ArrowRoute::default()
        })),
    };
    let straight = base.geometry(Routing::Straight, &[]);
    assert!(!straight.is_plain(), "drawn from its geometry");
    assert_eq!(straight.to, Point::new(460.0, 170.0));
    assert_eq!(straight.to_side, Side::Top);
    // The start leaves the source on the line from its centre to the pinned end.
    assert_eq!(straight.from_side, Side::Right);
    assert_eq!(straight.from.x, 200.0);
    assert!(straight.from.y > 100.0 && straight.from.y < 130.0);
    // An elbowed line runs into the top, keeping its start as routed.
    let elbow = base.geometry(Routing::Elbow, &[]);
    assert_eq!(elbow.from, Point::new(200.0, 100.0));
    assert_eq!(elbow.to, Point::new(460.0, 170.0));
    assert_eq!(elbow.to_side, Side::Top);
    // With corners, too.
    let bent = base.geometry(Routing::Straight, &[Point::new(300.0, 40.0)]);
    assert_eq!(bent.to, Point::new(460.0, 170.0));
    // Unpinned, it's a plain line.
    let plain = BaseRoute {
        context: Some(AnchorContext::new(SOURCE, TARGET)),
        ..base
    };
    assert!(plain.geometry(Routing::Straight, &[]).is_plain());
}

#[test]
fn anchors_are_kept_in_files_by_side_and_offset() {
    let anchor = ConnectionAnchor {
        side: Side::Bottom,
        offset: 0.25,
    };
    let json = serde_json::to_value(anchor).unwrap();
    assert_eq!(json, serde_json::json!({"side": "bottom", "offset": 0.25}));
    assert_eq!(
        serde_json::from_value::<ConnectionAnchor>(json).unwrap(),
        anchor
    );
}

fn ctx() -> AnchorContext {
    AnchorContext::new(SOURCE, TARGET)
}

fn geom(routing: Routing, vertices: &[Point], ctx: Option<&AnchorContext>) -> ArrowGeometry {
    build_arrow_geometry(
        p(200.0, 100.0),
        Side::Right,
        p(400.0, 200.0),
        Side::Left,
        routing,
        vertices,
        ctx,
    )
}

fn base(ctx: AnchorContext) -> BaseRoute {
    BaseRoute {
        from: p(200.0, 100.0),
        from_side: Side::Right,
        to: p(400.0, 200.0),
        to_side: Side::Left,
        context: Some(ctx),
    }
}

#[test]
fn a_straight_arrow_with_no_corners_is_one_line() {
    let g = geom(Routing::Straight, &[], None);
    assert_eq!(g.path, "M200 100 L400 200");
    assert_eq!(g.polyline, [p(200.0, 100.0), p(400.0, 200.0)]);
    assert!(g.vertices.is_empty());
    assert_eq!(g.midpoint, p(300.0, 150.0));
    assert!(g.is_plain());
}

#[test]
fn a_straight_arrow_with_corners_meets_each_element_facing_its_nearest_corner() {
    let (v1, v2) = (p(140.0, 240.0), p(460.0, 290.0));
    let g = geom(Routing::Straight, &[v1, v2], Some(&ctx()));
    assert_eq!(g.from_side, Side::Bottom);
    assert_eq!(g.from, p(140.0, 130.0));
    assert_eq!(g.to_side, Side::Bottom);
    assert_eq!(g.to, p(460.0, 230.0));
    assert_eq!(g.polyline, [p(140.0, 130.0), v1, v2, p(460.0, 230.0)]);
    assert_eq!(g.path, "M140 130 L140 240 L460 290 L460 230");
    assert_eq!(g.export_waypoints(), [v1, v2]);
}

#[test]
fn the_ends_follow_the_shape_of_what_they_meet() {
    let diamond = Rect::new(100.0, 100.0, 120.0, 80.0);
    let boxed = Rect::new(360.0, 110.0, 120.0, 60.0);
    let ctx = AnchorContext::new(diamond, boxed).resolving(move |end, side, point| {
        if end != End::From {
            return point;
        }
        match side {
            Side::Top => p(diamond.center().x, diamond.y),
            Side::Right => p(diamond.right(), diamond.center().y),
            Side::Bottom => p(diamond.center().x, diamond.bottom()),
            Side::Left => p(diamond.x, diamond.center().y),
        }
    });
    let g = build_arrow_geometry(
        p(220.0, 140.0),
        Side::Right,
        p(360.0, 140.0),
        Side::Left,
        Routing::Curved,
        &[p(160.0, 260.0)],
        Some(&ctx),
    );
    assert_eq!(g.from_side, Side::Bottom);
    assert_eq!(g.from, p(160.0, 180.0));
}

#[test]
fn an_elbowed_arrow_with_no_corners_bends_half_way() {
    let g = geom(Routing::Elbow, &[], Some(&ctx()));
    assert_eq!(g.elbow_bends, [p(300.0, 100.0), p(300.0, 200.0)]);
    assert!(g.path.contains("Q300 100"));
    assert!(g.path.contains("Q300 200"));
}

#[test]
fn an_elbowed_arrow_turns_once_at_one_corner() {
    let corner = p(460.0, 100.0);
    let g = geom(Routing::Elbow, &[corner], Some(&ctx()));
    assert_eq!(g.from, p(200.0, 100.0));
    assert_eq!(g.to, p(460.0, 170.0));
    assert_eq!(g.elbow_bends, [corner]);
    assert!(g.path.contains("Q460 100"));
}

#[test]
fn an_elbowed_arrow_runs_only_across_and_down_through_its_corners() {
    let (v1, v2) = (p(280.0, 40.0), p(520.0, 40.0));
    let g = geom(Routing::Elbow, &[v1, v2], Some(&ctx()));
    for w in g.polyline.windows(2) {
        assert!(same_x(w[0], w[1]) || same_y(w[0], w[1]), "{w:?}");
    }
    assert_eq!(g.vertices, [v1, v2]);
}

#[test]
fn a_curved_arrow_passes_through_each_corner() {
    let (v1, v2) = (p(260.0, 40.0), p(350.0, 260.0));
    let g = geom(Routing::Curved, &[v1, v2], Some(&ctx()));
    assert_eq!(g.path.matches('C').count(), 3);
    assert!(g.polyline.iter().any(|q| q.distance(v1) < 0.5));
    assert!(g.polyline.iter().any(|q| q.distance(v2) < 0.5));
    assert_eq!(g.export_waypoints(), [v1, v2]);
}

#[test]
fn a_curved_arrow_between_level_ends_is_straight() {
    let g = build_arrow_geometry(
        p(200.0, 100.0),
        Side::Right,
        p(400.0, 100.0),
        Side::Left,
        Routing::Curved,
        &[],
        None,
    );
    assert_eq!(g.path, "M200 100 L400 100");
}

#[test]
fn a_corner_added_goes_between_those_either_side_of_where_it_was_pressed() {
    let g = geom(Routing::Straight, &[p(250.0, 100.0), p(350.0, 200.0)], None);
    assert_eq!(vertex_insert_index(&g, p(225.0, 102.0)), 0);
    assert_eq!(vertex_insert_index(&g, p(300.0, 150.0)), 1);
    assert_eq!(vertex_insert_index(&g, p(380.0, 202.0)), 2);
}

#[test]
fn corners_are_added_moved_snapped_and_taken_away() {
    assert_eq!(snap_vertex(p(104.0, 196.0), BEND_SNAP), p(100.0, 200.0));
    let added = with_inserted_vertex(&[], 0, p(100.0, 100.0));
    assert_eq!(added, [p(100.0, 100.0)]);
    let second = with_inserted_vertex(&added, 1, p(200.0, 100.0));
    assert_eq!(second, [p(100.0, 100.0), p(200.0, 100.0)]);
    let moved = with_moved_vertex(&second, 0, p(120.0, 140.0));
    assert_eq!(moved[0], p(120.0, 140.0));
    let after_one = without_vertex(&moved, 0);
    assert_eq!(after_one, [p(200.0, 100.0)]);
    assert!(without_vertex(&after_one, 0).is_empty());
}

#[test]
fn a_corner_dropped_on_another_is_taken_away() {
    let stacked = [p(100.0, 100.0), p(200.0, 100.0), p(200.0, 100.0)];
    assert_eq!(
        drop_overlapping_vertex(&stacked, 2),
        (vec![p(100.0, 100.0), p(200.0, 100.0)], true)
    );
    assert_eq!(
        drop_overlapping_vertex(&[p(202.0, 98.0), p(200.0, 100.0)], 1),
        (vec![p(202.0, 98.0)], true)
    );
    assert_eq!(
        drop_overlapping_vertex(&[p(200.0, 100.0), p(210.0, 100.0)], 1),
        (vec![p(200.0, 100.0), p(210.0, 100.0)], false)
    );
}

#[test]
fn an_elbowed_arrows_corners_stay_on_its_line() {
    let base = base(ctx());
    // Pulled into the source, it goes back onto the line.
    let inside = constrain_elbow_vertex(
        &base,
        &[p(300.0, 150.0)],
        0,
        false,
        p(140.0, 100.0),
        BEND_SNAP,
    );
    assert_eq!(inside, p(200.0, 100.0));

    // Pulled past where the line doubles back, it stays on the line.
    let spike = constrain_elbow_vertex(
        &base,
        &[p(280.0, 40.0), p(460.0, 40.0)],
        1,
        false,
        p(540.0, 40.0),
        BEND_SNAP,
    );
    let g = base.geometry(Routing::Elbow, &[p(280.0, 40.0), spike]);
    assert!(
        corners_of(&g).iter().any(|q| q.distance(spike) < 1.0)
            || g.polyline.iter().any(|q| q.distance(spike) < 1.0)
    );

    // Above two boxes side by side, the line goes over the top through the corner.
    let level = Rect::new(400.0, 70.0, 120.0, 60.0);
    let aligned = BaseRoute {
        from: p(200.0, 100.0),
        from_side: Side::Right,
        to: p(400.0, 100.0),
        to_side: Side::Left,
        context: Some(AnchorContext::new(SOURCE, level)),
    };
    let over = constrain_elbow_vertex(&aligned, &[], 0, true, p(300.0, 40.0), BEND_SNAP);
    assert_eq!(over, p(300.0, 40.0));
    let g = aligned.geometry(Routing::Elbow, &[over]);
    assert_eq!(g.from_side, Side::Top);
    assert_eq!(g.to_side, Side::Top);
    assert_eq!(g.elbow_bends, [p(140.0, 40.0), p(460.0, 40.0)]);
}

#[test]
fn changing_to_elbowed_drops_corners_off_its_line() {
    let base = base(ctx());
    let pruned =
        prune_invalid_elbow_vertices(&base, &[p(140.0, 100.0), p(200.0, 100.0), p(300.0, 150.0)]);
    assert_eq!(pruned, [p(300.0, 150.0)]);
    assert!(prune_invalid_elbow_vertices(&base, &[p(140.0, 100.0)]).is_empty());
    assert_eq!(
        prune_invalid_elbow_vertices(&base, &[p(460.0, 100.0)]),
        [p(460.0, 100.0)]
    );
}

#[test]
fn corners_are_rounded_by_no_more_than_half_of_either_piece() {
    let path = rounded_orthogonal_path(&[p(0.0, 0.0), p(8.0, 0.0), p(8.0, 100.0)], 6.0);
    assert_eq!(path, "M0 0 L4 0 Q8 0 8 4 L8 100");
}

#[test]
fn finds_where_a_line_with_corners_enters_a_box() {
    let entry = entry_into_polyline(
        &[p(0.0, 50.0), p(100.0, 50.0), p(100.0, 200.0)],
        Rect::new(60.0, 100.0, 80.0, 80.0),
    )
    .unwrap();
    assert_eq!(entry.side, Side::Top);
    assert_eq!(entry.point, p(100.0, 100.0));
}

#[test]
fn an_elbowed_arrows_heads_are_split_off_its_straight_ends() {
    let g = geom(Routing::Elbow, &[], Some(&ctx()));
    let pieces = g.pieces(12.0, false);
    assert_eq!(pieces.end_head, Some((p(306.0, 200.0), p(400.0, 200.0))));
    assert_eq!(pieces.start_head, None);
    assert_eq!(
        pieces.path,
        "M200 100 L294 100 Q300 100 300 106 L300 194 Q300 200 306 200"
    );
    let both = g.pieces(12.0, true);
    assert_eq!(both.start_head, Some((p(294.0, 100.0), p(200.0, 100.0))));
    assert!(both.path.starts_with("M294 100 Q300 100"));
}

#[test]
fn a_curved_arrows_head_is_split_off_its_last_curve() {
    let g = geom(Routing::Curved, &[p(260.0, 40.0)], Some(&ctx()));
    let pieces = g.pieces(12.0, true);
    let (from, tip) = pieces.end_head.unwrap();
    assert_eq!(tip, g.to);
    assert!((from.distance(tip) - 12.0).abs() < 3.0, "{from:?}");
    let (from, tip) = pieces.start_head.unwrap();
    assert_eq!(tip, g.from);
    assert!((from.distance(tip) - 12.0).abs() < 3.0, "{from:?}");
    assert_eq!(pieces.path.matches('C').count(), 2);
}

#[test]
fn routing_is_left_out_of_files_when_straight() {
    assert_eq!(serde_json::to_string(&Routing::Elbow).unwrap(), "\"elbow\"");
    assert_eq!(Routing::from_key("curved"), Some(Routing::Curved));
    assert!(Routing::default().is_straight());
}

#[test]
fn a_line_that_turns_straight_back_loses_its_hairpins() {
    let corners = [
        p(80.0, 70.0),
        p(80.0, 100.0),
        p(200.0, 100.0),
        p(200.0, 110.0),
        p(200.0, 100.0),
        p(180.0, 100.0),
    ];
    assert_eq!(
        strip_collinear(&corners),
        [p(80.0, 70.0), p(80.0, 100.0), p(180.0, 100.0)]
    );
    // However little is left of it, a line has two ends.
    assert_eq!(strip_collinear(&[p(1.0, 1.0), p(1.0, 1.0)]).len(), 2);
}

/// Two boxes near each other, the second down and to the right of the first.
fn near() -> AnchorContext {
    AnchorContext::new(
        Rect::new(20.0, 10.0, 120.0, 60.0),
        Rect::new(180.0, 70.0, 120.0, 60.0),
    )
}

fn near_geometry(vertices: &[Point], ctx: &AnchorContext) -> ArrowGeometry {
    build_arrow_geometry(
        p(80.0, 70.0),
        Side::Bottom,
        p(180.0, 100.0),
        Side::Left,
        Routing::Elbow,
        vertices,
        Some(ctx),
    )
}

#[test]
fn an_elbowed_arrow_ignores_corners_inside_its_elements() {
    let set = [p(80.0, 100.0), p(200.0, 110.0)];
    let line = near_geometry(&set, &near());
    assert_eq!(line.elbow_bends, [p(80.0, 100.0)]);
    assert_eq!(line.path, "M80 70 L80 94 Q80 100 86 100 L180 100");
    // With none outside them, it bends by itself, and keeps them for when they're clear again.
    let inside = [p(200.0, 110.0)];
    let line = near_geometry(&inside, &near());
    assert_eq!(line.path, near_geometry(&[], &near()).path);
    assert_eq!(line.vertices, inside);
}

#[test]
fn an_elbowed_arrow_enters_a_pinned_side_from_outside() {
    let route = ArrowRoute {
        source_anchor: Some(ConnectionAnchor {
            side: Side::Bottom,
            offset: 0.5,
        }),
        target_anchor: Some(ConnectionAnchor {
            side: Side::Left,
            offset: 0.5,
        }),
        ..ArrowRoute::default()
    };
    let ctx = near().pinned(&route);
    // The corner is behind the left side it ends on, so it goes round to enter it.
    let corners = corners_of(&near_geometry(&[p(200.0, 140.0)], &ctx));
    let [.., before, end] = corners[..] else {
        panic!("{corners:?}")
    };
    assert_eq!(end, p(180.0, 100.0));
    assert!(
        before.x < end.x && (before.y - end.y).abs() < 0.5,
        "{corners:?}"
    );
    // Straight behind it, it goes round the element by its nearer edge.
    let corners = corners_of(&near_geometry(&[p(340.0, 100.0)], &ctx));
    let [.., before, end] = corners[..] else {
        panic!("{corners:?}")
    };
    assert_eq!((before, end), (p(160.0, 100.0), p(180.0, 100.0)));
    assert!(
        corners.iter().any(|c| (c.y - 50.0).abs() < 0.5),
        "{corners:?}"
    );
    // And out of a start whose corner is behind it.
    let corners = corners_of(&near_geometry(&[p(80.0, -40.0)], &ctx));
    assert_eq!(corners[1], p(80.0, 90.0), "{corners:?}");
}
