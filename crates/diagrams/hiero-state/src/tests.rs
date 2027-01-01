use hiero_core::engine::{ArrowEnd, DiagramType, El, Engine};
use hiero_core::export::svg::scene_to_svg;
use hiero_core::geometry::{Point, Rect};
use hiero_core::model::{ConnectionId, ElementId, NoColors};
use hiero_core::routing::Side;
use hiero_core::scene::{Node, Paint, Tone};
use hiero_core::state_shapes::StateShape;
use hiero_core::text::EstimateText;
use serde_json::{Value, json};

use crate::drawio::to_drawio;
use crate::model::{Color, NamePosition, Orientation, State};
use crate::rules::arrow_title;
use crate::scene::{drawn_arrows, scene};

static ESTIMATE: EstimateText = EstimateText;

fn id(s: &str) -> ElementId {
    s.into()
}

fn engine(connections: Value) -> Engine<State> {
    let mut n = 0;
    Engine::<State>::new(
        serde_json::from_value(json!([
            { "id": "over", "kind": "group", "label": "Open", "x": 100, "y": 0,
              "width": 500, "height": 220, "namePosition": "bottom", "nameAlign": "right" },
            { "id": "start", "kind": "start", "label": "Start", "x": 20, "y": 60 },
            { "id": "draft", "kind": "state", "label": "Draft", "description": "Being written",
              "color": "grey", "x": 120, "y": 40 },
            { "id": "paid", "kind": "state", "label": "Paid", "x": 400, "y": 40 },
            { "id": "fork", "kind": "fork", "label": "Fork", "x": 400, "y": 300 },
            { "id": "join", "kind": "join", "label": "Join", "x": 400, "y": 500 },
            { "id": "end", "kind": "end", "label": "End", "x": 800, "y": 60 },
        ]))
        .unwrap(),
        serde_json::from_value(connections).unwrap(),
        NoColors {},
    )
    .with_measure(&ESTIMATE)
    .with_ids(move || {
        n += 1;
        format!("id{n}")
    })
}

fn change(e: &mut Engine<State>, of: &str, change: impl FnOnce(&mut El<State>)) {
    let mut with = e.element(&id(of)).unwrap().clone();
    change(&mut with);
    State::apply_element(e, &id(of), with, None);
}

#[test]
fn transitions_go_where_their_kinds_let_them() {
    let e = engine(json!([]));
    let can = |from: &str, to: &str| e.can_connect(&id(from), &id(to));
    assert!(can("start", "draft") && can("draft", "paid") && can("paid", "end"));
    assert!(can("draft", "fork") && can("join", "paid"));
    // Nothing leads to a start or a group, or out of an end or a group.
    assert!(!can("draft", "start") && !can("draft", "over"));
    assert!(!can("end", "draft") && !can("over", "draft"));
    // Only a state leads to itself.
    assert!(can("draft", "draft"));
    assert!(!can("fork", "fork") && !can("start", "start"));
}

#[test]
fn a_fork_takes_one_in_and_a_join_lets_one_out() {
    let mut e = engine(json!([
        { "id": "in", "sourceId": "draft", "targetId": "fork" },
        { "id": "out", "sourceId": "join", "targetId": "end" },
    ]));
    assert!(!e.can_connect(&id("paid"), &id("fork")));
    assert!(!e.can_connect(&id("join"), &id("paid")));
    // The other way, as many as are needed.
    assert!(e.can_connect(&id("fork"), &id("paid")) && e.can_connect(&id("paid"), &id("join")));
    // They're not in the way of moving themselves.
    let (into, out): (ConnectionId, ConnectionId) = ("in".into(), "out".into());
    assert!(e.reconnect(&into, ArrowEnd::Source, &id("paid")));
    assert!(e.reconnect(&out, ArrowEnd::Target, &id("draft")));
    e.select(&id("draft"));
    let targets = e.arrow_target_options();
    assert!(
        !targets.iter().any(|(t, _)| *t == id("fork")),
        "{targets:?}"
    );
    assert!(targets.contains(&(id("draft"), "Draft (itself)".into())));
}

#[test]
fn a_state_leads_to_itself_in_a_loop_of_its_own() {
    let mut e = engine(json!([]));
    let first = e.add_connection(&id("paid"), &id("paid")).unwrap();
    let second = e.add_connection(&id("paid"), &id("paid")).unwrap();
    let drawn = drawn_arrows(&e, e.layout());
    let state = e.laid(&id("paid")).unwrap().rect;
    let corner = |of: &ConnectionId| {
        let line = &drawn.iter().find(|a| a.id == *of).unwrap().bend.geometry;
        (line.bounds.right(), line.bounds.y, line.bounds.bottom())
    };
    assert_eq!(
        corner(&first),
        (state.right() + 30.0, state.y - 30.0, state.y + 14.0)
    );
    assert_eq!(corner(&second).2, state.bottom() + 30.0);
    // It isn't drawn by dragging back onto the state.
    assert_eq!(e.connect_target_at(&id("paid"), state.center()), None);
}

