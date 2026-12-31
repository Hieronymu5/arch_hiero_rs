#[test]
fn the_link_mark_stays_clear_of_what_tops_a_shape() {
    use crate::look::{LINK_MARK_SIZE, link_mark_corner};
    let rect = Rect::new(100.0, 100.0, 240.0, 120.0);
    let at = |shape: C4Shape| shape.link_mark_at(rect);
    assert_eq!(at(C4Shape::Box), link_mark_corner(rect));
    assert_eq!(at(C4Shape::Hexagon), link_mark_corner(rect));
    // Above the browser's bar and the folder's body.
    assert!(at(C4Shape::Browser).y + LINK_MARK_SIZE < rect.y);
    assert!(at(C4Shape::Folder).y + LINK_MARK_SIZE < rect.y + FOLDER_TAB_HEIGHT);
    assert!(at(C4Shape::Folder).x > rect.x + folder_tab_width(rect.width));
    // Right of the pipe.
    assert!(at(C4Shape::Pipe).x > rect.right());
    // Up and to the right of the cylinder's and bucket's tops, clear of their ellipses.
    for shape in [C4Shape::Cylinder, C4Shape::Bucket] {
        let p = at(shape);
        assert!(p.y < rect.y && p.y + LINK_MARK_SIZE < rect.y + CYLINDER_RY);
        assert!(p.x + LINK_MARK_SIZE > rect.right());
    }
}

use super::*;
use crate::export::svg::scene_to_svg;
use crate::look::{Look, LookElement, Shape};
use crate::routing::Side;
use crate::scene::Scene;
use crate::text::EstimateText;

fn element(shape: C4Shape, rect: Rect) -> LookElement {
    LookElement {
        id: "e".into(),
        parent_id: None,
        label: "Backend".into(),
        description: Some("Provides banking over a JSON API.".into()),
        look: Look {
            type_line: Some("[Container: Java]".into()),
            fill: Some("#dae8fc".into()),
            border_color: Some("#2d5f9e".into()),
            ..Look::new(Shape::C4(shape))
        },
        rect,
    }
}

fn svg(nodes: Vec<Node>) -> String {
    scene_to_svg(
        "t",
        &Scene {
            nodes,
            bounds: Rect::new(0.0, 0.0, 400.0, 400.0),
            text_color: "#000000".into(),
            marker_color: "#000000".into(),
            background: "#ffffff".into(),
        },
    )
}

