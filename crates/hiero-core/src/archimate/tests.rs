use super::*;
use crate::arrow_style::{LinePreview, RelationEnd, end_nodes, end_text_at};
use crate::text::EstimateText;

#[test]
fn the_link_mark_moves_clear_of_the_corner_symbol_and_symbol_lines() {
    use crate::look::{LINK_MARK_SIZE, link_mark_corner};
    let rect = Rect::new(100.0, 50.0, 160.0, 80.0);
    // A box with no symbol keeps the usual top-right corner.
    assert_eq!(
        link_mark_at(ArchimateShape::Square, rect, false),
        link_mark_corner(rect)
    );
    // One with a symbol there has it in the bottom-right corner, a motivation box's further
    // in, clear of its cut corner.
    let boxed = link_mark_at(ArchimateShape::Square, rect, true);
    assert_eq!(boxed, Point::new(242.0, 112.0));
    let cut = link_mark_at(ArchimateShape::Chamfered, rect, true);
    assert!(cut.x < boxed.x && cut.y < boxed.y);
    assert!(cut.x + LINK_MARK_SIZE < rect.right() && cut.y + LINK_MARK_SIZE < rect.bottom());
    // Below an object's band and a node's top face, under the grouping's tab's top.
    let object = link_mark_at(ArchimateShape::Symbol(Symbol::Object), rect, false);
    assert!(object.y >= rect.y + 15f64.min(80.0 * 0.22));
    let node = link_mark_at(ArchimateShape::Symbol(Symbol::Node), rect, false);
    assert!(node.y >= rect.y + 14.0 && node.x + LINK_MARK_SIZE <= rect.right() - 14.0);
    let group = link_mark_at(ArchimateShape::Symbol(Symbol::Grouping), rect, false);
    assert!(group.y + LINK_MARK_SIZE <= rect.y + grouping_tab(160.0, 80.0).1);
    // An artifact's folded corner leaves it the bottom right.
    assert_eq!(
        link_mark_at(ArchimateShape::Symbol(Symbol::Artifact), rect, false),
        boxed
    );
}

#[test]
fn outlines_sit_inside_their_box() {
    assert_eq!(
        outline(ArchimateShape::Square, 160.0, 80.0, 2.0),
        "M1 1 H159 V79 H1 Z"
    );
    let chamfered = outline(ArchimateShape::Chamfered, 160.0, 80.0, 2.0);
    assert!(chamfered.starts_with("M9 1 H151 L159 9"), "{chamfered}");
    let rounded = outline(ArchimateShape::Rounded, 160.0, 80.0, 2.0);
    assert!(
        rounded.starts_with("M11 1 H149 A10 10 0 0 1 159 11"),
        "{rounded}"
    );
    assert_eq!(
        outline(ArchimateShape::JunctionAnd, 20.0, 20.0, 2.0),
        "M1 10 A9 9 0 1 0 19 10 A9 9 0 1 0 1 10 Z"
    );
}

const SYMBOLS: [Symbol; 22] = [
    Symbol::Grouping,
    Symbol::Oval,
    Symbol::Cloud,
    Symbol::Service,
    Symbol::Event,
    Symbol::ValueStream,
    Symbol::Process,
    Symbol::Function,
    Symbol::Role,
    Symbol::Object,
    Symbol::Product,
    Symbol::Component,
    Symbol::Node,
    Symbol::Device,
    Symbol::Facility,
    Symbol::Artifact,
    Symbol::Deliverable,
    Symbol::Actor,
    Symbol::Interface,
    Symbol::Location,
    Symbol::Collaboration,
    Symbol::SystemSoftware,
];

