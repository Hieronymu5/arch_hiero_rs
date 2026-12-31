use super::*;
use crate::look::{Look, Shape};
use crate::text::EstimateText;

const RECT: Rect = Rect::new(100.0, 100.0, 160.0, 100.0);

#[test]
fn the_link_mark_sits_inside_each_step_clear_of_its_lines() {
    use FlowShape::*;
    // The mark's lines run 1.5 px in from its 12 px box; they must stay this far from
    // the shape's lines.
    const CLEAR: f64 = 4.0;
    // Each shape at its default size, and resized larger.
    let defaults = [
        (Terminal, 160.0, 40.0),
        (Process, 160.0, 80.0),
        (Decision, 160.0, 120.0),
        (InputOutput, 160.0, 80.0),
        (Subprocess, 160.0, 80.0),
        (Document, 160.0, 80.0),
        (DataStore, 120.0, 80.0),
        (Manual, 160.0, 80.0),
        (Delay, 160.0, 80.0),
        (Note, 160.0, 80.0),
    ];
    for (shape, w, h) in defaults {
        for (width, height) in [(w, h), (w * 1.5, h * 2.0)] {
            let r = Rect::new(100.0, 100.0, width, height);
            let at = shape.link_mark_at(r);
            let (left, top) = (at.x + 1.5, at.y + 1.5);
            let (right, bottom) = (at.x + LINK_MARK_SIZE - 1.5, at.y + LINK_MARK_SIZE - 1.5);
            let why = format!("{shape:?} in {width}x{height}: mark at {at:?}");
            // On whole pixels, so its lines look as thin as on every other shape.
            assert!(at.x.fract() == 0.0 && at.y.fract() == 0.0, "{why}");
            // Inside the box, always.
            assert!(left >= r.x + CLEAR && top >= r.y + CLEAR, "{why}");
            assert!(
                right <= r.right() - CLEAR && bottom <= r.bottom() - CLEAR,
                "{why}"
            );
            // In the top right quarter, where it belongs.
            assert!(left > r.center().x && top < r.center().y, "{why}");
            let round = |cx: f64, cy: f64, radius: f64| {
                [(left, top), (right, top), (left, bottom), (right, bottom)]
                    .iter()
                    .all(|&(x, y)| (x - cx).hypot(y - cy) <= radius - CLEAR)
            };
            match shape {
                Process | Document => {}
                Subprocess => assert!(right <= r.right() - SUBPROCESS_INSET - CLEAR, "{why}"),
                InputOutput | Manual => {
                    let side = r.right() - slant(r) * (bottom - r.y) / r.height;
                    assert!(right <= side - CLEAR, "{why}");
                }
                Note => assert!(right <= r.right() - note_fold(r) - CLEAR, "{why}"),
                Terminal | Delay => {
                    let radius = end_radius(r);
                    let cx = r.right() - radius;
                    // In the round end, or left of where it starts.
                    assert!(right <= cx || round(cx, r.center().y, radius), "{why}");
                }
                DataStore => {
                    let (rx, ry) = (r.width / 2.0, cylinder_ry(r));
                    let u = (right - r.center().x) / rx;
                    let rim = r.y + ry + ry * (1.0 - u * u).max(0.0).sqrt();
                    assert!(top >= rim + CLEAR, "{why}");
                }
                Decision => {
                    // Distance from the upper-right slant, which the top-right corner
                    // is nearest.
                    let (a, b) = (r.height / 2.0, r.width / 2.0);
                    // The slant runs from the top point (u, v = 0, 0) to the right
                    // point (b, a): a·u − b·v = 0, negative inside.
                    let side = a * (right - r.center().x) - b * (top - r.y);
                    let (inside, d) = (side <= 0.0, side.abs() / a.hypot(b));
                    assert!(inside && d >= CLEAR, "{why}");
                }
                Connector => unreachable!(),
            }
        }
    }
    // A connector's mark sits off its corner.
    let ring = Rect::new(0.0, 0.0, 40.0, 40.0);
    let at = Connector.link_mark_at(ring);
    assert!(at.x > ring.right() && at.y + LINK_MARK_SIZE < ring.y);
}

#[test]
fn outlines_use_only_what_the_editor_draws() {
    // The editor's path parser skips commands it doesn't know, so a shape using one
    // would look broken in the app while its SVG looked fine.
    use FlowShape::*;
    for shape in [
        Terminal,
        Process,
        Decision,
        InputOutput,
        Subprocess,
        Document,
        DataStore,
        Manual,
        Delay,
        Connector,
        Note,
    ] {
        let d = shape.outline(RECT);
        assert!(
            d.chars()
                .filter(char::is_ascii_alphabetic)
                .all(|c| "MLHVCQAZ".contains(c)),
            "{shape:?}: {d}"
        );
    }
}

#[test]
fn a_documents_wave_stays_in_its_box() {
    let d = FlowShape::Document.outline(RECT);
    let segs = crate::scene::parse_path(&d);
    assert!(
        segs.iter()
            .any(|s| matches!(s, crate::scene::Seg::Cubic(..)))
    );
    // One wave (10 px) either side of a line a wave above the bottom: the pull is
    // 3.5 waves, and a cubic reaches about 0.29 of it.
    assert!(d.contains("V190C"), "{d}");
    assert!(d.contains("206.67 155 153.33 225 100 190Z"), "{d}");
}

