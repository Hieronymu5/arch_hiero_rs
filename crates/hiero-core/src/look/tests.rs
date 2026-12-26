use super::*;
use crate::arrow_labels::{Align, Vertical, label_placement, label_text_position};
use crate::export::svg::scene_to_svg;
use crate::figures::PhysicalFigure;
use crate::geometry::Point;
use crate::model::ArrowPayload;
use crate::text::EstimateText;

/// Whether any line drawn for `arrows` hops over another.
fn any_bridge(arrows: &[ArrowLook]) -> bool {
    draw_arrows(
        &[],
        arrows,
        &EstimateText,
        &DiagramColors::default(),
        LineWeight::Medium,
    )
    .iter()
    .any(|n| matches!(n, Node::Path { d, .. } if d.contains(" A6 6")))
}

#[test]
fn arrows_of_one_kind_branching_from_one_element_dont_jump_each_other() {
    let line = |from: (f64, f64), to: (f64, f64), id: &str, source: &str, kind: &str| {
        let (from, to) = (Point::new(from.0, from.1), Point::new(to.0, to.1));
        ArrowLook {
            from,
            to,
            join: Some(ArrowJoin::new(
                &id.into(),
                &source.into(),
                &format!("{id}-target").as_str().into(),
                kind,
            )),
            ..ArrowLook::default()
        }
    };
    let across = |source, kind| line((0.0, 100.0), (200.0, 100.0), "a", source, kind);
    let down = line((100.0, 0.0), (100.0, 200.0), "b", "hub", "composition");
    assert!(!any_bridge(&[across("hub", "composition"), down.clone()]));
    assert!(any_bridge(&[across("hub", "serving"), down.clone()]));
    assert!(any_bridge(&[across("other", "composition"), down.clone()]));
    // One that ends on the other's line doesn't jump it either.
    let mut onto = across("other", "serving");
    onto.join.as_mut().unwrap().target = "b".into();
    assert!(!any_bridge(&[onto, down.clone()]));
    // Without a join, an arrow jumps every arrow it crosses.
    let plain = ArrowLook {
        join: None,
        ..across("hub", "composition")
    };
    assert!(any_bridge(&[plain, down]));
}

#[test]
fn long_arrow_text_wraps_onto_lines_running_away_from_the_arrow() {
    let text = "Checklist, itinerary, and clothing advice for the trip";
    let drawn = |to: Point| {
        let look = ArrowLook {
            from: Point::new(0.0, 0.0),
            to,
            label: Some(text.into()),
            ..ArrowLook::default()
        };
        let nodes = draw_arrows(
            &[],
            std::slice::from_ref(&look),
            &EstimateText,
            &DiagramColors::default(),
            LineWeight::Medium,
        );
        let lines: Vec<(String, f64)> = nodes
            .into_iter()
            .filter_map(|n| match n {
                Node::Text { text, at, .. } => Some((text, at.y)),
                _ => None,
            })
            .collect();
        (lines, look.text_rects(&EstimateText)[0].1)
    };
    // Down from text hanging below the start of a line going down.
    let (down, _) = drawn(Point::new(0.0, 300.0));
    assert!(down.len() > 1);
    let joined: Vec<&str> = down.iter().map(|(t, _)| t.as_str()).collect();
    assert_eq!(joined.join(" "), text);
    assert!((down[1].1 - down[0].1 - ARROW_LABEL_LINE_HEIGHT).abs() < 1e-9);
    // Up from text above a line going right: the last line is nearest it, where one line
    // would be, and the box found for it covers every line.
    let (right, rect) = drawn(Point::new(300.0, 0.0));
    let last = right.last().unwrap().1;
    assert!(last < 0.0 && last > -10.0);
    assert!(right.windows(2).all(|w| w[1].1 > w[0].1));
    assert!(rect.y < right[0].1 - 8.0 && rect.bottom() > last);
}

