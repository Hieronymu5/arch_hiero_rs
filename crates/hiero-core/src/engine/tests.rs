use super::*;
use crate::model::{NoColors, NoProps};
use crate::text::EstimateText;
use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Kind {
    Group,
    Item,
}

struct Test;

static PALETTE: [KindInfo<Kind>; 2] = [
    KindInfo {
        can_contain: &[Kind::Item],
        size: Some(Size::new(400.0, 200.0)),
        ..KindInfo::new(Kind::Group, "Group")
    },
    KindInfo {
        connects_to: &[Kind::Item],
        layer: 1,
        ..KindInfo::new(Kind::Item, "Item")
    },
];

impl DiagramType for Test {
    const ID: DiagramTypeId = DiagramTypeId::Conceptual;
    type Kind = Kind;
    type Props = NoProps;
    type Arrow = NoProps;
    type Colors = NoColors;
    fn palette() -> &'static [KindInfo<Kind>] {
        &PALETTE
    }
}

static ESTIMATE: EstimateText = EstimateText;

fn engine() -> Engine<Test> {
    let mut n = 0;
    Engine::new(Vec::new(), Vec::new(), NoColors {})
        .with_measure(&ESTIMATE)
        .with_ids(move || {
            n += 1;
            format!("id{n}")
        })
}

fn id(s: &str) -> ElementId {
    ElementId::from(s)
}

#[test]
fn palette_clicks_find_free_spots() {
    let mut e = engine();
    e.add_at_free_position(Kind::Item);
    e.add_at_free_position(Kind::Item);
    let rects: Vec<Rect> = e.layout().iter().map(|l| l.rect).collect();
    assert_eq!(rects[0], Rect::new(20.0, 20.0, 160.0, 60.0));
    assert_eq!(rects[1], Rect::new(200.0, 20.0, 160.0, 60.0));
    assert_eq!(e.selection, vec![id("id2")]);
    assert_eq!(e.announcement, "Item, column 11, row 2 added.");
}

#[test]
fn dropping_on_a_container_puts_it_inside_and_grows_it() {
    let mut e = engine();
    e.palette_drop(Kind::Group, Point::new(240.0, 140.0));
    let group = e.layout()[0].clone();
    assert_eq!(group.rect, Rect::new(40.0, 40.0, 400.0, 200.0));
    e.palette_drop(Kind::Item, Point::new(400.0, 200.0));
    let item = e.laid(&id("id2")).unwrap().clone();
    assert_eq!(item.el.parent_id, Some(id("id1")));
    // Kept inside the content area, on half grid steps.
    assert_eq!(item.rect.position(), Point::new(280.0, 170.0));
    // Containers come first, then what they hold.
    assert_eq!(e.layout()[0].id(), &id("id1"));
    assert_eq!(e.laid(&id("id1")).unwrap().child_count, 1);
}

#[test]
fn moving_a_container_moves_its_children() {
    let mut e = engine();
    e.palette_drop(Kind::Group, Point::new(240.0, 140.0));
    e.palette_drop(Kind::Item, Point::new(200.0, 140.0));
    e.select(&id("id1"));
    e.arrow_key(&id("id1"), Dir::Right, true);
    assert_eq!(e.element(&id("id1")).unwrap().x, 140.0);
    assert_eq!(e.element(&id("id2")).unwrap().x, 220.0);
}

#[test]
fn stepping_out_of_a_container_takes_it_out() {
    let mut e = engine();
    e.palette_drop(Kind::Group, Point::new(240.0, 140.0));
    e.palette_drop(Kind::Item, Point::new(200.0, 140.0));
    // Move the item up, half a grid step at a time, until it leaves the content area.
    for _ in 0..6 {
        e.arrow_key(&id("id2"), Dir::Up, false);
    }
    assert_eq!(e.element(&id("id2")).unwrap().parent_id, None);
}

#[test]
fn removing_a_container_keeps_its_children() {
    let mut e = engine();
    e.palette_drop(Kind::Group, Point::new(240.0, 140.0));
    e.palette_drop(Kind::Item, Point::new(200.0, 140.0));
    e.select(&id("id1"));
    e.delete_selection();
    assert_eq!(e.elements().len(), 1);
    assert_eq!(e.elements()[0].parent_id, None);
    assert_eq!(e.announcement, "Group removed.");
}

#[test]
fn group_moves_keep_relative_places() {
    let mut e = engine();
    e.add_at_free_position(Kind::Item);
    e.add_at_free_position(Kind::Item);
    e.selection = vec![id("id1"), id("id2")];
    e.arrow_key(&id("id1"), Dir::Down, false);
    // Half a grid step.
    assert_eq!(e.element(&id("id1")).unwrap().y, 30.0);
    assert_eq!(e.element(&id("id2")).unwrap().y, 30.0);
    assert_eq!(e.announcement, "Item and Item moved.");
    // Free to go past the origin, as the canvas grows to hold them.
    let x = e.element(&id("id1")).unwrap().x;
    e.arrow_key(&id("id1"), Dir::Left, true);
    e.arrow_key(&id("id1"), Dir::Left, true);
    assert!(e.element(&id("id1")).unwrap().x < x.min(0.0));
}

