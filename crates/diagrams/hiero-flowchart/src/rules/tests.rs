use super::*;
use crate::model::{NameAlign, Orientation};
use hiero_core::file_check::FieldRule;
use hiero_core::geometry::Size;
use hiero_core::text::EstimateText;

static ESTIMATE: EstimateText = EstimateText;

pub(crate) fn engine() -> Engine<Flowchart> {
    let mut n = 0;
    Engine::new(Vec::new(), Vec::new(), NoColors {})
        .with_measure(&ESTIMATE)
        .with_ids(move || {
            n += 1;
            format!("id{n}")
        })
}

fn id(s: &str) -> ElementId {
    s.into()
}

#[test]
fn a_new_diagram_starts_with_a_start_and_an_end() {
    let e = Engine::<Flowchart>::new_diagram(NoColors {});
    let kinds: Vec<(FlowchartKind, &str)> = e
        .elements()
        .iter()
        .map(|el| (el.kind, el.label.as_str()))
        .collect();
    assert_eq!(
        kinds,
        [(FlowchartKind::Start, "Start"), (FlowchartKind::End, "End")]
    );
    assert!(e.connections().is_empty());
}

#[test]
fn a_step_takes_a_color_of_its_own() {
    use crate::model::FlowColor;
    let mut e = engine();
    e.add_at_free_position(FlowchartKind::Process);
    e.add_at_free_position(FlowchartKind::Pool);
    let recolor = |e: &mut Engine<Flowchart>, color| {
        let mut with = e.element(&id("id1")).unwrap().clone();
        with.props.color = Some(color);
        Flowchart::apply_element(e, &id("id1"), with, None);
    };
    recolor(&mut e, FlowColor::Green);
    let process = e.laid(&id("id1")).unwrap();
    assert_eq!(process.el.props.color, Some(FlowColor::Green));
    assert_eq!(Flowchart::kind_description(&e, process), "Process (green)");
    assert_eq!(e.announcement, "Process set to green.");
    // Its kind's own is left out, so every look has one spelling.
    recolor(&mut e, FlowColor::Blue);
    assert_eq!(e.element(&id("id1")).unwrap().props.color, None);
    // Pools and lanes keep their own colours.
    assert_eq!(
        kept(
            FlowchartKind::Pool,
            FlowchartProps {
                color: Some(FlowColor::Red),
                ..FlowchartProps::default()
            }
        )
        .color,
        None
    );
    // In a file, a step's colour is one of the others; its kind's own is left out.
    let fields = Flowchart::file_fields(FlowchartKind::Decision);
    assert!(matches!(
        fields[0].rule,
        FieldRule::OneOf { values, default: Some("yellow") } if !values.contains(&"yellow")
    ));
    // A lane has no colour, only its title's alignment.
    let keys = |kind| -> Vec<&str> { Flowchart::file_fields(kind).iter().map(|f| f.key).collect() };
    assert_eq!(keys(FlowchartKind::Lane), ["nameAlign"]);
    assert_eq!(keys(FlowchartKind::Pool), ["orientation", "nameAlign"]);
}

#[test]
fn steps_move_in_half_grid_steps_and_keep_whole_grid_sizes() {
    use hiero_core::engine::{Corner, Dir};
    let mut e = engine();
    e.add_at_free_position(FlowchartKind::Process);
    e.add_at_free_position(FlowchartKind::Connector);
    let (p, c) = (id("id1"), id("id2"));
    e.replace(&p, |el| Element {
        x: 80.0,
        y: 80.0,
        width: Some(180.0),
        height: Some(100.0),
        ..el
    });
    e.replace(&c, |el| Element {
        x: 300.0,
        y: 100.0,
        ..el
    });
    let rect = |e: &Engine<Flowchart>, at: &ElementId| e.laid(at).unwrap().rect;
    // The arrow keys move a connector half a grid step, so it can sit level with the
    // middle of a process 5 steps high.
    e.arrow_key(&c, Dir::Down, false);
    assert_eq!(rect(&e, &c), Rect::new(300.0, 110.0, 40.0, 40.0));
    assert_eq!(rect(&e, &c).center().y, rect(&e, &p).center().y);
    e.arrow_key(&c, Dir::Left, false);
    assert_eq!(rect(&e, &c).position(), Point::new(290.0, 110.0));
    // Moving snaps to half steps too.
    let process = e.laid(&p).unwrap().clone();
    let placement = e.move_placement(&process, Point::new(92.0, 88.0));
    e.commit_move(&p, placement);
    assert_eq!(rect(&e, &p), Rect::new(90.0, 90.0, 180.0, 100.0));
    // Resized from either corner, it keeps whole grid sizes.
    e.resize_key(&p, Corner::BottomRight, Dir::Right, false);
    e.resize_key(&p, Corner::BottomRight, Dir::Down, false);
    assert_eq!(rect(&e, &p), Rect::new(90.0, 90.0, 200.0, 120.0));
    e.resize_key(&p, Corner::TopLeft, Dir::Left, false);
    e.resize_key(&p, Corner::TopLeft, Dir::Up, false);
    assert_eq!(rect(&e, &p), Rect::new(70.0, 70.0, 220.0, 140.0));
}

