use super::*;

#[test]
fn a_scene_without_another_keeps_only_what_the_other_doesnt_draw() {
    let shape = |x: f64| Node::rect(Rect::new(x, 0.0, 10.0, 10.0), 0.0, Paint::default());
    let scene = |nodes: Vec<Node>| Scene {
        nodes,
        bounds: Rect::new(0.0, 0.0, 100.0, 100.0),
        text_color: "#000".into(),
        marker_color: "#000".into(),
        background: "#fff".into(),
    };
    // Shape for shape: one of the two shapes at 0 is drawn in both.
    let whole = scene(vec![shape(0.0), shape(20.0), shape(0.0), shape(40.0)]);
    let common = scene(vec![shape(0.0), shape(40.0), shape(60.0)]);
    assert_eq!(whole.without(&common).nodes, [shape(20.0), shape(0.0)]);
}

#[test]
fn placed_texts_are_found_past_the_groups_they_are_in() {
    let text = |x: f64, text: &str| Node::Text {
        at: Point::new(x, 20.0),
        anchor: Anchor::Middle,
        size: 10.0,
        weight: Weight::Bold,
        text: text.into(),
        fill: None,
        halo: None,
    };
    let nodes = vec![
        text(5.0, "Name"),
        Node::Group {
            translate: Some(Point::new(100.0, 50.0)),
            paint: Paint::default(),
            children: vec![text(0.0, "Moved")],
        },
    ];
    let placed = placed_texts(&nodes);
    assert_eq!(placed.len(), 2);
    assert_eq!(placed[1].at, Point::new(100.0, 70.0));
    let rect = placed[0].rect(&crate::text::EstimateText);
    assert!((rect.center().x - 5.0).abs() < 1e-9);
    assert!((rect.y - 12.0).abs() < 1e-9 && (rect.bottom() - 22.0).abs() < 1e-9);
}

#[test]
fn parses_figure_paths() {
    let segs = parse_path("M4 45 A20 20 0 0 1 44 45 Z");
    assert_eq!(segs.len(), 3);
    assert!(matches!(
        segs[1],
        Seg::Arc {
            rx: 20.0,
            sweep: true,
            ..
        }
    ));
    let hull = parse_path("M1 27H42V7H50V27H67Q66 39 56 39H9Q2 39 1 27Z");
    assert_eq!(hull[1], Seg::Line(Point::new(42.0, 27.0)));
    assert_eq!(hull[2], Seg::Line(Point::new(42.0, 7.0)));
    assert!(matches!(hull.last(), Some(Seg::Close)));
    let multi = parse_path("M1.5 10V30M3 10H-4.5");
    assert_eq!(multi[2], Seg::Move(Point::new(3.0, 10.0)));
    assert_eq!(multi[3], Seg::Line(Point::new(-4.5, 10.0)));
}

#[test]
fn outlines_keep_only_wider_lines() {
    let nodes = vec![
        Node::rect(
            Rect::new(0.0, 0.0, 10.0, 10.0),
            2.0,
            Paint::fill_stroke("#fff", "#000", 1.5),
        ),
        Node::group(
            None,
            Paint::stroke("#000", 1.0),
            vec![
                Node::path("M0 0L5 5", Paint::default()),
                Node::text(Point::default(), Anchor::Middle, 12.0, Weight::Bold, "A"),
            ],
        ),
        Node::text(Point::default(), Anchor::Middle, 12.0, Weight::Bold, "B"),
    ];
    let out = outlines(&nodes, 2.0);
    assert_eq!(out.len(), 2);
    let Node::Rect { paint, .. } = &out[0] else {
        panic!("a rect")
    };
    assert_eq!(paint.fill.as_deref(), Some("none"));
    assert_eq!(paint.stroke_width, Some(3.5));
    let Node::Group {
        paint, children, ..
    } = &out[1]
    else {
        panic!("a group")
    };
    assert_eq!(paint.stroke_width, Some(3.0));
    assert_eq!(children.len(), 1);
}

#[test]
fn the_first_text_gives_the_colour() {
    let text = |fill: Option<&str>| Node::Text {
        at: Point::default(),
        anchor: Anchor::Middle,
        size: 12.0,
        weight: Weight::Bold,
        text: "A".into(),
        fill: fill.map(Into::into),
        halo: None,
    };
    let rect = Node::rect(Rect::default(), 0.0, Paint::fill("#123"));
    assert_eq!(
        first_text_color(&[rect.clone(), text(None)], "#000").as_deref(),
        Some("#000")
    );
    assert_eq!(
        first_text_color(&[text(Some("#fff")), text(None)], "#000").as_deref(),
        Some("#fff")
    );
    let group = Node::group(None, Paint::fill("#abc"), vec![text(None)]);
    assert_eq!(first_text_color(&[group], "#000").as_deref(), Some("#abc"));
    assert_eq!(first_text_color(&[rect], "#000"), None);
}

#[test]
fn paint_inherits() {
    let parent = Paint::fill_stroke("#fff", "#000", 2.0);
    let child = Paint::fill("#f00");
    let p = child.over(&parent);
    assert_eq!(p.fill.as_deref(), Some("#f00"));
    assert_eq!(p.stroke.as_deref(), Some("#000"));
    assert_eq!(p.stroke_width, Some(2.0));
}