#[test]
fn arrows_meet_a_diamond_at_its_points() {
    let d = FlowShape::Decision;
    // Its points stay where they are.
    assert_eq!(
        d.edge_point(RECT, Side::Left, Point::new(100.0, 150.0)),
        Point::new(100.0, 150.0)
    );
    assert_eq!(
        d.edge_point(RECT, Side::Top, Point::new(180.0, 100.0)),
        Point::new(180.0, 100.0)
    );
    // Anywhere else along a side, it moves to that side's point.
    assert_eq!(
        d.edge_point(RECT, Side::Left, Point::new(100.0, 125.0)),
        Point::new(100.0, 150.0)
    );
    assert_eq!(
        d.edge_point(RECT, Side::Bottom, Point::new(140.0, 200.0)),
        Point::new(180.0, 200.0)
    );
}

#[test]
fn arrows_end_on_round_and_slanted_outlines() {
    let pill = Rect::new(0.0, 0.0, 160.0, 60.0);
    // The middle of a pill's end is on its box; nearer its top it's further in.
    assert_eq!(
        FlowShape::Terminal.edge_point(pill, Side::Left, Point::new(0.0, 30.0)),
        Point::new(0.0, 30.0)
    );
    assert!(
        FlowShape::Terminal
            .edge_point(pill, Side::Left, Point::new(0.0, 10.0))
            .x
            > 5.0
    );
    // Its flat top is its box.
    assert_eq!(
        FlowShape::Terminal.edge_point(pill, Side::Top, Point::new(80.0, 0.0)),
        Point::new(80.0, 0.0)
    );
    // A parallelogram's left side leans in at the top, its right side at the bottom.
    let io = FlowShape::InputOutput;
    assert_eq!(
        io.edge_point(RECT, Side::Left, Point::new(100.0, 150.0)),
        Point::new(110.0, 150.0)
    );
    assert_eq!(
        io.edge_point(RECT, Side::Right, Point::new(260.0, 150.0)),
        Point::new(250.0, 150.0)
    );
    // A data store's top is its ellipse.
    let top = FlowShape::DataStore.edge_point(RECT, Side::Top, Point::new(110.0, 100.0));
    assert!(top.y > 100.0 && top.y < 110.0);
    assert_eq!(
        FlowShape::DataStore.edge_point(RECT, Side::Top, Point::new(180.0, 100.0)),
        Point::new(180.0, 100.0)
    );
    // A delay's left side is flat, its right round.
    assert_eq!(
        FlowShape::Delay.edge_point(RECT, Side::Left, Point::new(100.0, 110.0)),
        Point::new(100.0, 110.0)
    );
    assert!(
        FlowShape::Delay
            .edge_point(RECT, Side::Right, Point::new(260.0, 110.0))
            .x
            < 250.0
    );
}

fn element(shape: FlowShape) -> crate::look::LookElement {
    crate::look::LookElement {
        id: "e".into(),
        parent_id: None,
        label: "Check stock".into(),
        description: None,
        look: Look {
            fill: Some("#dae8fc".into()),
            border_color: Some("#2d5f9e".into()),
            ..Look::new(Shape::Flow(shape))
        },
        rect: RECT,
    }
}

#[test]
fn draws_each_shape_with_its_name_inside() {
    static ESTIMATE: EstimateText = EstimateText;
    for shape in [
        FlowShape::Terminal,
        FlowShape::Process,
        FlowShape::Decision,
        FlowShape::InputOutput,
        FlowShape::Subprocess,
        FlowShape::Document,
        FlowShape::DataStore,
        FlowShape::Manual,
        FlowShape::Delay,
        FlowShape::Connector,
        FlowShape::Note,
    ] {
        let nodes = draw(
            &element(shape).view(),
            shape,
            &ESTIMATE,
            "#000000",
            LineWeight::Medium,
        );
        let Node::Path { d, paint } = &nodes[0] else {
            panic!("{shape:?} starts with its outline");
        };
        assert!(d.starts_with('M') && d.ends_with('Z'), "{shape:?}: {d}");
        assert_eq!(paint.fill.as_deref(), Some("#dae8fc"));
        let has_name = nodes.iter().any(|n| {
            matches!(n, Node::Group { children, .. }
                if children.iter().any(|c| matches!(c, Node::Text { text, .. } if text.contains("Check"))))
        });
        assert!(has_name, "{shape:?}");
    }
    assert_eq!(
        FlowShape::Decision.outline(RECT),
        "M180 100L260 150L180 200L100 150Z"
    );
}

#[test]
fn exports_each_shape_as_its_drawio_shape() {
    let xml = |shape| {
        drawio_cell(
            &element(shape).view(),
            shape,
            (0.0, 0.0),
            "1",
            "#000000",
            LineWeight::Medium,
        )
    };
    // Shapes by name: draw.io doesn't read `rhombus=1` or `ellipse=1`.
    let decision = xml(FlowShape::Decision);
    assert!(decision.contains("shape=rhombus;perimeter=rhombusPerimeter"));
    let connector = xml(FlowShape::Connector);
    assert!(connector.contains("shape=ellipse;perimeter=ellipsePerimeter"));
    assert!(!decision.contains("rhombus=1") && !connector.contains("ellipse=1"));
    assert!(xml(FlowShape::InputOutput).contains("shape=parallelogram"));
    assert!(xml(FlowShape::Subprocess).contains("shape=process"));
    assert!(xml(FlowShape::Document).contains("shape=document"));
    assert!(xml(FlowShape::DataStore).contains("shape=cylinder3"));
    assert!(xml(FlowShape::Manual).contains("direction=west;anchorPointDirection=0;"));
    assert!(!xml(FlowShape::Manual).contains("flip"));
    assert!(xml(FlowShape::Delay).contains("shape=delay"));
    assert!(xml(FlowShape::Note).contains("shape=note"));
    assert!(xml(FlowShape::Terminal).contains("arcSize=50"));
    assert!(xml(FlowShape::Process).contains(r#"value="Check stock""#));
}