#[test]
fn small_shapes_shrink_as_far_as_they_start() {
    use crate::model::{CONNECTOR_SIZE, TERMINAL_MIN_SIZE};
    use hiero_core::engine::Corner;
    let mut e = engine();
    e.add_at_free_position(FlowchartKind::Start);
    e.add_at_free_position(FlowchartKind::End);
    e.add_at_free_position(FlowchartKind::Connector);
    let shrunk = |e: &Engine<Flowchart>, at: &str| {
        let el = e.laid(&id(at)).unwrap().clone();
        e.resize_bounds(&el, Corner::BottomRight, Point::new(-500.0, -500.0))
            .size()
    };
    assert_eq!(shrunk(&e, "id1"), TERMINAL_MIN_SIZE);
    assert_eq!(shrunk(&e, "id2"), TERMINAL_MIN_SIZE);
    assert_eq!(shrunk(&e, "id3"), CONNECTOR_SIZE);
    // Grown first, a connector shrinks back down to where it started.
    let grown = e.laid(&id("id3")).unwrap().rect;
    e.commit_resize(&id("id3"), grown.with_size(Size::new(80.0, 80.0)));
    assert_eq!(shrunk(&e, "id3"), CONNECTOR_SIZE);
}

#[test]
fn nothing_leads_into_a_start_or_out_of_an_end() {
    let mut e = engine();
    e.add_at_free_position(FlowchartKind::Start);
    e.add_at_free_position(FlowchartKind::Process);
    e.add_at_free_position(FlowchartKind::End);
    let can = |e: &Engine<Flowchart>, a: &str, b: &str| e.can_connect(&id(a), &id(b));
    assert!(can(&e, "id1", "id2"));
    assert!(can(&e, "id2", "id3"));
    assert!(!can(&e, "id2", "id1"));
    assert!(!can(&e, "id3", "id2"));
    assert!(!can(&e, "id2", "id2"));
}

#[test]
fn a_note_is_about_one_element() {
    let mut e = engine();
    e.add_at_free_position(FlowchartKind::Note);
    e.add_at_free_position(FlowchartKind::Process);
    e.add_at_free_position(FlowchartKind::Decision);
    assert!(e.can_connect(&id("id1"), &id("id2")));
    e.add_connection(&id("id1"), &id("id2")).unwrap();
    assert!(!e.can_connect(&id("id1"), &id("id3")));
    // Nothing points to a note.
    assert!(!e.can_connect(&id("id2"), &id("id1")));
}

#[test]
fn a_decisions_first_arrows_are_labelled_yes_and_no() {
    let mut e = engine();
    e.add_at_free_position(FlowchartKind::Decision);
    e.add_at_free_position(FlowchartKind::DataStore);
    for _ in 0..3 {
        e.add_at_free_position(FlowchartKind::Process);
    }
    let label = |e: &Engine<Flowchart>, c| {
        e.connections()
            .iter()
            .find(|x| x.id == c)
            .unwrap()
            .props
            .label
            .clone()
    };
    // An arrow to data isn't one of the ways out.
    let data = e.add_connection(&id("id1"), &id("id2")).unwrap();
    let yes = e.add_connection(&id("id1"), &id("id3")).unwrap();
    let no = e.add_connection(&id("id1"), &id("id4")).unwrap();
    let third = e.add_connection(&id("id1"), &id("id5")).unwrap();
    assert_eq!(label(&e, data), None);
    assert_eq!(label(&e, yes).as_deref(), Some("Yes"));
    assert_eq!(label(&e, no).as_deref(), Some("No"));
    assert_eq!(label(&e, third), None);
    let laid = e.laid(&id("id1")).unwrap().clone();
    assert!(
        e.accessible_label(&laid)
            .contains("arrow to Process, labelled Yes")
    );
}

