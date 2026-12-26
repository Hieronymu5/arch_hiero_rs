use super::*;
use crate::drawio::to_drawio;
use hiero_core::export::svg::scene_to_svg;
use hiero_core::look::DiagramColors;
use hiero_core::scene::Node;
use hiero_core::text::EstimateText;

mod arrows;

static ESTIMATE: EstimateText = EstimateText;

#[test]
fn descriptions_are_drawn_at_0_85_times_their_names_size() {
    let elements = serde_json::from_value(serde_json::json!([
        { "id": "p1", "kind": "process", "label": "Small Step", "description": "Tiny note",
          "fontSize": 10, "x": 40, "y": 40 },
        { "id": "a1", "kind": "application", "label": "Default App",
          "description": "Standard note", "x": 240, "y": 40 },
        { "id": "c1", "kind": "component", "label": "Big Comp", "description": "Large note",
          "fontSize": 24, "x": 480, "y": 40 },
    ]))
    .unwrap();
    let e = Engine::<Conceptual>::new(elements, Vec::new(), DiagramColors::default())
        .with_measure(&ESTIMATE);
    let svg = scene_to_svg("Test", &scene(&e));
    // The size the text is drawn in: the last `<text` before it.
    let size_of = |text: &str| {
        let end = svg.find(&format!(">{text}<")).unwrap();
        let start = svg[..end].rfind("<text").unwrap();
        let tag = &svg[start..end];
        let at = tag.find("font-size=\"").unwrap() + "font-size=\"".len();
        tag[at..].split('"').next().unwrap().to_owned()
    };
    assert_eq!(size_of("Tiny note"), "9");
    assert_eq!(size_of("Standard note"), "14");
    assert_eq!(size_of("Large note"), "20");
    let xml = to_drawio(&e, "Test", None, None);
    for (text, size) in [("Tiny note", 9), ("Standard note", 14), ("Large note", 20)] {
        assert!(
            xml.contains(&format!("font-size: {size}px&quot;&gt;{text}")),
            "{text} in {size} px"
        );
    }
}

