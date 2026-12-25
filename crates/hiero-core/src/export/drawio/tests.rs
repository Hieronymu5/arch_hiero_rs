use super::*;
use crate::look::Look;

#[test]
fn arrow_text_keeps_the_lines_it_was_wrapped_onto() {
    let elements = [
        element("a", None, Shape::Box, Rect::new(0.0, 0.0, 200.0, 100.0)),
        element("b", None, Shape::Box, Rect::new(600.0, 0.0, 200.0, 100.0)),
    ];
    let arrows = vec![DrawioArrow {
        id: "c".into(),
        source_id: "a".into(),
        target_id: "b".into(),
        label_lines: vec!["Sends the orders".into(), "to <billing>".into()],
        look: ArrowLook {
            from: Point::new(200.0, 50.0),
            to: Point::new(600.0, 50.0),
            label: Some("Sends the orders to <billing>".into()),
            ..ArrowLook::default()
        },
    }];
    let xml = diagram_to_drawio(
        "T",
        &elements,
        &arrows,
        None,
        None,
        &DiagramColors::default(),
        LineWeight::Thin,
    );
    // A line break between the lines, and each line's own text escaped within it.
    assert!(
        xml.contains(r#"value="Sends the orders&lt;br&gt;to &amp;lt;billing&amp;gt;""#),
        "{xml}"
    );
}

#[test]
fn figures_details_take_their_border_colour() {
    use std::io::Read as _;
    let stencil = physical_figure_stencil(
        PhysicalFigure::LoadBalancer,
        Some("#000000"),
        Some("#9c3530"),
    );
    let packed = base64::decode(&stencil).unwrap();
    let mut xml = String::new();
    flate2::read::DeflateDecoder::new(packed.as_slice())
        .read_to_string(&mut xml)
        .unwrap();
    assert!(xml.contains("%239c3530"));
    assert!(!xml.contains("%23000000"));
    // A figure with no details, or no border, keeps its stencil.
    assert_eq!(
        physical_figure_stencil(PhysicalFigure::User, None, Some("#9c3530")),
        USER_STENCIL
    );
    assert_eq!(
        physical_figure_stencil(PhysicalFigure::Server, Some("#ffffff"), None),
        SERVER_STENCIL_WHITE
    );
}

fn element(id: &str, parent: Option<&str>, shape: Shape, rect: Rect) -> LookElement {
    LookElement {
        id: id.into(),
        parent_id: parent.map(Into::into),
        label: format!("{id} & co"),
        description: None,
        look: Look::new(shape),
        rect,
    }
}

#[test]
fn writes_containers_children_and_attached_arrows() {
    let elements = vec![
        element(
            "d",
            None,
            Shape::Container,
            Rect::new(40.0, 40.0, 480.0, 180.0),
        ),
        element(
            "a",
            Some("d"),
            Shape::Box,
            Rect::new(60.0, 80.0, 200.0, 100.0),
        ),
        element("b", None, Shape::Box, Rect::new(600.0, 80.0, 200.0, 100.0)),
    ];
    let arrows = vec![DrawioArrow {
        id: "c".into(),
        source_id: "a".into(),
        target_id: "b".into(),
        label_lines: Vec::new(),
        look: ArrowLook {
            from: Point::new(260.0, 130.0),
            to: Point::new(568.0, 130.0),
            label: Some("Orders".into()),
            connector: Some(("API".into(), Rect::new(568.0, 120.0, 32.0, 20.0))),
            ..ArrowLook::default()
        },
    }];
    let heading = Heading {
        name: "Overview".into(),
        description: Some("All of it".into()),
    };
    let xml = diagram_to_drawio(
        "T",
        &elements,
        &arrows,
        Some(&heading),
        None,
        &DiagramColors::default(),
        LineWeight::Thick,
    );
    assert!(xml.starts_with(r#"<mxfile host="ArchHiero" type="device">"#));
    // The child is placed relative to its container.
    assert!(xml.contains(r#"id="a" value="&lt;b&gt;a &amp;amp; co&lt;/b&gt;""#));
    assert!(xml.contains(r#"parent="d">"#));
    assert!(xml.contains(r#"x="20" y="40" width="200" height="100""#));
    // The arrow ends at its connector box.
    assert!(xml.contains(r#"source="a" target="c-connector""#));
    assert!(xml.contains("exitX=1;exitY=0;exitDx=0;exitDy=50"));
    assert!(xml.contains(r#"id="archhiero-heading""#));
    // The drawing sits below the heading: 40 + 48 + 20.
    assert!(
        xml.contains(r#"id="d" value="d &amp;amp; co""#)
            || xml.contains(r#"id="d" value="d &amp; co""#)
    );
    assert!(xml.contains(r#"x="40" y="108" width="480" height="180""#));
}

#[test]
fn labels_moved_along_an_arrow_stay_there() {
    use crate::look::{ArrowTag, Caption};
    let elements = [
        element("a", None, Shape::Box, Rect::new(0.0, 0.0, 200.0, 100.0)),
        element("b", None, Shape::Box, Rect::new(600.0, 0.0, 200.0, 100.0)),
    ];
    let arrow = |id: &str, look: ArrowLook| DrawioArrow {
        id: id.into(),
        source_id: "a".into(),
        target_id: "b".into(),
        label_lines: Vec::new(),
        look: ArrowLook {
            from: Point::new(200.0, 50.0),
            to: Point::new(600.0, 50.0),
            ..look
        },
    };
    let tag = ArrowTag {
        rect: Rect::new(290.0, 43.0, 20.0, 14.0),
        label: "TCP:1".into(),
        fill: "#ffffff".into(),
        text_color: "#000000".into(),
        border: None,
        font_size: None,
        font_weight: None,
        border_width: None,
    };
    let arrows = vec![
        arrow(
            "text",
            ArrowLook {
                label: Some("Sends".into()),
                label_position: Some(75),
                ..ArrowLook::default()
            },
        ),
        arrow(
            "caption",
            ArrowLook {
                caption: Some(Caption::new(Some("Reads"), None)),
                label_position: Some(25),
                ..ArrowLook::default()
            },
        ),
        arrow(
            "boxes",
            ArrowLook {
                transformation: Some(("Map".into(), Rect::new(0.0, 0.0, 40.0, 20.0))),
                transformation_position: Some(10),
                tag: Some(tag),
                label_position: Some(90),
                ..ArrowLook::default()
            },
        ),
    ];
    let xml = diagram_to_drawio(
        "T",
        &elements,
        &arrows,
        None,
        None,
        &DiagramColors::default(),
        LineWeight::Thin,
    );
    let cell = |id: &str| {
        let start = xml.find(&format!(r#"<mxCell id="{id}""#)).unwrap();
        xml[start..start + xml[start..].find("</mxCell>").unwrap()].to_owned()
    };
    // Text three quarters along, x 0.5, centred 6 above the line.
    let text = cell("text");
    assert!(text.contains("align=center"), "{text}");
    assert!(
        text.contains(
            r#"<mxGeometry x="0.5" relative="1" as="geometry"><mxPoint x="0" y="-6" as="offset" />"#
        ),
        "{text}"
    );
    // A caption a quarter along, where draw.io puts the edge's label.
    assert!(
        cell("caption").contains(r#"<mxGeometry x="-0.5" relative="1" as="geometry" />"#),
        "{xml}"
    );
    // A box and a tag, each where it was moved to.
    assert!(
        cell("boxes-transformation").contains(r#"<mxGeometry x="-0.8" "#),
        "{xml}"
    );
    assert!(
        cell("boxes-tag").contains(r#"<mxGeometry x="0.8" "#),
        "{xml}"
    );
}

#[test]
fn puts_a_connector_box_on_the_line_the_arrow_going_on_through_it() {
    let elements = [
        element("a", None, Shape::Box, Rect::new(100.0, 120.0, 200.0, 100.0)),
        element("b", None, Shape::Box, Rect::new(600.0, 120.0, 200.0, 100.0)),
    ];
    // A third of the way along the arrow, from 300,170 to 600,170, at 400,170.
    let arrows = vec![DrawioArrow {
        id: "c1".into(),
        source_id: "a".into(),
        target_id: "b".into(),
        label_lines: Vec::new(),
        look: ArrowLook {
            from: Point::new(300.0, 170.0),
            to: Point::new(600.0, 170.0),
            connector: Some(("API".into(), Rect::new(368.0, 160.0, 32.0, 20.0))),
            connector_along: Some(1.0 / 3.0),
            ..ArrowLook::default()
        },
    }];
    let xml = diagram_to_drawio(
        "T",
        &elements,
        &arrows,
        None,
        None,
        &DiagramColors::default(),
        LineWeight::Thin,
    );
    let edge = xml.find(r#"<mxCell id="c1""#).unwrap();
    let start = xml.find(r#"<mxCell id="c1-connector""#).unwrap();
    // A child of the arrow, after it, so it's drawn over the line and moves with it.
    assert!(edge < start, "{xml}");
    let box_cell = &xml[start..start + xml[start..].find("</mxCell>").unwrap()];
    assert!(box_cell.contains(r#"parent="c1""#), "{box_cell}");
    assert!(box_cell.contains("connectable=0"), "{box_cell}");
    assert!(
            box_cell.contains(r#"<mxGeometry x="-0.3333" width="32" height="20" relative="1" as="geometry"><mxPoint x="-32" y="-10" as="offset" />"#),
            "{box_cell}"
        );
    // The arrow goes on to its target.
    assert!(xml.contains(r#"source="a" target="b""#), "{xml}");
}

#[test]
fn names_keep_their_own_size_and_a_domains_can_sit_along_its_bottom() {
    let mut domain = element(
        "d",
        None,
        Shape::Container,
        Rect::new(40.0, 40.0, 480.0, 180.0),
    );
    domain.look.name_at = NameAt::BottomCenter;
    domain.look.name_size = Some(24.0);
    let mut process = element("p", None, Shape::Box, Rect::new(600.0, 40.0, 140.0, 40.0));
    process.look.name_size = Some(12.0);
    let xml = diagram_to_drawio(
        "T",
        &[domain, process],
        &[],
        None,
        None,
        &DiagramColors::default(),
        LineWeight::Thick,
    );
    assert!(xml.contains("verticalAlign=bottom;fontStyle=1;fontSize=24"));
    // Centred, not in the corner as a zone's name is.
    assert!(!xml.contains("align=left"));
    assert!(xml.contains("fontSize=12"));
}

#[test]
fn attaches_a_payload_icon_to_an_arrow_an_envelope_or_a_page() {
    let elements = vec![
        element("a", None, Shape::Box, Rect::new(40.0, 40.0, 200.0, 100.0)),
        element("b", None, Shape::Box, Rect::new(400.0, 40.0, 200.0, 100.0)),
    ];
    let xml_with = |payload| {
        let arrows = vec![DrawioArrow {
            id: "c1".into(),
            source_id: "a".into(),
            target_id: "b".into(),
            label_lines: Vec::new(),
            look: ArrowLook {
                from: Point::new(240.0, 90.0),
                to: Point::new(400.0, 90.0),
                payload,
                ..ArrowLook::default()
            },
        }];
        diagram_to_drawio(
            "T",
            &elements,
            &arrows,
            None,
            None,
            &DiagramColors::default(),
            LineWeight::Thin,
        )
    };
    let xml = xml_with(ArrowPayload::Email);
    let cell = xml
        .lines()
        .skip_while(|l| !l.contains(r#"id="c1-payload""#))
        .take(2)
        .collect::<String>();
    // A child of the connector, so it moves with it in draw.io.
    assert!(cell.contains(r#"connectable="0" parent="c1""#), "{cell}");
    assert!(cell.contains("shape=message"), "{cell}");
    // Its top-left corner: 3px along and 5px below the start of a line going right.
    assert!(
        cell.contains(r#"<mxPoint x="3" y="5" as="offset" />"#),
        "{cell}"
    );
    // A page with a folded corner and three lines of text, as in the editor.
    let file = xml_with(ArrowPayload::File);
    let style = file
        .split("shape=stencil(")
        .nth(1)
        .and_then(|rest| rest.split(')').next())
        .expect("a stencil");
    let packed = base64::decode(style).unwrap();
    let mut encoded = String::new();
    std::io::Read::read_to_string(
        &mut flate2::read::DeflateDecoder::new(packed.as_slice()),
        &mut encoded,
    )
    .unwrap();
    let shape = encoded
        .replace("%3C", "<")
        .replace("%3E", ">")
        .replace("%22", "\"")
        .replace("%3D", "=")
        .replace("%2F", "/")
        .replace("%20", " ");
    assert_eq!(shape.matches("<path>").count(), 5, "{shape}");
    for y in ["7.5", "10.5", "12.75"] {
        assert!(
            shape.contains(&format!(
                r#"<move x="2.5" y="{y}"/><line x="9.5" y="{y}"/>"#
            )),
            "{shape}"
        );
    }
    assert!(!xml_with(ArrowPayload::None).contains("-payload"));
}

#[test]
fn turns_on_page_view_with_one_page_fitting_the_drawing_and_its_margin() {
    let a = element("a", None, Shape::Box, Rect::new(100.0, 100.0, 200.0, 100.0));
    let b = element("b", None, Shape::Box, Rect::new(780.0, 400.0, 120.0, 80.0));
    let xml = |elements: &[LookElement], heading: Option<&Heading>| {
        diagram_to_drawio(
            "Page",
            elements,
            &[],
            heading,
            None,
            &DiagramColors::default(),
            LineWeight::Thin,
        )
    };
    // 100..900 by 100..480, with 40px all round.
    assert!(
        xml(&[a.clone(), b], None)
            .contains(r#"page="1" pageScale="1" pageWidth="880" pageHeight="460""#)
    );
    // 200px of drawing, under a heading at least 400px wide: 28 + 20 + 100 high.
    let heading = Heading {
        name: "Page".into(),
        description: None,
    };
    assert!(xml(&[a], Some(&heading)).contains(r#"pageWidth="480" pageHeight="228""#));
}

#[test]
fn pages_link_elements_to_the_pages_of_their_diagrams() {
    let page = |id: &str, title: &str, links: Vec<(ElementId, String)>| DrawioPage {
        id: id.into(),
        file: wrap(
            title,
            Size::default(),
            &[cell(
                "e1",
                "Web &amp; API",
                "rounded=1;",
                "1",
                r#"x="0" y="0""#,
            )],
        ),
        links,
    };
    let xml = combine_pages(&[
        page(FIRST_PAGE_ID, "Overview", vec![("e1".into(), "d2".into())]),
        page("d2", "Detail", Vec::new()),
    ]);
    assert_eq!(xml.matches("<mxfile ").count(), 1);
    assert!(xml.contains(r#"<diagram id="archhiero-diagram" name="Overview">"#));
    assert!(xml.contains(r#"<diagram id="d2" name="Detail">"#));
    assert_eq!(xml.matches("<UserObject ").count(), 1);
    assert!(xml.contains(r#"<UserObject id="e1" label="Web &amp; API" link="data:page/id,d2">"#));
    assert!(!xml.contains("&lt;a "));
    assert!(xml.contains(r#"<mxCell style="rounded=1;" vertex="1" parent="1">"#));
    assert!(xml.trim_end().ends_with("</mxfile>"));
}

#[test]
fn keeps_the_line_breaks_in_a_description() {
    let mut crm = element("a", None, Shape::Box, Rect::new(40.0, 40.0, 200.0, 100.0));
    crm.description = Some("Leads\nAccounts & more\n".into());
    let xml = diagram_to_drawio(
        "T",
        &[crm],
        &[],
        None,
        None,
        &DiagramColors::default(),
        LineWeight::Thick,
    );
    // Escaped once for the HTML and once more for the XML attribute.
    assert!(
            xml.contains(
                "&lt;span style=&quot;font-size: 13px&quot;&gt;Leads&lt;br&gt;Accounts &amp;amp; more&lt;/span&gt;"
            ),
            "{xml}"
        );
    // A description of only a line break shows nothing.
    let mut blank = element("b", None, Shape::Box, Rect::new(40.0, 40.0, 200.0, 100.0));
    blank.description = Some("\n".into());
    let xml = diagram_to_drawio(
        "T",
        &[blank],
        &[],
        None,
        None,
        &DiagramColors::default(),
        LineWeight::Thick,
    );
    assert!(xml.contains(r#"id="b" value="&lt;b&gt;b &amp;amp; co&lt;/b&gt;""#));
}

#[test]
fn puts_a_containers_description_under_its_name() {
    let mut domain = element(
        "a",
        None,
        Shape::Container,
        Rect::new(0.0, 0.0, 400.0, 200.0),
    );
    domain.description = Some("Orders &\n\nBilling".into());
    let xml = diagram_to_drawio(
        "T",
        &[domain],
        &[],
        None,
        None,
        &DiagramColors::default(),
        LineWeight::Thick,
    );
    assert!(
            xml.contains(
                "&lt;br&gt;&lt;span style=&quot;font-size: 13px; font-weight: normal&quot;&gt;Orders &amp;amp;&lt;br&gt;Billing&lt;/span&gt;"
            ),
            "{xml}"
        );
}

#[test]
fn draws_a_group_of_actors_with_a_stencil_of_three() {
    use std::io::Read as _;
    let unpack = |stencil: &str| {
        let packed = base64::decode(stencil).unwrap();
        let mut encoded = String::new();
        flate2::read::DeflateDecoder::new(packed.as_slice())
            .read_to_string(&mut encoded)
            .unwrap();
        encoded
    };
    let people = unpack(actor_group_stencil(false));
    // URL-encoded, as draw.io reads it.
    assert!(people.starts_with("%3Cshape%20name%3D%22ArchHiero%20actor%20group%22"));
    assert_eq!(people.matches("%3Cellipse").count(), 3);
    // The back left head, scaled by 46/56 and centred where one actor's head is.
    assert!(people.contains("x%3D%2238.64%22%20y%3D%226.64%22%20w%3D%2216.43%22"));
    let bots = unpack(actor_group_stencil(true));
    assert_eq!(bots.matches("%3Croundrect").count(), 6);
    // Used only for an actor marked as a group.
    let mut e = element("u", None, Shape::Actor, Rect::new(40.0, 40.0, 120.0, 80.0));
    let style = |e: &LookElement| {
        figure_style(&e.look, &DiagramColors::default(), LineWeight::Thick).build()
    };
    assert!(style(&e).contains(&format!("stencil({ACTOR_STENCIL})")));
    e.look.group = true;
    e.look.agent = true;
    assert!(style(&e).contains(&format!("stencil({})", actor_group_stencil(true))));
}

#[test]
fn figure_names_grow_down_from_under_the_figure() {
    let elements = vec![
        element("u", None, Shape::Actor, Rect::new(40.0, 40.0, 120.0, 80.0)),
        element(
            "d",
            None,
            Shape::Database,
            Rect::new(200.0, 40.0, 120.0, 80.0),
        ),
    ];
    let xml = diagram_to_drawio(
        "T",
        &elements,
        &[],
        None,
        None,
        &DiagramColors::default(),
        LineWeight::Thick,
    );
    assert!(xml.contains("verticalAlign=top;spacingTop=55;"), "{xml}");
    assert!(xml.contains("verticalAlign=top;spacingTop=50;"), "{xml}");
    assert!(!xml.contains("verticalAlign=bottom"));
}

#[test]
fn styles_keep_the_first_place_of_a_key() {
    let s = Style::new().set("a", 1).set("b", 2).set("a", 3).build();
    assert_eq!(s, "a=3;b=2");
}
