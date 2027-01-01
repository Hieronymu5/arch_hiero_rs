use super::component::{DataFigure, figure_edge_point, figure_rect};

#[test]
fn data_figures_are_routed_against_what_is_drawn_and_met_on_their_outline() {
    let area = Rect::new(100.0, 200.0, 120.0, 80.0);
    // The 48 × 46 box is centred across the area's top, at x 136.
    assert_eq!(
        figure_rect(area, DataFigure::Database),
        Rect::new(142.0, 201.0, 36.0, 44.0)
    );
    assert_eq!(
        figure_rect(area, DataFigure::Storage),
        Rect::new(140.0, 201.0, 40.0, 44.0)
    );
    assert_eq!(
        figure_rect(area, DataFigure::File),
        Rect::new(143.0, 201.0, 34.0, 44.0)
    );
    let at = |figure, side, x, y| figure_edge_point(area, figure, side, Point::new(x, y));
    let p = Point::new;
    // A database's top curves down from its middle to its sides.
    assert_eq!(
        at(DataFigure::Database, Side::Top, 160.0, 201.0),
        p(160.0, 201.0)
    );
    assert_eq!(
        at(DataFigure::Database, Side::Top, 142.0, 201.0),
        p(142.0, 207.0)
    );
    assert_eq!(
        at(DataFigure::Database, Side::Left, 142.0, 223.0),
        p(142.0, 223.0)
    );
    assert_eq!(
        at(DataFigure::Database, Side::Right, 178.0, 223.0),
        p(178.0, 223.0)
    );
    // Near its bottom, the sides curve in.
    assert!(at(DataFigure::Database, Side::Left, 142.0, 244.0).x > 142.0);
    assert_eq!(
        at(DataFigure::Database, Side::Bottom, 160.0, 245.0),
        p(160.0, 245.0)
    );
    // Storage is flat all round.
    assert_eq!(
        at(DataFigure::Storage, Side::Left, 130.0, 223.0),
        p(140.0, 223.0)
    );
    assert_eq!(
        at(DataFigure::Storage, Side::Right, 190.0, 223.0),
        p(180.0, 223.0)
    );
    assert_eq!(
        at(DataFigure::Storage, Side::Top, 160.0, 190.0),
        p(160.0, 201.0)
    );
    // A file's fold cuts its top-left corner.
    assert_eq!(
        at(DataFigure::File, Side::Top, 160.0, 201.0),
        p(160.0, 201.0)
    );
    assert_eq!(
        at(DataFigure::File, Side::Top, 148.0, 201.0),
        p(148.0, 206.0)
    );
    assert_eq!(
        at(DataFigure::File, Side::Left, 143.0, 206.0),
        p(148.0, 206.0)
    );
    assert_eq!(
        at(DataFigure::File, Side::Left, 143.0, 223.0),
        p(143.0, 223.0)
    );
    assert_eq!(
        at(DataFigure::File, Side::Right, 177.0, 223.0),
        p(177.0, 223.0)
    );
}
use super::*;

#[test]
fn cloud_path_matches_the_prototype() {
    let d = cloud_path(Rect::new(1.0, 1.0, 198.0, 98.0));
    assert!(d.starts_with("M50.5 30.4 C10.9 30.4 1 54.9 32.68 59.8"));
    assert!(d.ends_with(" Z"));
}

#[test]
fn cloud_edge_point_moves_top_and_bottom_ends_straight_to_the_cloud() {
    let rect = Rect::new(10.0, 20.0, 200.0, 100.0);
    // The cloud's top dips about 16% below the box's top in the middle.
    let top = cloud_edge_point(rect, Side::Top, Point::new(110.0, 20.0));
    assert_eq!(top.x, 110.0);
    assert!((top.y - 35.7).abs() < 0.5, "{top:?}");
    // Its bottom touches the box in the middle.
    let bottom = cloud_edge_point(rect, Side::Bottom, Point::new(110.0, 120.0));
    assert!((bottom.y - 119.6).abs() < 0.5, "{bottom:?}");
}

#[test]
fn cloud_edge_point_moves_left_and_right_ends_across_to_the_cloud() {
    let rect = Rect::new(10.0, 20.0, 200.0, 100.0);
    let left = cloud_edge_point(rect, Side::Left, Point::new(10.0, 70.0));
    assert_eq!(left.y, 70.0);
    assert!((left.x - 23.4).abs() < 0.5, "{left:?}");
    let right = cloud_edge_point(rect, Side::Right, Point::new(210.0, 70.0));
    assert!((right.x - 189.9).abs() < 0.5, "{right:?}");
    // A point beyond the cloud's ends stays where it is.
    let beyond = Point::new(12.0, 20.0);
    assert_eq!(cloud_edge_point(rect, Side::Top, beyond), beyond);
}

#[test]
fn firewall_mortar_has_staggered_joints() {
    // 3 row lines, then 3 + 4 + 3 + 4 joints.
    assert_eq!(firewall::FULL.mortar().len(), 3 + 14);
    assert_eq!(firewall::FULL.body().bottom(), FIGURE_HEIGHT - 1.0);
    // A zone's: 2 row lines, then 3 + 4 + 3 joints.
    assert_eq!(firewall::LOW.mortar().len(), 2 + 10);
    assert_eq!(PhysicalFigure::LowFirewall.size(), Size::new(44.0, 21.0));
    // Upright, its rows are still level: 5 lines, then 1 + 2 joints, three times.
    let mortar = firewall::UPRIGHT.mortar();
    assert_eq!(mortar.iter().filter(|s| s.from.y == s.to.y).count(), 5);
    assert_eq!(mortar.len(), 5 + 9);
    assert_eq!(
        PhysicalFigure::UprightFirewall.size(),
        Size::new(21.0, 44.0)
    );
}

#[test]
fn gateway_ports_have_tabs() {
    let ports: Vec<String> = gateway::ports().map(gateway::port_path).collect();
    assert_eq!(ports.len(), 12);
    assert_eq!(ports[0], "M7 21H8.25V19.75H9.75V21H11V24H7Z");
    assert!(ports[11].starts_with("M47 29"));
}

#[test]
fn a_container_ships_squares_rest_on_its_deck_beside_its_bridge() {
    let squares: Vec<Rect> = container_stack::squares().collect();
    assert_eq!(squares.len(), 24);
    for (i, s) in squares.iter().enumerate() {
        assert!(s.right() <= 35.0 || s.x >= 41.0, "{s:?} is on the bridge");
        let on_deck = (s.bottom() - container_stack::DECK_Y).abs() < 1e-9;
        assert!(on_deck || s.bottom() == squares[i - 1].y, "{s:?} floats");
    }
}