#[test]
fn an_entity_lists_its_attributes_only_while_the_diagram_shows_them() {
    let elements = serde_json::from_value(serde_json::json!([
        { "id": "e1", "kind": "entity", "label": "Order", "x": 40, "y": 40,
          "attributes": [
              { "name": "id", "type": "uuid", "required": true },
              { "name": "note", "type": "string" },
          ] },
    ]))
    .unwrap();
    let mut e = Engine::<Conceptual>::new(elements, Vec::new(), DiagramColors::default())
        .with_measure(&ESTIMATE);
    let hidden = e.layout()[0].rect;
    let svg = scene_to_svg("Test", &scene(&e));
    assert!(!svg.contains(">uuid<"));
    let mut settings = e.settings().clone();
    settings.fields.insert(
        hiero_core::entity_attributes::SHOW_ENTITY_ATTRIBUTES.into(),
        serde_json::Value::Bool(true),
    );
    e.set_settings(settings);
    // It grows to fit them, on the grid, keeping its stored size.
    let shown = e.layout()[0].rect;
    assert!(shown.height > hidden.height, "{shown:?} over {hidden:?}");
    assert_eq!(shown.height % 20.0, 0.0);
    assert_eq!(e.elements()[0].height, None);
    let svg = scene_to_svg("Test", &scene(&e));
    // A required name bold, then its type; an optional one lighter, with a question mark.
    assert!(svg.contains(r#"font-weight="600">id</text>"#), "{svg}");
    assert!(svg.contains(">uuid</text>"));
    assert!(svg.contains(">note?</text>"));
    assert!(svg.contains(">string</text>"));
    assert!(svg.contains(r#"opacity="0.78""#));
    // The line under its name.
    assert!(svg.contains(r#"opacity="0.55""#));
    let xml = to_drawio(&e, "Test", None, None);
    assert!(xml.contains("&lt;b&gt;id&lt;/b&gt;&lt;/td&gt;"), "{xml}");
    assert!(xml.contains("&gt;uuid&lt;/td&gt;"));
    assert!(xml.contains("&gt;note?&lt;/td&gt;") && xml.contains("&gt;string&lt;/td&gt;"));
    assert!(xml.contains("&lt;tr style=&quot;opacity: 0.78&quot;&gt;"));
}

#[test]
fn draws_figures_regions_and_connectors() {
    let mut n = 0;
    let mut e = Engine::<Conceptual>::new(Vec::new(), Vec::new(), DiagramColors::default())
        .with_measure(&ESTIMATE)
        .with_ids(move || {
            n += 1;
            format!("id{n}")
        });
    e.add_at_free_position(ConceptualKind::Domain);
    e.add_at_free_position(ConceptualKind::Actor);
    e.add_at_free_position(ConceptualKind::Application);
    let cid = e.add_connection(&"id2".into(), &"id3".into()).unwrap();
    let mut props = e.connection(&cid).unwrap().props.clone();
    props.connector = Some("API".into());
    props.payload = crate::model::ArrowPayload::File;
    e.set_connection_props(&cid, props);
    let svg = scene_to_svg("Test", &scene(&e));
    // What the arrow carries, a page, beside its start.
    let arrow = &drawn_arrows(&e, e.layout(), None)[0].look;
    let page = hiero_core::arrow_labels::payload_icon_placement(
        arrow.from,
        arrow.to,
        arrow.payload,
        false,
    )
    .unwrap();
    let (outline, _) =
        hiero_core::arrow_labels::payload_icon_paths(crate::model::ArrowPayload::File, page);
    assert!(svg.contains(&format!(r#"d="{outline}""#)));
    // The domain in the domain colour, bordered in a shade of it, with its name on top.
    let border = hiero_core::color::border_for("#f5f5f5");
    assert!(svg.contains(&format!(
        r##"fill="#f5f5f5" stroke="{border}" stroke-width="2""##
    )));
    // The application bordered in a shade of its fill.
    let border = hiero_core::color::border_for("#d0e6fb");
    assert!(svg.contains(&format!(r##"fill="#d0e6fb" stroke="{border}""##)));
    // The actor's figure.
    assert!(svg.contains(r#"<path d="M4 45 A20 20 0 0 1 44 45 Z"/>"#));
    // The connector box in the connectors colour.
    assert!(svg.contains(r##"rx="3" fill="#cfd4da""##));
    assert!(svg.contains(">API</text>"));
}

#[test]
fn colours_palette_buttons_by_their_elements_borders_or_yellow_fills() {
    let e = Engine::<Conceptual>::new(vec![], vec![], DiagramColors::default());
    let colors = DiagramColors::default();
    let stripes: Vec<(&str, String)> = crate::model::PALETTE
        .iter()
        .map(|entry| {
            (
                entry.palette_label.unwrap_or(entry.label),
                palette_color(&e, entry),
            )
        })
        .collect();
    let of = |label: &str| stripes.iter().find(|(l, _)| *l == label).unwrap().1.clone();
    assert_eq!(of("Actor"), border_for(&colors.applications));
    assert_eq!(of("Application"), border_for(&colors.applications));
    assert_eq!(of("Component"), border_for(&colors.components));
    // A job in the processes' colour now, as a process.
    assert_eq!(of("Job"), of("Process"));
    assert_eq!(of("Process"), border_for(&colors.processes));
    // Sections and domains grey; the data yellow, its fill itself.
    assert_eq!(of("Section"), border_for(&colors.domains));
    assert_eq!(of("Domain"), border_for(&colors.domains));
    for data in ["Entity", "File", "Database", "Storage"] {
        assert_eq!(of(data), colors.data, "{data}");
    }
}

#[test]
fn draws_a_sections_lines_in_its_names_colour() {
    let elements = serde_json::from_value(serde_json::json!([
        { "id": "s", "kind": "section", "label": "Stage", "x": 0, "y": 0 },
    ]))
    .unwrap();
    let colors = DiagramColors {
        section_names: "#aa3300".into(),
        ..DiagramColors::default()
    };
    let e = Engine::<Conceptual>::new(elements, vec![], colors).with_measure(&ESTIMATE);
    let svg = scene_to_svg("t", &scene(&e));
    assert!(svg.contains(r##"stroke="#aa3300""##), "{svg}");
    let xml = to_drawio(&e, "Test", None, None);
    assert!(xml.contains("strokeColor=#aa3300"), "{xml}");
}

#[test]
fn draws_a_figure_down_to_the_end_of_its_name() {
    let elements = serde_json::from_value(serde_json::json!([
        { "id": "u1", "kind": "actor", "label": "Rep", "x": 40, "y": 0 },
        { "id": "u2", "kind": "actor", "label": "Customer Service Representative", "x": 400, "y": 0 },
        { "id": "a1", "kind": "application", "label": "Customer Relationship Management Suite", "x": 0, "y": 200 },
    ]))
    .unwrap();
    let e = Engine::<Conceptual>::new(elements, vec![], DiagramColors::default())
        .with_measure(&ESTIMATE);
    let laid = |id: &str| e.laid(&id.into()).unwrap();

    // A name on one line fits in the area.
    assert_eq!(drawn_rect(&e, laid("u1")), laid("u1").rect);
    // One on two lines reaches below it, and so does what's drawn.
    let long = laid("u2");
    let drawn = drawn_rect(&e, long);
    assert!(drawn.height > long.rect.height);
    assert_eq!(
        drawn.bottom(),
        component_name_bottom(long.rect, &long.el.label, Shape::Actor, &ESTIMATE)
    );
    // An application's name wraps inside its box.
    assert_eq!(drawn_rect(&e, laid("a1")), laid("a1").rect);
}

#[test]
fn fills_a_component_in_its_own_colour_with_text_that_reads_on_it() {
    let component = |colors| {
        let mut e = Engine::<Conceptual>::new(Vec::new(), Vec::new(), colors)
            .with_measure(&ESTIMATE)
            .with_ids(|| "c1".into());
        e.add_at_free_position(ConceptualKind::Component);
        let laid = e.laid(&"c1".into()).unwrap().clone();
        fill_of(&e, &laid)
    };
    // The default is light enough for dark text.
    let (fill, text) = component(DiagramColors::default());
    assert_eq!(fill.as_deref(), Some("#a1c6e9"));
    assert_eq!(text.as_deref(), Some(hiero_core::color::DARK_TEXT));
    // A dark one flips it to white.
    let dark = DiagramColors {
        components: "#0b3d91".into(),
        ..DiagramColors::default()
    };
    let (fill, text) = component(dark);
    assert_eq!(fill.as_deref(), Some("#0b3d91"));
    assert_eq!(text.as_deref(), Some(hiero_core::color::LIGHT_TEXT));
}

#[test]
fn draws_a_file_as_a_page_with_a_folded_corner_in_the_data_colour() {
    let mut e = Engine::<Conceptual>::new(Vec::new(), Vec::new(), DiagramColors::default())
        .with_measure(&ESTIMATE)
        .with_ids(|| "f1".into());
    e.add_at_free_position(ConceptualKind::File);
    let svg = scene_to_svg("Test", &scene(&e));
    assert!(svg.contains(r##"fill="#ffe599""##));
    assert!(svg.contains(r#"<path d="M17 1 H41 V45 H7 V11 Z"/>"#));
    assert!(svg.contains(r#"<path d="M17 1 V11 H7 Z"/>"#));
    assert!(svg.contains(r#"<line x1="20" y1="9" x2="34" y2="9"/>"#));
    assert!(svg.contains(r#"<line x1="14" y1="37" x2="34" y2="37"/>"#));
    assert!(svg.contains(">File</text>"));
    let drawio = to_drawio(&e, "Test", None, None);
    assert!(drawio.contains("stencil(pZTdbsMgDIWfhvsEt812"));
}

#[test]
fn drawio_exports_with_a_stamp_have_a_legend_beside_the_drawing() {
    let mut e = Engine::<Conceptual>::new(Vec::new(), Vec::new(), DiagramColors::default())
        .with_measure(&ESTIMATE)
        .with_ids(|| "a1".into());
    e.add_at_free_position(ConceptualKind::Application);
    let plain = to_drawio(&e, "Test", None, None);
    assert!(!plain.contains("legend"));
    let stamp = Stamp {
        generated: "4 Nov 2026".into(),
        version: "Version 3".into(),
    };
    let xml = to_drawio(&e, "Test", None, Some(stamp));
    assert!(xml.contains(r#"id="legend-title" value="Legend""#));
    // The two lines: solid for automated activity, dashed for manual.
    assert!(xml.contains(r#"value="Automated""#) && xml.contains(r#"value="Manual""#));
    assert_eq!(xml.matches(r#"edge="1" parent="1">"#).count(), 2);
    assert_eq!(xml.matches("dashPattern=4 2 4 2").count(), 1);
    // A swatch in each kind's colour.
    for (label, fill) in [
        ("Domain", "#f5f5f5"),
        ("Application", "#d0e6fb"),
        ("Component", "#a1c6e9"),
        ("Interface", "#cfd4da"),
        ("Entity", "#ffe599"),
        ("Process", "#1466b3"),
    ] {
        assert!(xml.contains(&format!(r#"value="{label}""#)), "{label}");
        let border = hiero_core::color::border_for(fill);
        assert!(
            xml.contains(&format!("fillColor={fill};strokeColor={border}")),
            "{fill}"
        );
    }
    // Two to a row: Interface beside Component, Entity beside Process on the bottom row.
    let row_of = |label: &str| {
        let geometry = &xml[xml.find(&format!(r#"value="{label}""#)).unwrap()..];
        let y = geometry.find(r#" y=""#).unwrap() + 4;
        geometry[y..]
            .split('"')
            .next()
            .unwrap()
            .parse::<f64>()
            .unwrap()
    };
    assert_eq!(row_of("Component"), row_of("Interface"));
    assert_eq!(row_of("Entity"), row_of("Process"));
    assert!(row_of("Entity") > row_of("Interface"));
    assert!(xml.contains(r#"value="Generated 4 Nov 2026""#));
    assert!(xml.contains(r#"id="legend-version" value="Version 3""#));
    // To the right of the drawing, 40 away. Taller than the one application, it starts
    // level with its top, and the page grows to hold it.
    let num = |xml: &str, from: &str, key: &str| -> f64 {
        let xml = &xml[xml.find(from).unwrap()..];
        let at = xml.find(&format!(r#" {key}=""#)).unwrap() + key.len() + 3;
        xml[at..].split('"').next().unwrap().parse().unwrap()
    };
    let (w0, h0) = (
        num(&plain, "<mxGraphModel", "pageWidth"),
        num(&plain, "<mxGraphModel", "pageHeight"),
    );
    // The page is the drawing with a margin of `origin` all round.
    let origin = hiero_core::export::drawio::ORIGIN;
    let (drawn_w, drawn_h) = (w0 - origin * 2.0, h0 - origin * 2.0);
    let card = r#"id="legend" "#;
    assert_eq!(num(&xml, card, "x"), origin + drawn_w + 40.0);
    assert_eq!(num(&xml, card, "y"), origin);
    let height = num(&xml, card, "height");
    assert!(height > drawn_h);
    assert_eq!(num(&xml, "<mxGraphModel", "pageWidth"), w0 + 40.0 + 260.0);
    assert_eq!(
        num(&xml, "<mxGraphModel", "pageHeight"),
        height + origin * 2.0
    );
    // Its border is as wide as the diagram's lines.
    let border = |xml: &str| {
        let style = &xml[xml.find(card).unwrap()..];
        let at = style.find("strokeColor=#9ca3af;strokeWidth=").unwrap() + 32;
        style[at..].split('"').next().unwrap().to_owned()
    };
    assert_eq!(
        border(&xml),
        hiero_core::geometry::fmt_num(e.line_weight().width())
    );
    e.set_line_weight(hiero_core::model::LineWeight::Thin);
    let thin = to_drawio(
        &e,
        "Test",
        None,
        Some(Stamp {
            generated: "4 Nov 2026".into(),
            version: "Version 3".into(),
        }),
    );
    assert_eq!(border(&thin), "1");
}