#[test]
fn an_arrows_texts_are_found_where_they_are_drawn() {
    let look = ArrowLook {
        from: Point::new(0.0, 0.0),
        to: Point::new(300.0, 0.0),
        label: Some("Build".into()),
        connector: Some(("API".into(), Rect::new(250.0, -10.0, 40.0, 20.0))),
        caption: Some(Caption::new(Some("Reads"), None)),
        ..ArrowLook::default()
    };
    let rects = look.text_rects(&EstimateText);
    let kinds: Vec<ArrowText> = rects.iter().map(|(k, _)| *k).collect();
    assert_eq!(
        kinds,
        [
            ArrowText::Label,
            ArrowText::Connector,
            ArrowText::Description
        ]
    );
    // The text is drawn above the line, starting near its start.
    let label = rects[0].1;
    let (at, _) = label_text_position(label_placement(look.from, look.to), ARROW_LABEL_SIZE);
    assert!(label.contains_point(Point::new(at.x + 5.0, at.y - 4.0)));
    assert!(label.bottom() <= 0.0);
    // The caption is centred on the middle.
    assert!(rects[2].1.contains_point(Point::new(150.0, 0.0)));
}

#[test]
fn moved_text_and_captions_sit_along_the_line() {
    use crate::arrow_labels::label_placement_along;
    use crate::arrow_path::{position_along_polyline, tangent_along_polyline};
    let p = Point::new;
    let look = ArrowLook {
        from: p(0.0, 0.0),
        to: p(300.0, 0.0),
        label: Some("Build".into()),
        caption: Some(Caption::new(Some("Reads"), None)),
        label_position: Some(25),
        ..ArrowLook::default()
    };
    // A quarter of the way along: the caption centred there, the text centred above it.
    assert_eq!(look.caption_at(), p(75.0, 0.0));
    let place = look.label_place();
    assert_eq!(
        (place.anchor, place.align, place.vertical),
        (p(75.0, -6.0), Align::Middle, Vertical::Bottom)
    );
    let rects = look.label_rects(&EstimateText);
    assert!(rects.iter().all(|(part, _)| *part == LabelPart::Label));
    assert!(rects[0].1.contains_point(p(75.0, -10.0)), "{rects:?}");
    assert!(rects[1].1.contains_point(p(75.0, 0.0)), "{rects:?}");
    // Unmoved, the text is beside the start and the caption on the middle.
    let unmoved = ArrowLook {
        label_position: None,
        ..look
    };
    assert_eq!(unmoved.caption_at(), p(150.0, 0.0));
    assert_eq!(unmoved.label_place().align, Align::Start);
    // Below a line going left; right of one going down; left of one going up.
    let left = label_placement_along(&[p(300.0, 0.0), p(0.0, 0.0)], 50.0);
    assert_eq!((left.anchor, left.vertical), (p(150.0, 6.0), Vertical::Top));
    let down = label_placement_along(&[p(0.0, 0.0), p(0.0, 200.0)], 50.0);
    assert_eq!((down.anchor, down.align), (p(6.0, 100.0), Align::Start));
    let up = label_placement_along(&[p(0.0, 200.0), p(0.0, 0.0)], 50.0);
    assert_eq!((up.anchor, up.align), (p(-6.0, 100.0), Align::End));
    // Along a bent line, it turns with it.
    let bent = [p(0.0, 0.0), p(100.0, 0.0), p(100.0, 100.0)];
    assert_eq!(tangent_along_polyline(&bent, 0.25), p(1.0, 0.0));
    assert_eq!(tangent_along_polyline(&bent, 0.75), p(0.0, 1.0));
    // Dragged, a label goes to the nearest point on the line, kept off its ends.
    assert_eq!(position_along_polyline(&bent, p(100.0, 40.0)), 70);
    assert_eq!(position_along_polyline(&bent, p(-50.0, 0.0)), 5);
    assert_eq!(position_along_polyline(&bent, p(100.0, 400.0)), 95);
}