#[test]
fn arrows_are_added_once_and_removed_with_elements() {
    let mut e = engine();
    e.add_at_free_position(Kind::Item);
    e.add_at_free_position(Kind::Item);
    assert!(e.add_connection(&id("id1"), &id("id2")).is_some());
    assert!(e.add_connection(&id("id1"), &id("id2")).is_none());
    assert!(e.add_connection(&id("id1"), &id("id1")).is_none());
    assert_eq!(e.announcement, "Arrow from Item to Item added.");
    e.select(&id("id1"));
    e.delete_selection();
    assert!(e.connections().is_empty());
}

#[test]
fn arrows_move_to_another_place_in_their_order() {
    let mut e = engine();
    for _ in 0..3 {
        e.add_at_free_position(Kind::Item);
    }
    let a = e.add_connection(&id("id1"), &id("id2")).unwrap();
    let b = e.add_connection(&id("id2"), &id("id3")).unwrap();
    let c = e.add_connection(&id("id1"), &id("id3")).unwrap();
    let order = |e: &Engine<Test>| -> Vec<ConnectionId> {
        e.connections().iter().map(|c| c.id.clone()).collect()
    };
    e.move_connection(&c, 0);
    assert_eq!(order(&e), vec![c.clone(), a.clone(), b.clone()]);
    assert_eq!(e.announcement, "Arrow from Item to Item moved to 1 of 3.");
    // Past the end goes to the end.
    e.move_connection(&c, 9);
    assert_eq!(order(&e), vec![a, b, c]);
}

#[test]
fn resizing_snaps_and_stays_around_children() {
    let mut e = engine();
    e.palette_drop(Kind::Group, Point::new(240.0, 140.0));
    e.palette_drop(Kind::Item, Point::new(200.0, 140.0));
    let group = e.laid(&id("id1")).unwrap().clone();
    let rect = e.resize_bounds(&group, Corner::BottomRight, Point::new(-1000.0, -1000.0));
    // Around the item at (120,120) 160×60, plus padding.
    assert_eq!(rect, Rect::new(40.0, 40.0, 260.0, 160.0));
    e.commit_resize(&id("id1"), rect);
    assert_eq!(e.element(&id("id1")).unwrap().width, Some(260.0));
    assert_eq!(e.announcement, "Group resized to 13 by 8 grid squares.");
}

#[test]
fn toggling_selection_announces() {
    let mut e = engine();
    e.add_at_free_position(Kind::Item);
    e.add_at_free_position(Kind::Item);
    e.toggle_selected(&id("id1"), None);
    assert_eq!(e.selection.len(), 2);
    assert_eq!(
        e.announcement,
        "Item added to the selection, 2 elements selected."
    );
}

#[test]
fn hidden_details_read_kind_container_and_position() {
    let mut e = engine();
    e.palette_drop(Kind::Group, Point::new(240.0, 140.0));
    let group = e.laid(&id("id1")).unwrap().clone();
    assert_eq!(
        e.accessible_label(&group),
        "Group, Group, contains 0 elements, column 3, row 3"
    );
}

#[test]
fn descendants_include_grandchildren() {
    let mk = |i: &str, p: Option<&str>| Element::<Kind, NoProps> {
        id: id(i),
        kind: Kind::Item,
        label: i.into(),
        description: None,
        parent_id: p.map(id),
        sub_diagram_id: None,
        tags: Vec::new(),
        props: NoProps {},
        width: None,
        height: None,
        x: 0.0,
        y: 0.0,
    };
    let els = vec![
        mk("a", None),
        mk("b", Some("a")),
        mk("c", Some("b")),
        mk("d", None),
    ];
    let found = descendant_ids(&els, &id("a"));
    assert_eq!(found, [id("b"), id("c")].into_iter().collect());
}

#[test]
fn the_closest_element_in_a_direction_is_the_one_most_nearly_straight_ahead() {
    let mut e = engine();
    for (x, y) in [(0.0, 0.0), (300.0, 0.0), (200.0, 200.0), (-300.0, 0.0)] {
        e.palette_drop(Kind::Item, Point::new(x + 1000.0, y + 1000.0));
    }
    let closest = |id: &str, dir| {
        let found = e.closest_in_direction(&ElementId::from(id), dir);
        found.map(|l| l.id().as_str().to_owned())
    };
    // The third is nearer, but well off to the side.
    assert_eq!(closest("id1", Dir::Right).as_deref(), Some("id2"));
    assert_eq!(closest("id1", Dir::Down).as_deref(), Some("id3"));
    assert_eq!(closest("id1", Dir::Left).as_deref(), Some("id4"));
    assert_eq!(closest("id1", Dir::Up), None);
}