#[test]
fn connectors_are_named_in_pairs() {
    let mut e = engine();
    let names = |e: &Engine<Flowchart>| -> Vec<String> {
        e.elements().iter().map(|x| x.label.clone()).collect()
    };
    for _ in 0..3 {
        e.add_at_free_position(FlowchartKind::Connector);
    }
    assert_eq!(names(&e), ["A", "A", "B"]);
    let mut long = e.element(&id("id1")).unwrap().clone();
    long.label = "ABCD".into();
    assert!(Flowchart::validate_element(&long).is_err());
    long.kind = FlowchartKind::Process;
    assert!(Flowchart::validate_element(&long).is_ok());
}

#[test]
fn arrows_are_trimmed_and_titled() {
    let arrow = normalized_arrow(FlowchartArrow {
        label: Some(" Yes ".into()),
        ..FlowchartArrow::default()
    });
    assert_eq!(arrow.label.as_deref(), Some("Yes"));
    assert_eq!(arrow_title(&arrow, true, "Ship"), "To Ship: Yes");
    assert_eq!(
        normalized_arrow(FlowchartArrow {
            label: Some("  ".into()),
            ..FlowchartArrow::default()
        }),
        FlowchartArrow::default()
    );
    assert!(
        Flowchart::validate_arrow(&FlowchartArrow {
            label: Some("x".repeat(41)),
            ..FlowchartArrow::default()
        })
        .is_err()
    );
}

/// A pool added at (40, 400), with its two lanes; returns the pool's and lanes' ids.
fn pool(e: &mut Engine<Flowchart>) -> (String, String, String) {
    let before = e.elements().len();
    e.palette_drop(FlowchartKind::Pool, Point::new(640.0, 620.0));
    let ids: Vec<String> = e.elements()[before..]
        .iter()
        .map(|x| x.id.0.clone())
        .collect();
    (ids[0].clone(), ids[1].clone(), ids[2].clone())
}

fn rect_of(e: &Engine<Flowchart>, of: &str) -> Rect {
    e.laid(&id(of)).unwrap().rect
}

#[test]
fn a_pool_starts_with_two_lanes_that_fill_it() {
    let mut e = engine();
    let (p, l1, l2) = pool(&mut e);
    let pr = rect_of(&e, &p);
    assert_eq!(pr.size(), crate::model::POOL_SIZE);
    let (a, b) = (rect_of(&e, &l1), rect_of(&e, &l2));
    assert_eq!(e.element(&id(&l1)).unwrap().label, "Lane 1");
    assert_eq!(a, Rect::new(pr.x, pr.y + 40.0, 1200.0, 200.0));
    assert_eq!(b, Rect::new(pr.x, pr.y + 240.0, 1200.0, 200.0));
    // Lanes take no arrows.
    e.add_at_free_position(FlowchartKind::Process);
    assert!(!e.can_connect(&id(&l1), &id("id4")));
    assert!(!e.can_connect(&id("id4"), &id(&l1)));
    let laid = e.laid(&id(&p)).unwrap().clone();
    assert!(
        e.accessible_label(&laid)
            .contains("lanes Lane 1 and Lane 2")
    );
}

#[test]
fn steps_dropped_in_a_lane_stay_in_it() {
    let mut e = engine();
    let (_, _, l2) = pool(&mut e);
    let lane = rect_of(&e, &l2);
    e.palette_drop(FlowchartKind::Process, lane.center());
    let step = e.elements().last().unwrap().clone();
    assert_eq!(step.parent_id, Some(id(&l2)));
    // Dropped on the lane's bottom edge, it's kept inside it.
    e.palette_drop(
        FlowchartKind::Decision,
        Point::new(lane.center().x, lane.bottom() - 4.0),
    );
    let edge = e.elements().last().unwrap().clone();
    assert_eq!(edge.parent_id, Some(id(&l2)));
    assert!(lane.contains_rect(&rect_of(&e, &edge.id.0)));
}