#[test]
fn a_caption_over_twenty_characters_is_split_evenly() {
    let lines = |t: &str| Caption::new(Some(t), None).lines;
    assert_eq!(lines("Views balances using"), ["Views balances using"]);
    assert_eq!(
        lines("Sends e-mails to customers"),
        ["Sends e-mails", "to customers"]
    );
    assert_eq!(
        lines("Reads from and writes to the main customer database"),
        ["Reads from and", "writes to the main", "customer database"]
    );
    assert_eq!(
        lines("Uses\nhttps://example.com/a-very-long-path"),
        ["Uses", "https://example.com/a-very-long-path"]
    );
    assert!(Caption::new(Some("  "), Some("SQL")).lines.is_empty());
}

fn element(shape: Shape, rect: Rect) -> LookElement {
    LookElement {
        id: "e".into(),
        parent_id: None,
        label: "Customer Portal".into(),
        description: Some("Self-service website".into()),
        look: Look::new(shape),
        rect,
    }
}

#[test]
fn boxes_centre_their_text() {
    let nodes = draw_element(
        &element(Shape::Box, Rect::new(40.0, 40.0, 200.0, 100.0)),
        &EstimateText,
        &DiagramColors::default(),
        LineWeight::Thick,
    );
    let svg_scene = Scene {
        nodes,
        bounds: Rect::new(40.0, 40.0, 200.0, 100.0),
        text_color: TEXT.into(),
        marker_color: "#0066cc".into(),
        background: BACKGROUND.into(),
    };
    let svg = scene_to_svg("t", &svg_scene);
    assert!(svg.contains(r##"<rect x="40" y="40" width="200" height="100" rx="6" fill="#ffffff" stroke="#1e1e1e" stroke-width="2"/>"##));
    // Name on one line (15 chars × 8.8 = 132 ≤ 180), description under it.
    assert!(svg.contains(r#"<text x="140" y="85.3" text-anchor="middle" font-size="16" font-weight="700">Customer Portal</text>"#));
    assert!(svg.contains(r#"font-size="13" font-weight="400">Self-service website</text>"#));
}

/// The y of the first `<text>` at `x` in `svg`, and its font size.
fn text_at(svg: &str, x: &str) -> (f64, String) {
    let prefix = format!(r#"<text x="{x}" y=""#);
    let start = svg.find(&prefix).expect("text at x") + prefix.len();
    let rest = &svg[start..];
    let y = rest[..rest.find('"').unwrap()].parse().unwrap();
    let size = &rest[rest.find(r#"font-size=""#).unwrap() + 11..];
    (y, size[..size.find('"').unwrap()].to_owned())
}

#[test]
fn a_name_can_have_its_own_size_and_sit_along_a_containers_bottom() {
    let draw = |e: &LookElement| {
        let nodes = draw_element(
            e,
            &EstimateText,
            &DiagramColors::default(),
            LineWeight::Thick,
        );
        scene_to_svg(
            "t",
            &Scene {
                nodes,
                bounds: e.rect,
                text_color: TEXT.into(),
                marker_color: "#0066cc".into(),
                background: BACKGROUND.into(),
            },
        )
    };
    let mut domain = element(Shape::Container, Rect::new(0.0, 0.0, 400.0, 300.0));
    domain.description = None;
    let (top, size) = text_at(&draw(&domain), "200");
    assert!(top < 40.0);
    assert_eq!(size, "20");
    domain.look.name_at = NameAt::BottomCenter;
    domain.look.name_size = Some(24.0);
    let (bottom, size) = text_at(&draw(&domain), "200");
    // Centred, a 31 px line above the 8 px under it.
    assert!((265.0..292.0).contains(&bottom), "{bottom}");
    assert_eq!(size, "24");
    let mut process = element(Shape::Box, Rect::new(0.0, 0.0, 200.0, 60.0));
    process.description = None;
    process.look.name_size = Some(12.0);
    assert_eq!(text_at(&draw(&process), "100").1, "12");
}

#[test]
fn a_containers_description_sits_under_its_name() {
    let svg = |e: &LookElement| {
        let nodes = draw_element(
            e,
            &EstimateText,
            &DiagramColors::default(),
            LineWeight::Thick,
        );
        scene_to_svg(
            "t",
            &Scene {
                nodes,
                bounds: e.rect,
                text_color: TEXT.into(),
                marker_color: "#0066cc".into(),
                background: BACKGROUND.into(),
            },
        )
    };
    let mut domain = element(Shape::Container, Rect::new(0.0, 0.0, 400.0, 300.0));
    domain.label = "Sales".into();
    // Wrapped to three lines at most, in a smaller font when it needs more, never cut.
    domain.description = Some("Orders\n\nB".into());
    let top = svg(&domain);
    assert!(top.contains(r#"<text x="200" y="27" text-anchor="middle" font-size="20" font-weight="700">Sales</text>"#), "{top}");
    assert!(top.contains(r#"<text x="200" y="48.4" text-anchor="middle" font-size="13" font-weight="400">Orders</text>"#));
    assert!(top.contains(
        r#"<text x="200" y="65.4" text-anchor="middle" font-size="13" font-weight="400">B</text>"#
    ));
    // 40 words take four lines down to 11 px across the 380 px inside, and three at 10 px.
    domain.description = Some("word ".repeat(40));
    let small = svg(&domain);
    assert_eq!(
        small
            .matches(r#"font-size="10" font-weight="400">word"#)
            .count(),
        3,
        "{small}"
    );
    assert!(!small.contains('…'));
    assert_eq!(small.matches("word").count(), 40);
    // Along the bottom, the description is under the name, above the bottom edge.
    domain.look.name_at = NameAt::BottomCenter;
    domain.description = Some("Orders".into());
    let bottom = svg(&domain);
    let name = bottom.find(">Sales<").unwrap();
    let description = bottom.find(">Orders<").unwrap();
    assert!(name < description);
    let (name_y, _) = text_at(&bottom, "200");
    assert!((240.0..275.0).contains(&name_y), "{name_y}");
}

#[test]
fn every_element_line_is_as_wide_as_the_weight_but_arrows_are_not() {
    let mut domain = element(Shape::Container, Rect::new(0.0, 0.0, 400.0, 300.0));
    domain.description = None;
    let app = element(Shape::Box, Rect::new(40.0, 60.0, 200.0, 100.0));
    let arrows = [ArrowLook {
        from: Point::new(100.0, 200.0),
        to: Point::new(300.0, 200.0),
        connector: Some(("API".into(), Rect::new(268.0, 190.0, 32.0, 20.0))),
        tag: Some(ArrowTag {
            label: "HTTPS:443".into(),
            rect: Rect::new(150.0, 190.0, 60.0, 20.0),
            fill: "#eeeeee".into(),
            text_color: "#000000".into(),
            border: Some("#333333".into()),
            font_size: None,
            font_weight: None,
            border_width: None,
        }),
        ..ArrowLook::default()
    }];
    for (weight, width) in [
        (LineWeight::Thin, "1"),
        (LineWeight::Medium, "1.5"),
        (LineWeight::Thick, "2"),
    ] {
        let svg = scene_to_svg(
            "t",
            &draw_diagram(
                &[domain.clone(), app.clone()],
                &arrows,
                &EstimateText,
                &DiagramColors::default(),
                weight,
            ),
        );
        // The container, the box, and the box and tag on the arrow.
        for paint in [
            r##"fill="#f5f5f5" stroke="#1e1e1e""##,
            r##"fill="#ffffff" stroke="#1e1e1e""##,
            r##"fill="#cfd4da" stroke="#1e1e1e""##,
            r##"fill="#eeeeee" stroke="#333333""##,
        ] {
            let drawn = format!(r#"{paint} stroke-width="{width}""#);
            assert!(svg.contains(&drawn), "{drawn}");
        }
        assert!(svg.contains(r##"stroke="#333333" stroke-width="2""##));
    }
}

#[test]
fn descriptions_keep_their_line_breaks() {
    let mut e = element(Shape::Box, Rect::new(40.0, 40.0, 200.0, 140.0));
    e.description = Some("Leads\nAccounts".into());
    let scene = draw_diagram(
        &[e],
        &[],
        &EstimateText,
        &DiagramColors::default(),
        LineWeight::Thick,
    );
    let svg = scene_to_svg("t", &scene);
    // Each line of the description on a line of its own, though both would fit on one.
    assert!(svg.contains(r#"font-size="13" font-weight="400">Leads</text>"#));
    assert!(svg.contains(r#"font-size="13" font-weight="400">Accounts</text>"#));
}

#[test]
fn a_payload_icon_goes_beside_an_arrows_start_opposite_its_text() {
    let arrows = [ArrowLook {
        from: Point::new(0.0, 0.0),
        to: Point::new(200.0, 0.0),
        label: Some("Invoice".into()),
        payload: ArrowPayload::Email,
        ..ArrowLook::default()
    }];
    let scene = draw_diagram(
        &[],
        &arrows,
        &EstimateText,
        &DiagramColors::default(),
        LineWeight::Thin,
    );
    let svg = scene_to_svg("t", &scene);
    // Below a line going right, as the text is above it, filled white.
    let at = svg.find(r#"d="M3 5H19V16H3Z""#).expect("an envelope");
    let tag = &svg[svg[..at].rfind('<').unwrap()..at + svg[at..].find('>').unwrap()];
    assert!(tag.contains(r##"fill="#ffffff""##), "{tag}");
    let at = svg.find(r#"d="M3 5L11 11.6L19 5""#).expect("a flap");
    let tag = &svg[svg[..at].rfind('<').unwrap()..at + svg[at..].find('>').unwrap()];
    assert!(tag.contains(r#"fill="none""#), "{tag}");
}

#[test]
fn arrows_get_heads_labels_and_boxes() {
    let arrows = [ArrowLook {
        from: Point::new(100.0, 50.0),
        to: Point::new(300.0, 50.0),
        label: Some("Orders".into()),
        bidirectional: true,
        transformation: Some(("Map".into(), Rect::new(184.0, 40.0, 32.0, 20.0))),
        ..ArrowLook::default()
    }];
    let scene = draw_diagram(
        &[],
        &arrows,
        &EstimateText,
        &DiagramColors::default(),
        LineWeight::Thick,
    );
    let svg = scene_to_svg("t", &scene);
    assert!(svg.contains(r##"<line x1="100" y1="50" x2="300" y2="50" stroke="#333333" stroke-width="2" marker-end="url(#arrowhead)"/>"##));
    assert!(svg.contains(r#"marker-end="url(#return-arrowhead)""#));
    assert!(svg.contains(r##"stroke="#ffffff" stroke-width="3" stroke-linejoin="round" paint-order="stroke">Orders</text>"##));
    assert!(svg.contains(">Map</text>"));
}

#[test]
fn two_headed_arrows_have_a_full_head_at_each_end() {
    let arrows = [ArrowLook {
        from: Point::new(100.0, 50.0),
        to: Point::new(300.0, 50.0),
        two_heads: true,
        ..ArrowLook::default()
    }];
    let scene = draw_diagram(
        &[],
        &arrows,
        &EstimateText,
        &DiagramColors::default(),
        LineWeight::Thick,
    );
    let svg = scene_to_svg("t", &scene);
    assert!(svg.contains(r#"<line x1="200" y1="50" x2="300" y2="50""#));
    assert!(svg.contains(r#"<line x1="200" y1="50" x2="100" y2="50""#));
    assert_eq!(svg.matches(r#"marker-end="url(#arrowhead)""#).count(), 2);
    assert!(!svg.contains("url(#return-arrowhead)"));
}

#[test]
fn actors_stay_put_when_their_name_takes_two_lines() {
    let area = Rect::new(40.0, 40.0, 120.0, 80.0);
    let svg_of = |label: &str| {
        let mut e = element(Shape::Actor, area);
        e.label = label.into();
        let scene = draw_diagram(
            &[e],
            &[],
            &EstimateText,
            &DiagramColors::default(),
            LineWeight::Thick,
        );
        scene_to_svg("t", &scene)
    };
    // The figure starts 5px down the area, whatever the name's length.
    for label in ["Rep", "Customer Service Representative"] {
        assert!(
            svg_of(label).contains(r#"<g transform="translate(76 45)""#),
            "{label}"
        );
    }
    // A name on one line ends inside the area, one on two lines below it.
    let bottom = |label| component_name_bottom(area, label, Shape::Actor, &EstimateText);
    assert_eq!(bottom("Rep"), 115.0);
    assert_eq!(bottom("Customer Service Representative"), 135.0);
    // A database sits at the very top.
    assert_eq!(
        component_name_bottom(area, "Orders", Shape::Database, &EstimateText),
        110.0
    );
}

#[test]
fn a_group_of_actors_stands_where_one_does_as_tall_as_one() {
    let area = Rect::new(40.0, 40.0, 120.0, 80.0);
    let svg_of = |agent: bool, group: bool| {
        let mut e = element(Shape::Actor, area);
        e.label = "Sales".into();
        e.look.agent = agent;
        e.look.group = group;
        let scene = draw_diagram(
            &[e],
            &[],
            &EstimateText,
            &DiagramColors::default(),
            LineWeight::Thick,
        );
        scene_to_svg("t", &scene)
    };
    let one = svg_of(false, false);
    let people = svg_of(false, true);
    // In the same place as one, with its name in the same place too.
    assert!(people.contains(r#"<g transform="translate(76 45)""#));
    let name = |svg: &str| svg[svg.find(">Sales<").unwrap() - 60..].to_owned();
    assert_eq!(name(&one), name(&people));
    // Three heads, the back left one scaled by 46/56 and centred on one actor.
    assert_eq!(one.matches("<circle").count(), 1);
    assert_eq!(people.matches("<circle").count(), 3);
    assert!(people.contains(r#"<circle cx="10.86" cy="9.86" r="8.21""#));
    // The front one's shoulders reach as low as one actor's.
    assert!(people.contains("M7.57 45.18 A16.43 16.43 0 0 1 40.43 45.18 Z"));
    // Three bots: a head and a body each, and an antenna.
    let bots = svg_of(true, true);
    let bot = svg_of(true, false);
    assert_eq!(
        bots.matches("<rect").count(),
        bot.matches("<rect").count() + 4
    );
    assert_eq!(bots.matches("<line").count(), 3);
    assert_eq!(bots.matches("<circle").count(), 3);
}

#[test]
fn physical_figures_have_names_with_no_background() {
    let mut e = element(
        Shape::Physical(PhysicalFigure::DatabaseCylinder),
        Rect::new(40.0, 40.0, 120.0, 100.0),
    );
    e.label = "Orders".into();
    e.look.figure_text = Some("PSQL".into());
    let scene = draw_diagram(
        std::slice::from_ref(&e),
        &[],
        &EstimateText,
        &DiagramColors::default(),
        LineWeight::Thick,
    );
    let svg = scene_to_svg("t", &scene);
    assert!(svg.contains(r#"<g transform="translate(76 40)""#));
    assert!(svg.contains(">PSQL</text>"));
    // The figure is drawn in its group; there's no box behind the name.
    assert!(!scene.nodes.iter().any(|n| matches!(n, Node::Rect { .. })));
}

#[test]
fn the_link_mark_sits_in_the_top_right_corner() {
    let Node::Group {
        translate, paint, ..
    } = link_mark(
        link_mark_corner(Rect::new(100.0, 50.0, 200.0, 80.0)),
        "#fff",
        false,
    )
    else {
        panic!("a group")
    };
    assert_eq!(translate, Some(Point::new(282.0, 56.0)));
    assert_eq!(paint.stroke.as_deref(), Some("#fff"));
    assert_eq!(paint.fill.as_deref(), Some("none"));
    assert_eq!(paint.stroke_width, Some(LINK_MARK_WIDTH));
}

#[test]
fn a_bold_link_mark_has_thicker_lines() {
    let Node::Group { paint, .. } = link_mark(Point::new(0.0, 0.0), "#fff", true) else {
        panic!("a group")
    };
    assert_eq!(paint.stroke_width, Some(LINK_MARK_BOLD_WIDTH));
}