#[test]
fn symbols_are_drawn_inside_their_box() {
    for symbol in SYMBOLS {
        let parts = outline_parts(ArchimateShape::Symbol(symbol), 160.0, 80.0, 2.0);
        assert!(!parts.is_empty(), "{symbol:?}");
        for part in &parts {
            // Every number in the path is within the box (arc radii included), but for
            // the cloud's curves, whose control points reach a little past it.
            for v in part
                .d
                .split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
                .filter_map(|t| t.parse::<f64>().ok())
            {
                assert!((-1.0..=164.0).contains(&v), "{symbol:?}: {}", part.d);
            }
        }
    }
    // A grouping symbol is a dashed frame with a tab, filled with nothing.
    let grouping = outline_parts(ArchimateShape::Symbol(Symbol::Grouping), 280.0, 180.0, 2.0);
    assert!(
        grouping
            .iter()
            .all(|p| p.dashed && p.fill == PartFill::None)
    );
    // A location's pin has a solid dot.
    let pin = outline_parts(ArchimateShape::Symbol(Symbol::Location), 160.0, 80.0, 2.0);
    assert_eq!(pin[1].fill, PartFill::Solid);
}

#[test]
fn a_name_goes_under_a_small_symbol_and_in_a_groupings_tab() {
    let figure = |symbol: Symbol, holds: bool| ArchimateFigure {
        shape: ArchimateShape::Symbol(symbol),
        icon: None,
        letter: None,
        holds,
        app_type: "actor",
    };
    let actor = name_lines(
        figure(Symbol::Actor, false),
        160.0,
        80.0,
        "Customer",
        &EstimateText,
    );
    assert_eq!(actor.style, BELOW_NAME);
    assert!(actor.top >= symbol_height(80.0), "{actor:?}");
    let grouping = name_lines(
        figure(Symbol::Grouping, true),
        280.0,
        180.0,
        "Sales",
        &EstimateText,
    );
    let (tab, _) = grouping_tab(280.0, 180.0);
    assert_eq!(grouping.center, tab / 2.0);
    // A role's name is centred right of its round end.
    let role = name_lines(
        figure(Symbol::Role, false),
        160.0,
        80.0,
        "Clerk",
        &EstimateText,
    );
    assert!(role.center > 80.0, "{role:?}");
}

#[test]
fn a_line_preview_stops_short_of_its_ends() {
    let assignment = LinePreview::new(
        None,
        Some(RelationEnd::Dot),
        Some(RelationEnd::TriangleFilled),
    );
    assert_eq!(assignment.line(LinePreview::WIDTH), "M7 7 H33.5");
    // Shorter, the line stops sooner, and its end's shape moves in with it.
    assert_eq!(assignment.line(30.0), "M7 7 H19.5");
    let short = assignment.nodes("#000000", 1.5, 30.0);
    assert!(matches!(
        short.last(),
        Some(Node::Group { translate: Some(t), .. }) if t.x == -14.0
    ));
    assert_eq!(
        assignment.marks.iter().map(|m| m.1).collect::<Vec<_>>(),
        [true, true]
    );
    let read = LinePreview::new(Some((1.5, 2.5)), Some(RelationEnd::OpenArrow), None);
    assert_eq!(read.line(LinePreview::WIDTH), "M3 7 H42");
    assert_eq!(read.nodes("#000000", 1.5, LinePreview::WIDTH).len(), 2);
}

#[test]
fn ends_meet_an_oval_and_a_process_shaft() {
    let rect = Rect::new(0.0, 0.0, 200.0, 100.0);
    // Towards the oval's top right, on its edge rather than its box's corner.
    let on_oval = edge_point(
        ArchimateShape::Symbol(Symbol::Oval),
        rect,
        Side::Right,
        Point::new(200.0, 0.0),
    );
    let (dx, dy) = ((on_oval.x - 100.0) / 100.0, (on_oval.y - 50.0) / 50.0);
    assert!((dx.hypot(dy) - 1.0).abs() < 0.01, "{on_oval:?}");
    // From above, onto a process's shaft, below its arrowhead's top.
    assert_eq!(
        edge_point(
            ArchimateShape::Symbol(Symbol::Process),
            rect,
            Side::Top,
            Point::new(50.0, 0.0),
        ),
        Point::new(50.0, 14.0)
    );
}