#[test]
fn a_lane_goes_after_the_last_in_its_pool_or_starts_one() {
    let mut e = engine();
    // With no pool, a lane comes with a pool of its own.
    e.add_at_free_position(FlowchartKind::Lane);
    let kinds: Vec<FlowchartKind> = e.elements().iter().map(|x| x.kind).collect();
    assert_eq!(
        kinds,
        [
            FlowchartKind::Pool,
            FlowchartKind::Lane,
            FlowchartKind::Lane
        ]
    );
    e.add_at_free_position(FlowchartKind::Lane);
    let lane = e.elements().last().unwrap().clone();
    assert_eq!(lane.label, "Lane 3");
    assert_eq!(lane.parent_id, Some(id("id1")));
    let pr = rect_of(&e, "id1");
    assert_eq!(
        rect_of(&e, &lane.id.0),
        Rect::new(pr.x, pr.y + 440.0, 1200.0, 200.0)
    );
    assert_eq!(pr.height, 640.0);
}

#[test]
fn resizing_a_pool_shares_it_among_its_lanes() {
    let mut e = engine();
    let (p, l1, l2) = pool(&mut e);
    let pr = rect_of(&e, &p);
    e.commit_resize(&id(&p), Rect::new(pr.x, pr.y, 1400.0, 840.0));
    assert_eq!(rect_of(&e, &l1).size(), Size::new(1400.0, 400.0));
    assert_eq!(rect_of(&e, &l2).size(), Size::new(1400.0, 400.0));
    // A lane made taller makes its pool taller.
    let lr = rect_of(&e, &l1);
    e.commit_resize(&id(&l1), Rect::new(lr.x, lr.y, lr.width, 600.0));
    assert_eq!(rect_of(&e, &p).height, 1040.0);
    assert_eq!(rect_of(&e, &l2).y, lr.y + 600.0);
}

#[test]
fn lanes_reorder_with_the_arrow_keys_and_take_their_steps() {
    let mut e = engine();
    let (_, l1, l2) = pool(&mut e);
    e.palette_drop(FlowchartKind::Process, rect_of(&e, &l1).center());
    let step = e.elements().last().unwrap().id.0.clone();
    let before = rect_of(&e, &step);
    e.arrow_key(&id(&l1), Dir::Down, false);
    assert!(rect_of(&e, &l1).y > rect_of(&e, &l2).y);
    assert_eq!(rect_of(&e, &step).y, before.y + 200.0);
    assert_eq!(e.announcement, "Lane 1 moved to 2 of 2 in Pool.");
    // Across the pool, nothing happens.
    e.arrow_key(&id(&l1), Dir::Left, false);
    assert!(rect_of(&e, &l1).y > rect_of(&e, &l2).y);
}

#[test]
fn a_removed_lanes_steps_go_to_its_neighbour() {
    let mut e = engine();
    let (p, l1, l2) = pool(&mut e);
    e.palette_drop(FlowchartKind::Process, rect_of(&e, &l1).center());
    let first = e.elements().last().unwrap().id.0.clone();
    e.palette_drop(FlowchartKind::Decision, rect_of(&e, &l2).center());
    let second = e.elements().last().unwrap().id.0.clone();
    let lane_x = rect_of(&e, &second).x;
    Flowchart::remove(&mut e, &id(&l2));
    assert_eq!(e.element(&id(&second)).unwrap().parent_id, Some(id(&l1)));
    assert_eq!(rect_of(&e, &second).x, lane_x);
    assert!(rect_of(&e, &l1).contains_rect(&rect_of(&e, &second)));
    assert_eq!(e.announcement, "Lane 2 removed; its steps moved to Lane 1.");
    // The last lane takes its pool with it; the steps stay, free-form.
    Flowchart::remove(&mut e, &id(&l1));
    assert!(e.element(&id(&p)).is_none());
    assert_eq!(e.element(&id(&first)).unwrap().parent_id, None);
    assert_eq!(e.element(&id(&second)).unwrap().parent_id, None);
}

