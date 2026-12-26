use super::*;
use crate::auto_layout::layers::packed;

fn node(id: &str, parent: Option<&str>) -> LayoutNode {
    LayoutNode {
        id: id.into(),
        width: 200.0,
        height: 100.0,
        parent_id: parent.map(str::to_owned),
        header: 0.0,
        padding: 0.0,
        footer: 0.0,
    }
}

fn edge(s: &str, t: &str) -> LayoutEdge {
    LayoutEdge {
        source_id: s.into(),
        target_id: t.into(),
    }
}

fn options(direction: LayoutDirection) -> LayoutOptions {
    LayoutOptions {
        direction,
        rank_separation: RANK_SEPARATION,
        node_separation: NODE_SEPARATION,
        origin: ORIGIN,
    }
}

#[test]
fn arrows_run_from_rank_to_rank_down_or_across() {
    let nodes = [node("a", None), node("b", None), node("c", None)];
    let edges = [edge("a", "b"), edge("b", "c")];
    let down = layered_layout(&nodes, &edges, options(LayoutDirection::TopBottom));
    assert!(down["a"].bottom() <= down["b"].y && down["b"].bottom() <= down["c"].y);
    assert_eq!(down["a"].x, down["b"].x);
    assert_eq!((down["a"].x, down["a"].y), (ORIGIN.x, ORIGIN.y));
    let across = layered_layout(&nodes, &edges, options(LayoutDirection::LeftRight));
    assert!(across["a"].right() <= across["b"].x);
    let up = layered_layout(&nodes, &edges, options(LayoutDirection::BottomTop));
    assert!(up["c"].bottom() <= up["b"].y);
    // Everything is on the grid, and nothing overlaps.
    for r in down.values() {
        assert_eq!((r.x % GRID, r.y % GRID), (0.0, 0.0));
    }
    // Down, it's only untidy for being taller than wide; across, not at all.
    assert!((untidiness_of(&nodes, &edges, &down) - 1.7 * TALLNESS).abs() < 1e-9);
    assert_eq!(untidiness_of(&nodes, &edges, &across), 0.0);
}

#[test]
fn a_container_holds_what_is_in_it_and_loops_are_broken() {
    let mut boundary = node("b", None);
    boundary.header = 20.0;
    boundary.padding = 20.0;
    boundary.footer = 60.0;
    let nodes = [
        node("p", None),
        boundary,
        node("x", Some("b")),
        node("y", Some("b")),
    ];
    let edges = [edge("p", "x"), edge("x", "y"), edge("y", "x")];
    let placed = layered_layout(&nodes, &edges, options(LayoutDirection::TopBottom));
    let b = placed["b"];
    for id in ["x", "y"] {
        let r = placed[id];
        assert!(r.x >= b.x && r.right() <= b.right() && r.y >= b.y && r.bottom() <= b.bottom());
    }
    assert!(placed["p"].bottom() <= b.y);
    // Laid out twice, it's the same.
    assert_eq!(
        placed,
        layered_layout(&nodes, &edges, options(LayoutDirection::TopBottom))
    );
}

#[test]
fn the_tidiest_of_down_and_across_is_kept() {
    // A long chain is wider than tall laid across, so it's tidier across.
    let nodes: Vec<LayoutNode> = (0..6).map(|i| node(&i.to_string(), None)).collect();
    let edges: Vec<LayoutEdge> = (0..5)
        .map(|i| edge(&i.to_string(), &(i + 1).to_string()))
        .collect();
    let (placed, score) = tidiest_layout(
        &nodes,
        &edges,
        options(LayoutDirection::TopBottom),
        &DIRECTIONS,
    );
    assert!(placed["0"].right() <= placed["1"].x);
    assert_eq!(score, 0.0);
    assert_eq!(packed(&[(10.0, 1.0), (0.0, 1.0)], &[20.0]), [-5.0, 15.0]);
}