#[test]
fn ends_meet_a_junctions_circle_and_clear_a_cut_corner() {
    let rect = Rect::new(0.0, 0.0, 20.0, 20.0);
    assert_eq!(
        edge_point(
            ArchimateShape::JunctionOr,
            rect,
            Side::Right,
            Point::new(20.0, 10.0)
        ),
        Point::new(20.0, 10.0)
    );
    let near = edge_point(
        ArchimateShape::JunctionAnd,
        rect,
        Side::Top,
        Point::new(17.0, 0.0),
    );
    assert!(
        (Point::new(near.x - 10.0, near.y - 10.0)
            .x
            .hypot(near.y - 10.0)
            - 10.0)
            .abs()
            < 0.01
    );
    let rect = Rect::new(0.0, 0.0, 160.0, 80.0);
    assert_eq!(
        edge_point(
            ArchimateShape::Chamfered,
            rect,
            Side::Top,
            Point::new(2.0, 0.0)
        ),
        Point::new(8.0, 0.0)
    );
    assert_eq!(
        edge_point(
            ArchimateShape::Square,
            rect,
            Side::Top,
            Point::new(2.0, 0.0)
        ),
        Point::new(2.0, 0.0)
    );
}

#[test]
fn a_name_is_centred_unless_it_heads_what_the_element_holds() {
    let figure = ArchimateFigure {
        shape: ArchimateShape::Square,
        icon: Some(ArchimateIcon::Node),
        letter: None,
        holds: false,
        app_type: "node",
    };
    let NameLayout { lines, top, .. } = name_lines(figure, 160.0, 80.0, "Server", &EstimateText);
    assert_eq!(lines, ["Server"]);
    // Centred below the strip kept clear for the symbol.
    assert!((top - (14.0 + (60.0 - 17.0) / 2.0)).abs() < 1e-9);
    let holding = ArchimateFigure {
        holds: true,
        ..figure
    };
    let NameLayout {
        lines, style, top, ..
    } = name_lines(holding, 300.0, 200.0, "Server", &EstimateText);
    assert_eq!((lines.len(), style.max_lines), (1, 1));
    assert!(top < 14.0);
    let junction = ArchimateFigure {
        shape: ArchimateShape::JunctionAnd,
        ..figure
    };
    assert!(
        name_lines(junction, 20.0, 20.0, "J", &EstimateText)
            .lines
            .is_empty()
    );
}

#[test]
fn end_text_sits_below_a_level_line_and_right_of_an_upright_one() {
    let level = [Point::new(0.0, 0.0), Point::new(200.0, 0.0)];
    assert_eq!(
        end_text_at(&level, true),
        Some((Point::new(20.0, 16.0), Anchor::Middle))
    );
    assert_eq!(
        end_text_at(&level, false),
        Some((Point::new(180.0, 16.0), Anchor::Middle))
    );
    let upright = [Point::new(0.0, 0.0), Point::new(0.0, 40.0)];
    assert_eq!(
        end_text_at(&upright, true),
        Some((Point::new(10.0, 18.0), Anchor::Start))
    );
    assert_eq!(end_text_at(&level[..1], true), None);
}

#[test]
fn a_relationship_end_points_out_of_its_line() {
    // A triangle at (100, 0) on a line coming from the left: its tip there, its base back.
    let nodes = end_nodes(
        RelationEnd::TriangleFilled,
        Point::new(100.0, 0.0),
        Point::new(0.0, 0.0),
        "#000",
    );
    let Node::Path { d, .. } = &nodes[0] else {
        panic!("{nodes:?}")
    };
    assert_eq!(d, "M89 -4.4 L100 0 L89 4.4 Z");
    // At a start, it points back the other way.
    let nodes = end_nodes(
        RelationEnd::DiamondFilled,
        Point::new(0.0, 0.0),
        Point::new(100.0, 0.0),
        "#000",
    );
    let Node::Path { d, .. } = &nodes[0] else {
        panic!("{nodes:?}")
    };
    assert_eq!(d, "M14 0 L7 4 L0 0 L7 -4 Z");
}