#[test]
fn a_bar_turns_round_its_middle() {
    let mut e = engine(json!([]));
    change(&mut e, "fork", |f| {
        f.props.orientation = Some(Orientation::Vertical);
    });
    let fork = e.laid(&id("fork")).unwrap().clone();
    assert_eq!(fork.rect, Rect::new(450.0, 250.0, 20.0, 120.0));
    assert_eq!(e.announcement, "Fork is now vertical.");
    // Transitions meet the bar, not its area.
    assert_eq!(
        State::arrow_rect(&e, &fork),
        Rect::new(456.0, 250.0, 8.0, 120.0)
    );
    change(&mut e, "fork", |f| f.props.orientation = None);
    assert_eq!(
        e.laid(&id("fork")).unwrap().rect,
        Rect::new(400.0, 300.0, 120.0, 20.0)
    );
}

#[test]
fn only_what_a_kind_has_is_kept_and_not_its_defaults() {
    let mut e = engine(json!([]));
    change(&mut e, "paid", |s| {
        s.props.color = Some(Color::Blue);
        s.props.font_size = Some(16);
        s.props.name_position = Some(NamePosition::Bottom);
        s.props.orientation = Some(Orientation::Vertical);
    });
    assert_eq!(
        serde_json::to_value(&e.element(&id("paid")).unwrap().props).unwrap(),
        json!({})
    );
    change(&mut e, "over", |g| g.props.color = Some(Color::Green));
    assert_eq!(e.announcement, "Open set to green.");
}

#[test]
fn transitions_end_on_a_circles_edge() {
    let e = engine(json!([
        { "id": "level", "sourceId": "start", "targetId": "draft" },
        { "id": "slanted", "sourceId": "join", "targetId": "end" },
        { "id": "elbow", "sourceId": "paid", "targetId": "end", "routing": "elbow" },
    ]));
    let drawn = drawn_arrows(&e, e.layout());
    let line = |of: &str| {
        let arrow = drawn.iter().find(|a| a.id.as_str() == of).unwrap();
        (&arrow.look, arrow.bend.geometry.to_side)
    };
    assert_eq!(line("level").0.from, Point::new(60.0, 80.0));
    let end = Point::new(820.0, 80.0);
    assert!((line("slanted").0.to.distance(end) - 20.0).abs() < 0.1);
    let (elbow, side) = line("elbow");
    assert_eq!((elbow.to, side), (Point::new(800.0, 80.0), Side::Left));
}

#[test]
fn draws_each_kind() {
    let e = engine(json!([
        { "id": "a", "sourceId": "draft", "targetId": "paid", "label": "Submit" },
    ]));
    let svg = scene_to_svg("Order", &scene(&e));
    // A state with a description has a line across its middle; one without has none.
    assert!(
        svg.contains(r#"<line x1="120" y1="80" x2="280" y2="80""#),
        "{svg}"
    );
    assert!(
        !svg.contains(r#"<line x1="400" y1="80" x2="560" y2="80""#),
        "{svg}"
    );
    assert!(
        svg.contains(r#"font-size="15""#) && svg.contains(r#"rx="12""#),
        "{svg}"
    );
    // The start, the end's ring and dot, and the fork.
    assert!(
        svg.contains(r##"<circle cx="40" cy="80" r="20" fill="#000000""##),
        "{svg}"
    );
    assert!(
        svg.contains(r#"r="19.25" fill="none""#) && svg.contains(r#"r="11""#),
        "{svg}"
    );
    assert!(
        svg.contains(r#"<rect x="400" y="306" width="120" height="8" rx="4""#),
        "{svg}"
    );
    // The group shows what's under it, its name in its bottom right corner.
    assert!(
        svg.contains(r#"fill-opacity="0.3""#) && svg.contains("stroke-dasharray"),
        "{svg}"
    );
    assert!(svg.contains(r#"<text x="590""#), "{svg}");
    let action = svg.lines().find(|l| l.contains(">Submit<")).unwrap();
    assert!(action.contains(r#"font-size="16""#), "{action}");
}

#[test]
fn exports_to_drawio() {
    let e = engine(json!([
        { "id": "a", "sourceId": "draft", "targetId": "paid", "label": "Submit" },
    ]));
    let xml = to_drawio(&e, "Order", None);
    assert!(
        xml.contains(r#"id="end-dot""#) && xml.contains("shape=ellipse"),
        "{xml}"
    );
    assert!(xml.contains("border-bottom:1.5px solid #666666"), "{xml}");
    assert!(xml.contains(r#"width="120" height="8""#), "{xml}");
    assert!(
        xml.contains("fillOpacity=30") && xml.contains("fontSize=16;"),
        "{xml}"
    );
}

#[test]
fn starts_and_bars_are_white_on_the_dark_canvas() {
    let e = engine(json!([]));
    let start = e.laid(&id("start")).unwrap();
    let view = crate::scene::look_of(start);
    let nodes = StateShape::Start.draw(&view.view(), e.line_weight());
    let Node::Circle { paint, .. } = &nodes[0] else {
        panic!("{nodes:?}")
    };
    assert_eq!(*paint, Paint::fill("#000000").toned(Tone::Inverse));
}

#[test]
fn a_transition_is_read_out_with_its_action() {
    let e = engine(json!([
        { "id": "a", "sourceId": "draft", "targetId": "paid", "label": "Submit" },
        { "id": "b", "sourceId": "draft", "targetId": "draft" },
    ]));
    let draft = e.laid(&id("draft")).unwrap();
    assert_eq!(
        State::extra_details(&e, draft),
        ["transition to Paid: Submit", "transition to itself"]
    );
    assert_eq!(State::kind_description(&e, draft), "State (grey)");
    let first = e.connections()[0].props.clone();
    assert_eq!(arrow_title(&first, false, "Draft"), "From Draft: Submit");
}