#[test]
fn shows_the_name_type_and_description_inside() {
    let e = element(C4Shape::Terminal, Rect::new(40.0, 40.0, 240.0, 160.0));
    let out = svg(draw(
        &e.view(),
        C4Shape::Terminal,
        &EstimateText,
        "#000000",
        LineWeight::Medium,
    ));
    assert!(out.contains(r##"rx="8" fill="#dae8fc" stroke="#2d5f9e" stroke-width="1.5""##));
    assert!(out.contains(r#"font-weight="700">Backend</text>"#));
    assert!(out.contains(r#"font-size="11" font-weight="400">[Container: Java]</text>"#));
    assert!(out.contains(">API.</text>"), "{out}");
    // The prompt in the top-left corner.
    assert!(out.contains(r#"<path d="M52 50L62 56L52 62M65 63H77""#));
}

#[test]
fn keeps_text_clear_of_a_shapes_top_and_bottom() {
    let rect = Rect::new(0.0, 0.0, 240.0, 160.0);
    assert_eq!(C4Shape::Browser.text_area(rect).y, 24.0);
    assert_eq!(C4Shape::Cylinder.text_area(rect).bottom(), 144.0);
    let bucket = C4Shape::Bucket.text_area(rect);
    assert_eq!((bucket.x, bucket.width), (34.0, 172.0));
}

#[test]
fn services_are_hexagons_that_arrows_meet_on_their_slants() {
    let rect = Rect::new(0.0, 0.0, 240.0, 160.0);
    // A regular hexagon's point would be 80 × tan 30° × 2 = 92.38, more than a quarter of
    // the width.
    assert_eq!(hexagon_point(rect), 60.0);
    let out = svg(draw(
        &element(C4Shape::Hexagon, rect).view(),
        C4Shape::Hexagon,
        &EstimateText,
        "#000000",
        LineWeight::Medium,
    ));
    assert!(
        out.contains(r#"<path d="M0 80L60 0H180L240 80L180 160H60Z""#),
        "{out}"
    );
    // At the left point, the arrow ends there; halfway up, halfway in; at a corner, all in.
    let left = |y| hexagon_edge_point(rect, Side::Left, Point::new(0.0, y));
    assert_eq!(left(80.0), Point::new(0.0, 80.0));
    assert_eq!(left(40.0), Point::new(30.0, 40.0));
    assert_eq!(left(0.0), Point::new(60.0, 0.0));
    // On the top edge between the slants, it stays; over a slant, it moves down onto it.
    let top = |x| hexagon_edge_point(rect, Side::Top, Point::new(x, 0.0));
    assert_eq!(top(120.0), Point::new(120.0, 0.0));
    assert_eq!(top(30.0), Point::new(30.0, 40.0));
    assert_eq!(top(210.0), Point::new(210.0, 40.0));
    // draw.io's hexagon with the same point.
    let cells = drawio_cells(
        &element(C4Shape::Hexagon, rect).view(),
        C4Shape::Hexagon,
        (0.0, 0.0),
        "1",
        "#000000",
        LineWeight::Medium,
    );
    assert!(cells[0].contains("shape=hexagon;perimeter=hexagonPerimeter2;fixedSize=1;size=60"));
}

#[test]
fn queues_are_cylinders_on_their_side_that_arrows_meet_on_their_ends() {
    let rect = Rect::new(0.0, 0.0, 240.0, 140.0);
    let out = svg(draw(
        &element(C4Shape::Pipe, rect).view(),
        C4Shape::Pipe,
        &EstimateText,
        "#000000",
        LineWeight::Medium,
    ));
    assert!(
        out.contains(r#"<path d="M14 0H226A14 70 0 0 1 226 140H14Z""#),
        "{out}"
    );
    assert!(
        out.contains(r#"<ellipse cx="14" cy="70" rx="14" ry="70""#),
        "{out}"
    );
    // Text clear of the left end's ellipse and the right end's curve.
    let area = C4Shape::Pipe.text_area(rect);
    assert_eq!((area.x, area.right()), (32.0, 222.0));
    // Level with the middle, arrows end at the ends' outer points; near a corner, in on the
    // curve; on the top, between the ends, where they are.
    let left = |y| pipe_edge_point(rect, Side::Left, Point::new(0.0, y));
    assert_eq!(left(70.0), Point::new(0.0, 70.0));
    assert!((left(10.0).x - 6.79).abs() < 0.01, "{:?}", left(10.0));
    let right = pipe_edge_point(rect, Side::Right, Point::new(240.0, 0.0));
    assert_eq!(right, Point::new(226.0, 0.0));
    let top = |x| pipe_edge_point(rect, Side::Top, Point::new(x, 0.0));
    assert_eq!(top(120.0), Point::new(120.0, 0.0));
    assert!(top(2.0).y > 30.0, "{:?}", top(2.0));
    let cells = drawio_cells(
        &element(C4Shape::Pipe, rect).view(),
        C4Shape::Pipe,
        (0.0, 0.0),
        "1",
        "#000000",
        LineWeight::Medium,
    );
    assert!(cells[0].contains("shape=cylinder3;direction=north;anchorPointDirection=0;"));
}

#[test]
fn people_are_a_box_with_their_head_and_shoulders_in_a_circle_on_top() {
    let rect = Rect::new(0.0, 0.0, 240.0, 160.0);
    let mut e = element(C4Shape::Person, rect);
    e.label = "Customer".into();
    e.look.type_line = Some("[Person]".into());
    e.description = Some("Banks online.".into());
    let out = svg(draw(
        &e.view(),
        C4Shape::Person,
        &EstimateText,
        "#1e1e1e",
        LineWeight::Medium,
    ));
    // The box is the whole rect, on the grid, and the circle is centred on its top edge,
    // half of it above.
    assert!(
        out.contains(r#"<rect x="0" y="0" width="240" height="160" rx="8""#),
        "{out}"
    );
    assert!(
        out.contains(r##"<circle cx="120" cy="0" r="30" fill="#ffffff""##),
        "{out}"
    );
    // The head, and the shoulders cropped where they meet the circle, with no line of
    // their own along the bottom.
    assert!(out.contains(r#"<circle cx="120" cy="-4" r="10""#), "{out}");
    assert!(
        out.contains(r#"d="M100.88 23.12 A20 20 0 0 1 139.12 23.12 A30 30 0 0 1 100.88 23.12 Z""#),
        "{out}"
    );
    assert!(out.contains(r#"d="M100.88 23.12 A20 20 0 0 1 139.12 23.12""#));
    // The name, type, and description in the same sizes as other elements', under it.
    assert!(out.contains(r#"font-size="16" font-weight="700">Customer</text>"#));
    assert!(out.contains(r#"font-size="11" font-weight="400">[Person]</text>"#));
    assert!(out.contains(r#"font-size="13" font-weight="400">Banks online.</text>"#));
    assert_eq!(C4Shape::Person.text_area(rect).y, 36.0);
    // An arrow from above ends on the circle, above the box, or on the box beside it.
    assert_eq!(
        person_top_point(rect, Point::new(120.0, 0.0)),
        Point::new(120.0, -30.0)
    );
    assert_eq!(
        person_top_point(rect, Point::new(138.0, 0.0)),
        Point::new(138.0, -24.0)
    );
    assert_eq!(
        person_top_point(rect, Point::new(170.0, 0.0)),
        Point::new(170.0, 0.0)
    );
    let cells = drawio_cells(
        &e.view(),
        C4Shape::Person,
        (0.0, 0.0),
        "1",
        "#1e1e1e",
        LineWeight::Medium,
    );
    // The person's own cell takes arrows; their box holds the text, and the circle is
    // drawn over it.
    for part in ["strokeColor=none", "fillColor=none"] {
        assert!(cells[0].contains(part), "{part}: {}", cells[0]);
    }
    assert!(cells[1].contains(r#"id="e-box""#));
    assert!(cells[1].contains("Customer"));
    assert!(
        cells[1].contains(r#"x="0" y="0" width="240" height="160""#),
        "{}",
        cells[1]
    );
    assert!(cells[2].contains(r#"id="e-figure""#));
    assert!(cells[2].contains(r#"x="90" y="-30" width="60" height="60""#));
}

#[test]
fn boundaries_put_their_text_in_the_bottom_left_corner() {
    let mut e = element(C4Shape::Boundary, Rect::new(0.0, 0.0, 600.0, 400.0));
    e.look.fill = None;
    e.look.type_line = Some("[Software System]".into());
    let out = svg(draw(
        &e.view(),
        C4Shape::Boundary,
        &EstimateText,
        "#000000",
        LineWeight::Medium,
    ));
    assert!(out.contains(r##"fill="none" stroke="#2d5f9e""##));
    assert!(out.contains(r#"<text x="10" "#));
    assert!(!out.contains(r#"text-anchor="middle""#), "{out}");
}

#[test]
fn draws_the_same_shapes_in_drawio() {
    let e = element(C4Shape::Browser, Rect::new(40.0, 40.0, 240.0, 160.0));
    let cells = drawio_cells(
        &e.view(),
        C4Shape::Browser,
        (40.0, 40.0),
        "1",
        "#000000",
        LineWeight::Medium,
    )
    .join("\n");
    assert!(cells.contains(r#"id="e" value="&lt;b&gt;Backend&lt;/b&gt;"#));
    assert!(cells.contains(r#"id="e-bar""#));
    assert!(cells.contains(r#"parent="e""#));
    let cylinder = drawio_cells(
        &element(C4Shape::Cylinder, Rect::new(0.0, 0.0, 240.0, 160.0)).view(),
        C4Shape::Cylinder,
        (0.0, 0.0),
        "1",
        "#000000",
        LineWeight::Medium,
    );
    assert!(cylinder[0].contains("shape=cylinder3"));
}

#[test]
fn a_robot_keeps_its_name_and_figure_in_drawio() {
    let cells = |shape| {
        let rect = Rect::new(0.0, 0.0, 240.0, 160.0);
        let e = element(shape, rect);
        drawio_cells(
            &e.view(),
            shape,
            (0.0, 0.0),
            "1",
            "#000000",
            LineWeight::Medium,
        )
    };
    let (person, robot) = (cells(C4Shape::Person), cells(C4Shape::Robot));
    // Its box, with its name, and its circle, holding a bot.
    assert_eq!(robot.len(), 3);
    assert!(robot[1].contains(r#"id="e-box" value="&lt;b&gt;Backend"#));
    assert_eq!(robot[1], person[1]);
    assert!(robot[2].contains(r#"id="e-figure""#) && robot[2].contains(ROBOT_STENCIL));
    assert!(!robot[2].contains(PERSON_STENCIL));
}
