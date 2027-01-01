use super::*;
use crate::drawio::to_drawio;
use crate::model::PhysicalColors;
use hiero_core::engine::DiagramType;
use hiero_core::export::svg::scene_to_svg;
use hiero_core::figures::PhysicalFigure;
use hiero_core::text::EstimateText;

static ESTIMATE: EstimateText = EstimateText;

#[test]
fn draws_zones_networks_and_figures() {
    let mut e = Engine::<Physical>::new_diagram(PhysicalColors::default()).with_measure(&ESTIMATE);
    let zone = e.elements()[2].id.clone();
    e.select(&zone);
    e.add_at_free_position(PhysicalKind::Database);
    let svg = scene_to_svg("Infra", &scene(&e));
    // The End User zone on its own: blue and dashed.
    assert!(
        svg.contains(
            r##"fill="#dae8fc" stroke="#2d5f9e" stroke-width="2" stroke-dasharray="8 4""##
        )
    );
    // The network's outline drawn over its zones, half a pixel thinner than other lines.
    assert!(svg.contains(r##"fill="none" stroke="#333333" stroke-width="1.5""##));
    // The database's abbreviation.
    assert!(svg.contains(">DB</text>"));
}

#[test]
fn arrows_back_and_forth_over_one_port_share_a_line() {
    let mut e = Engine::<Physical>::new_diagram(PhysicalColors::default()).with_measure(&ESTIMATE);
    let zone = e.elements()[2].id.clone();
    let mut add = || {
        e.select(&zone);
        e.add_at_free_position(PhysicalKind::Server);
        e.selection[0].clone()
    };
    let (a, b) = (add(), add());
    let there = e.add_connection(&a, &b).unwrap();
    let back = e.add_connection(&b, &a).unwrap();
    let drawn = drawn_arrows(&e, e.layout());
    assert_eq!(drawn.len(), 1);
    assert_eq!(drawn[0].id, there);
    assert_eq!(drawn[0].reverse, Some(back.clone()));
    assert!(drawn[0].look.two_heads && !drawn[0].look.bidirectional);
    // In draw.io, one edge with a head at each end.
    let xml = to_drawio(&e, "Infra", None);
    assert_eq!(xml.matches("startArrow=block").count(), 1);
    assert!(!xml.contains("-return\""));

    // Over another port, they're two arrows again.
    let mut props = e.connection(&back).unwrap().props.clone();
    props.port = "8443".into();
    e.set_connection_props(&back, props);
    let drawn = drawn_arrows(&e, e.layout());
    assert_eq!(drawn.len(), 2);
    assert!(
        drawn
            .iter()
            .all(|d| !d.look.two_heads && d.reverse.is_none())
    );
}

#[test]
fn a_protocol_and_port_tag_is_small_regular_text_in_a_fine_border() {
    let mut e = Engine::<Physical>::new_diagram(PhysicalColors::default()).with_measure(&ESTIMATE);
    let zone = e.elements()[2].id.clone();
    let mut add = || {
        e.select(&zone);
        e.add_at_free_position(PhysicalKind::Server);
        e.selection[0].clone()
    };
    let (a, b) = (add(), add());
    let arrow = e.add_connection(&a, &b).unwrap();
    let mut props = e.connection(&arrow).unwrap().props.clone();
    props.protocol = "HTTPS".into();
    props.port = "443".into();
    e.set_connection_props(&arrow, props);
    let drawn = drawn_arrows(&e, e.layout());
    let tag = drawn[0].look.tag.clone().unwrap();
    assert_eq!(tag.rect.height, 14.0);
    assert_eq!(tag.font_size, Some(8.0));
    assert_eq!(tag.font_weight, Some(Weight::Regular));
    // Half the medium line weight's 2 px.
    assert_eq!(tag.border_width, Some(1.0));
    let xml = to_drawio(&e, "Infra", None);
    let cell = xml.lines().find(|l| l.contains("-tag\"")).unwrap();
    assert!(cell.contains("strokeWidth=1;"), "{cell}");
    assert!(cell.contains("fontStyle=0;fontSize=8;"), "{cell}");
}

#[test]
fn instance_counts_are_boxes_on_the_figure() {
    let mut e = Engine::<Physical>::new_diagram(PhysicalColors::default()).with_measure(&ESTIMATE);
    let zone = e.elements()[2].id.clone();
    e.select(&zone);
    e.add_at_free_position(PhysicalKind::Server);
    let server = e.selection[0].clone();
    e.replace(&server, |mut el| {
        el.props.instance_count = Some(hiero_core::count::InstanceCount::Between(50, 100));
        el
    });
    let laid = e.laid(&server).unwrap().clone();
    let look = look_of(&e, &laid);
    let badge = look.look.figure_badge.expect("a count over one has a box");
    assert_eq!(badge.label, "50-100");
    // Beside the figure's bottom-right corner, past the head of an arrow coming in at its
    // right, black with white text.
    let figure = hiero_core::figures::figure_rect(laid.rect, figure_of(&laid.el).unwrap());
    assert!(badge.rect.x > figure.right() + hiero_core::look::FIGURE_BADGE_GAP);
    assert_eq!(badge.rect.bottom(), figure.bottom());
    assert_eq!(
        (badge.fill.as_str(), badge.text_color.as_str()),
        ("#000000", "#ffffff")
    );
    let svg = scene_to_svg("Infra", &scene(&e));
    assert!(svg.contains(">50-100</text>"));
    // Its ends are round, so a single digit is a circle.
    e.replace(&server, |mut el| {
        el.props.instance_count = Some(hiero_core::count::InstanceCount::Exactly(3));
        el
    });
    let badge = look_of(&e, &e.laid(&server).unwrap().clone())
        .look
        .figure_badge
        .unwrap();
    assert_eq!(badge.rect.width, badge.rect.height);
    let svg = scene_to_svg("Infra", &scene(&e));
    assert!(
        svg.contains(&format!(r#"rx="{}""#, badge.rect.height / 2.0)),
        "{svg}"
    );
    assert!(!svg.contains('×'));
}

#[test]
fn arrows_at_a_side_end_on_the_figure_clear_of_its_count() {
    use crate::model::ServerType;
    use hiero_core::count::InstanceCount;
    use hiero_core::scene::Marker;

    let kinds = [
        (PhysicalKind::Server, None),
        (PhysicalKind::Server, Some(ServerType::VirtualMachine)),
        (PhysicalKind::Server, Some(ServerType::Container)),
        (PhysicalKind::Database, None),
    ];
    for (kind, server_type) in kinds {
        let mut e =
            Engine::<Physical>::new_diagram(PhysicalColors::default()).with_measure(&ESTIMATE);
        let zone = e.elements()[2].id.clone();
        // A counted figure with an arrow coming in level at its right.
        e.select(&zone);
        e.add_at_free_position(kind);
        let target = e.selection[0].clone();
        e.replace(&target, |mut el| {
            el.props.instance_count = Some(InstanceCount::Exactly(3));
            el.props.server_type = server_type;
            el
        });
        e.select(&zone);
        e.add_at_free_position(PhysicalKind::Server);
        let source = e.selection[0].clone();
        let arrow = e.add_connection(&source, &target).unwrap();
        let drawn = drawn_arrows(&e, e.layout());
        let look = &drawn.iter().find(|a| a.id == arrow).unwrap().look;
        let laid = e.laid(&target).unwrap().clone();
        let figure = figure_of(&laid.el).unwrap();
        let rect = hiero_core::figures::figure_rect(laid.rect, figure);
        let badge = look_of(&e, &laid).look.figure_badge.unwrap().rect;
        assert!((look.from.y - look.to.y).abs() < 1e-6, "{figure:?} level");
        // The tip is on the figure's outline, not in the space beside it.
        let inset = figure.side_inset();
        assert!(
            (look.to.x - (rect.right() - inset)).abs() < 1e-6,
            "{figure:?}"
        );
        // Neither the line nor the head touches the count, which is level with the foot.
        let head = Marker::SmallArrowhead.size();
        let line = Rect::new(look.to.x, look.to.y - 1.0, look.from.x - look.to.x, 2.0);
        let tip = Rect::new(look.to.x, look.to.y - head / 2.0, head, head);
        assert!(!line.overlaps(&badge), "{figure:?}: {line:?} {badge:?}");
        assert!(!tip.overlaps(&badge), "{figure:?}: {tip:?} {badge:?}");
        assert_eq!(badge.bottom(), rect.bottom());
    }
}

#[test]
fn a_zone_with_a_firewall_shows_one_where_each_arrow_comes_in() {
    let mut e = Engine::<Physical>::new_diagram(PhysicalColors::default()).with_measure(&ESTIMATE);
    let zone = |e: &Engine<Physical>, label: &str| {
        e.elements()
            .iter()
            .find(|z| z.label == label)
            .unwrap()
            .id
            .clone()
    };
    let (end_user, business) = (zone(&e, "End User"), zone(&e, "Business"));
    let add = |e: &mut Engine<Physical>, zone: &ElementId, kind| {
        e.select(zone);
        e.add_at_free_position(kind);
        e.selection[0].clone()
    };
    let user = add(&mut e, &end_user, PhysicalKind::User);
    let server = add(&mut e, &business, PhysicalKind::Server);
    let other = add(&mut e, &business, PhysicalKind::Server);
    let incoming = e.add_connection(&user, &server).unwrap();
    e.add_connection(&server, &other).unwrap();
    let outgoing = e.add_connection(&other, &user).unwrap();
    let firewalls = |e: &Engine<Physical>| {
        let drawn = drawn_arrows(e, e.layout());
        (edge_firewalls(e, e.layout(), &drawn), drawn)
    };
    // Without the flag there are none.
    assert!(firewalls(&e).0.is_empty());
    let plain = scene_to_svg("Infra", &scene(&e));

    e.replace(&business, |mut z| {
        z.props.firewall = true;
        z
    });
    // Only the arrow from outside gets one, not the one inside or the one going out.
    let (walls, drawn) = firewalls(&e);
    assert_eq!(walls.len(), 1);
    assert!(walls[0].id.to_string().starts_with(&incoming.to_string()));
    // Centred on the zone's edge, on the arrow's line.
    let rect = e.laid(&business).unwrap().rect;
    let arrow = drawn
        .iter()
        .find(|a| a.id == incoming)
        .unwrap()
        .look
        .clone();
    let at = walls[0].rect.center();
    assert!((at.y - rect.y).abs() < 1e-6, "{at:?} on {rect:?}");
    let cross = (arrow.to.x - arrow.from.x) * (at.y - arrow.from.y)
        - (arrow.to.y - arrow.from.y) * (at.x - arrow.from.x);
    assert!(cross.abs() < 1e-6);
    // Drawn in the SVG and the draw.io file.
    assert!(scene_to_svg("Infra", &scene(&e)).len() > plain.len());
    // Smaller than a firewall element's, in draw.io too, and lying down on the top edge.
    assert_eq!(
        walls[0].look.shape,
        Shape::Physical(PhysicalFigure::LowFirewall)
    );
    assert_eq!(walls[0].rect.height, 21.0);
    let xml = to_drawio(&e, "Infra", None);
    assert!(xml.contains(&walls[0].id.to_string()));
    let cell = xml
        .lines()
        .skip_while(|l| !l.contains(&walls[0].id.to_string()))
        .nth(1)
        .unwrap();
    assert!(cell.contains(r#"width="44" height="21""#), "{cell}");

    // The arrow going out, drawn both ways, now comes in too.
    let props = e.connection(&outgoing).unwrap().props.clone();
    let back = e.add_connection(&user, &other).unwrap();
    e.set_connection_props(&back, props);
    assert_eq!(firewalls(&e).0.len(), 2);

    // A line both ways between two such zones that touch crosses both at one point, so it
    // gets one firewall.
    let perimeter = zone(&e, "Perimeter");
    e.replace(&perimeter, |mut z| {
        z.props.firewall = true;
        z
    });
    let front = add(&mut e, &perimeter, PhysicalKind::Server);
    e.add_connection(&front, &server).unwrap();
    e.add_connection(&server, &front).unwrap();
    let (walls, drawn) = firewalls(&e);
    assert_eq!(walls.len(), 3);
    // No protocol and port is hidden under a firewall.
    for tag in drawn.iter().filter_map(|a| a.look.tag.as_ref()) {
        assert!(walls.iter().all(|w| !w.rect.overlaps(&tag.rect)), "{tag:?}");
    }

    // Unless it's been moved there by hand: one moved along its line stays where it's put.
    let wall = &walls[0];
    let arrow = drawn
        .iter()
        .find(|a| wall.id.to_string().starts_with(&a.id.to_string()))
        .unwrap();
    let at =
        hiero_core::arrow_path::position_along_polyline(&arrow.look.polyline(), wall.rect.center());
    assert_ne!(at, 50);
    e.set_label_position(&arrow.id, LabelPart::Label, Some(at));
    let (walls, drawn) = firewalls(&e);
    let moved = drawn.iter().find(|a| a.id == arrow.id).unwrap();
    let tag = moved.look.tag.as_ref().unwrap();
    assert_eq!(tag.rect.center(), moved.look.point_at(at));
    assert!(walls.iter().any(|w| w.rect.overlaps(&tag.rect)), "{tag:?}");
}

/// The starting diagram with a public subnet and an EC2 instance from the AWS packs.
fn with_icons() -> Engine<Physical> {
    let mut e = Engine::<Physical>::new_diagram(PhysicalColors::default()).with_measure(&ESTIMATE);
    let icon = |id| crate::icons::icon(id).unwrap();
    crate::rules::add_icon(&mut e, icon("aws-grp:public-subnet"), None);
    let zone = e.selection[0].clone();
    // Filled, to hold what's added next: as an overlay it wouldn't.
    let mut filled = e.selected().unwrap().el.clone();
    filled.props.overlay = false;
    Physical::apply_element(&mut e, &zone, filled, None);
    crate::rules::add_icon(&mut e, icon("aws:amazon-ec2"), None);
    let added = e.selected().unwrap();
    assert_eq!(
        (added.el.kind, &*added.el.label),
        (PhysicalKind::Icon, "Amazon EC2")
    );
    // It goes in the zone that was selected.
    assert_eq!(added.el.parent_id, Some(zone));
    e
}

#[test]
fn icons_are_drawn_from_their_packs_in_both_exports() {
    let e = with_icons();
    let uri = crate::icons::icon("aws:amazon-ec2").unwrap().uri();
    let svg = scene_to_svg("Cloud", &scene(&e));
    assert!(svg.contains(&uri) && svg.contains(r#"width="40" height="40""#));
    // The zone's, in its corner, with its name beside it.
    let zone = e
        .layout()
        .iter()
        .find(|l| l.el.label == "Public subnet")
        .unwrap();
    assert!(svg.contains(r#"width="24" height="24""#));
    let x = hiero_core::geometry::fmt_num(zone.rect.x + 40.0);
    assert!(svg.contains(&format!(r#"<text x="{x}""#)), "{svg}");

    let xml = to_drawio(&e, "Cloud", None);
    assert!(xml.contains(&uri.replace(";base64", "")) && !xml.contains(";base64"));
    let parent = format!(r#"parent="{}""#, zone.id());
    let corner = xml
        .lines()
        .skip_while(|l| !l.contains(&format!("{}-icon", zone.id())));
    let corner: Vec<&str> = corner.take(2).collect();
    assert!(corner[0].contains(&parent), "{corner:?}");
    assert!(
        corner[1].contains(r#"x="8" y="6" width="24" height="24""#),
        "{corner:?}"
    );
}

#[test]
fn an_icon_without_one_is_an_empty_tile() {
    let mut e = with_icons();
    let mut bare = e.selected().unwrap().el.clone();
    bare.props.icon_id = None;
    let (id, parent) = (bare.id.clone(), bare.parent_id.clone());
    Physical::apply_element(&mut e, &id, bare, parent);
    let svg = scene_to_svg("Cloud", &scene(&e));
    assert!(svg.contains(r#"width="38" height="38" rx="3""#), "{svg}");
    let xml = to_drawio(&e, "Cloud", None);
    assert!(xml.contains("shape=stencil(XVBL") && !xml.contains(&format!("{id}-icon")));
}

#[test]
fn a_zones_name_goes_where_it_says() {
    let mut e = Engine::<Physical>::new_diagram(PhysicalColors::default()).with_measure(&ESTIMATE);
    let zone = e.elements()[2].clone();
    let name_at = |e: &Engine<Physical>| look_of(e, e.laid(&zone.id).unwrap()).look.name_at;
    assert_eq!(name_at(&e), NameAt::BottomLeft);
    let mut with = zone.clone();
    with.props.font_size = Some(20);
    with.props.name_position = Some(NamePosition::Top);
    with.props.name_align = Some(NameAlign::Right);
    Physical::apply_element(&mut e, &zone.id, with.clone(), zone.parent_id.clone());
    assert_eq!(name_at(&e), NameAt::TopRight);
    let svg = scene_to_svg("Infra", &scene(&e));
    assert!(svg.contains(r#"text-anchor="end" font-size="20""#), "{svg}");

    with.props.name_position = Some(NamePosition::Bottom);
    Physical::apply_element(&mut e, &zone.id, with, zone.parent_id.clone());
    assert_eq!(name_at(&e), NameAt::BottomRight);
    let xml = to_drawio(&e, "Infra", None);
    let cell = xml
        .lines()
        .find(|l| l.contains(&format!(r#"id="{}""#, zone.id)))
        .unwrap();
    for part in [
        "align=right",
        "spacingRight=10",
        "verticalAlign=bottom",
        "fontSize=20",
    ] {
        assert!(cell.contains(part), "{part}: {cell}");
    }
}

#[test]
fn an_overlay_is_filled_see_through_with_a_solid_border() {
    let elements = serde_json::json!([
        { "id": "z", "kind": "zone", "label": "VPC", "overlay": true, "x": 40, "y": 40 },
    ]);
    let e = Engine::<Physical>::new(
        serde_json::from_value(elements).unwrap(),
        Vec::new(),
        PhysicalColors::default(),
    )
    .with_measure(&ESTIMATE);
    let svg = scene_to_svg("Infra", &scene(&e));
    assert!(
        svg.contains(r##"fill="#dae8fc" fill-opacity="0.3" stroke="#2d5f9e""##),
        "{svg}"
    );
    let drawio = to_drawio(&e, "Infra", None);
    assert!(drawio.contains("fillColor=#dae8fc") && drawio.contains("fillOpacity=30"));
}

#[test]
fn a_firewall_is_where_arrows_come_in_to_what_is_over_a_zone_and_not_in_it() {
    let elements = serde_json::json!([
        { "id": "u1", "kind": "user", "label": "Outside", "x": 40, "y": 120 },
        { "id": "ov", "kind": "zone", "label": "VPC", "overlay": true, "firewall": true,
          "x": 240, "y": 60, "width": 360, "height": 200 },
        { "id": "s1", "kind": "server", "label": "Web", "x": 300, "y": 120 },
        { "id": "s2", "kind": "server", "label": "App", "x": 460, "y": 120 },
    ]);
    let mut e = Engine::<Physical>::new(
        serde_json::from_value(elements).unwrap(),
        vec![],
        PhysicalColors::default(),
    )
    .with_measure(&ESTIMATE);
    let incoming = e.add_connection(&"u1".into(), &"s1".into()).unwrap();
    e.add_connection(&"s1".into(), &"s2".into()).unwrap();
    let walls = edge_firewalls(&e, e.layout(), &drawn_arrows(&e, e.layout()));
    assert_eq!(walls.len(), 1);
    assert!(walls[0].id.to_string().starts_with(&incoming.to_string()));
    // Upright on the left edge, in draw.io too.
    let rect = walls[0].rect;
    assert!((rect.center().x - 240.0).abs() < 1e-6);
    assert_eq!((rect.width, rect.height), (21.0, 44.0));
    assert!(scene_to_svg("Infra", &scene(&e)).contains(r#"width="19" height="42""#));
    assert!(to_drawio(&e, "Infra", None).contains(r#"width="21" height="44""#));
    // The same when it's solid.
    e.replace(&"ov".into(), |mut z| {
        z.props.overlay = false;
        z
    });
    assert_eq!(e.element(&"s1".into()).unwrap().parent_id, None);
    let walls = edge_firewalls(&e, e.layout(), &drawn_arrows(&e, e.layout()));
    assert_eq!(walls.len(), 1);
}