#[test]
fn aligning_a_title_leaves_the_lanes_as_they_are() {
    let mut e = engine();
    let (p, l1, l2) = pool(&mut e);
    let before = (rect_of(&e, &l1), rect_of(&e, &l2));
    let mut with = e.element(&id(&p)).unwrap().clone();
    with.props.name_align = Some(NameAlign::Center);
    Flowchart::apply_element(&mut e, &id(&p), with, None);
    assert_eq!(e.announcement, "Pool's title aligned center.");
    assert_eq!((rect_of(&e, &l1), rect_of(&e, &l2)), before);
    assert_eq!(
        e.element(&id(&p)).unwrap().props.name_align,
        Some(NameAlign::Center)
    );
    let mut with = e.element(&id(&l2)).unwrap().clone();
    with.props.name_align = Some(NameAlign::Right);
    let parent = with.parent_id.clone();
    Flowchart::apply_element(&mut e, &id(&l2), with, parent);
    assert_eq!(e.announcement, "Lane 2's title aligned right.");
    // A step has no title to align.
    let step = kept(
        FlowchartKind::Process,
        FlowchartProps {
            name_align: Some(NameAlign::Right),
            ..FlowchartProps::default()
        },
    );
    assert_eq!(step.name_align, None);
    // Turning a pool keeps its title's alignment.
    let mut with = e.element(&id(&p)).unwrap().clone();
    with.props.orientation = Some(Orientation::Vertical);
    Flowchart::apply_element(&mut e, &id(&p), with, None);
    assert_eq!(
        e.element(&id(&p)).unwrap().props.name_align,
        Some(NameAlign::Center)
    );
}

#[test]
fn turning_a_pool_keeps_each_steps_place_along_the_flow() {
    let mut e = engine();
    let (p, l1, l2) = pool(&mut e);
    let a = rect_of(&e, &l1);
    e.palette_drop(FlowchartKind::Process, Point::new(a.x + 500.0, a.y + 100.0));
    let step = e.elements().last().unwrap().id.0.clone();
    let s = rect_of(&e, &step);
    let (along, across) = (s.x - (a.x + 20.0), s.y - (a.y + 40.0));
    let mut with = e.element(&id(&p)).unwrap().clone();
    with.props.orientation = Some(Orientation::Vertical);
    Flowchart::apply_element(&mut e, &id(&p), with, None);
    assert_eq!(e.announcement, "Pool's lanes now run vertical.");
    let (a, b) = (rect_of(&e, &l1), rect_of(&e, &l2));
    // Side by side now, the first on the left.
    assert_eq!(a.y, b.y);
    assert_eq!(b.x, a.right());
    assert!(a.height > a.width);
    // What was along the lane is now down it.
    let s = rect_of(&e, &step);
    assert_eq!(s.y - (a.y + 40.0), along);
    assert_eq!(s.x - (a.x + 20.0), across);
    assert_eq!(e.element(&id(&step)).unwrap().parent_id, Some(id(&l1)));
    let pool_rect = rect_of(&e, &p);
    assert!(pool_rect.contains_rect(&b));
    // A lane added now goes on the right, and lanes reorder left and right.
    e.add_at_free_position(FlowchartKind::Lane);
    let third = e.elements().last().unwrap().id.0.clone();
    assert_eq!(rect_of(&e, &third).x, rect_of(&e, &l2).right());
    e.arrow_key(&id(&l1), Dir::Right, false);
    assert!(rect_of(&e, &l1).x > rect_of(&e, &l2).x);
    // And back: rows again, the step where it started.
    let mut with = e.element(&id(&p)).unwrap().clone();
    with.props.orientation = None;
    Flowchart::apply_element(&mut e, &id(&p), with, None);
    let (a, b) = (rect_of(&e, &l1), rect_of(&e, &l2));
    assert_eq!(a.x, b.x);
    let s = rect_of(&e, &step);
    assert_eq!(s.x - (a.x + 20.0), along);
    assert_eq!(s.y - (a.y + 40.0), across);
}
