use super::*;
use crate::model::ZONE_FONT_SIZE;
use crate::zones::stacked_in;
use hiero_core::engine::Corner;
use hiero_core::text::EstimateText;

static ESTIMATE: EstimateText = EstimateText;

fn engine() -> PEngine {
    let mut n = 0;
    let mut e = Engine::new_diagram(PhysicalColors::default())
        .with_measure(&ESTIMATE)
        .with_ids(move || {
            n += 1;
            format!("id{n}")
        });
    // Rebuild the starting elements with predictable ids.
    let starting = Physical::starting_elements(&mut e);
    e.replace_content(starting, Vec::new());
    e
}

fn id(s: &str) -> ElementId {
    s.into()
}

fn rect(e: &PEngine, s: &str) -> Rect {
    e.laid(&id(s)).unwrap().rect
}

#[test]
fn starts_with_end_user_and_an_intranet_of_three_zones() {
    let e = engine();
    let labels: Vec<&str> = e.elements().iter().map(|e| e.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "End User",
            "Intranet",
            "Perimeter",
            "Business",
            "Restricted"
        ]
    );
    assert_eq!(rect(&e, "id1"), Rect::new(40.0, 40.0, 600.0, 200.0));
    // The network grows to fit its three zones under its header.
    assert_eq!(rect(&e, "id2"), Rect::new(40.0, 280.0, 600.0, 640.0));
    assert_eq!(rect(&e, "id5"), Rect::new(40.0, 720.0, 600.0, 200.0));
}

#[test]
fn a_new_network_copies_the_first_and_goes_beside_it() {
    let mut e = engine();
    e.add_at_free_position(PhysicalKind::Network);
    let network = e.selected().unwrap().clone();
    assert_eq!(network.rect, Rect::new(680.0, 280.0, 600.0, 640.0));
    let zones: Vec<String> = stacked_in(&e, network.id())
        .iter()
        .map(|z| z.el.label.clone())
        .collect();
    assert_eq!(zones, ["Perimeter", "Business", "Restricted"]);
    // The End User zone is widened to span both networks.
    assert_eq!(rect(&e, "id1"), Rect::new(40.0, 40.0, 1240.0, 200.0));
    assert!(
        e.announcement
            .contains("with zones Perimeter, Business, Restricted")
    );
}

#[test]
fn figures_move_half_a_grid_step_to_centre_over_two_others() {
    let mut e = engine();
    let elements = serde_json::from_value(serde_json::json!([
        { "id": "s1", "kind": "server", "label": "Web 1", "x": 40, "y": 300 },
        { "id": "s2", "kind": "server", "label": "Web 2", "x": 220, "y": 300 },
        { "id": "lb", "kind": "load-balancer", "label": "LB", "x": 40, "y": 60 },
    ]))
    .unwrap();
    e.replace_content(elements, Vec::new());
    // The servers' middles are at x 100 and 280, so between them the balancer is at x 130,
    // off the grid. Dragged 92 across, it snaps there rather than to 140.
    let lb = e.laid(&id("lb")).unwrap().clone();
    let placement = e.move_placement(&lb, Point::new(132.0, 60.0));
    e.commit_move(&id("lb"), placement);
    let middle = rect(&e, "lb").center().x;
    assert_eq!(
        middle,
        f64::midpoint(rect(&e, "s1").center().x, rect(&e, "s2").center().x)
    );
    // The arrow keys move it half a step too, and Shift five whole squares.
    e.arrow_key(&id("lb"), Dir::Down, false);
    assert_eq!(rect(&e, "lb").y, 70.0);
    e.arrow_key(&id("lb"), Dir::Down, true);
    assert_eq!(rect(&e, "lb").y, 170.0);
}

#[test]
fn zones_swap_with_the_arrow_keys() {
    let mut e = engine();
    e.select(&id("id3"));
    e.arrow_key(&id("id3"), Dir::Down, false);
    let order: Vec<String> = stacked_in(&e, &id("id2"))
        .iter()
        .map(|z| z.el.label.clone())
        .collect();
    assert_eq!(order, ["Business", "Perimeter", "Restricted"]);
    assert_eq!(e.announcement, "Perimeter moved to 2 of 3 in Intranet.");
}

#[test]
fn resizing_a_network_shares_height_among_zones() {
    let mut e = engine();
    let network = e.laid(&id("id2")).unwrap().clone();
    let r = e.resize_bounds(
        &network,
        hiero_core::engine::Corner::BottomRight,
        Point::new(0.0, 300.0),
    );
    e.commit_resize(&id("id2"), r);
    assert_eq!(rect(&e, "id2").height, 940.0);
    let heights: Vec<f64> = stacked_in(&e, &id("id2"))
        .iter()
        .map(|z| z.rect.height)
        .collect();
    assert_eq!(heights, [300.0, 300.0, 300.0]);
}

#[test]
fn a_zone_shrinks_by_moving_what_it_holds_along() {
    let mut e = engine();
    e.select(&id("id3"));
    e.add_at_free_position(PhysicalKind::Server);
    let server = e.selected().unwrap().id().clone();
    let before = e.laid(&server).unwrap().clone();
    // Shrunk from its top-left corner, into the room on the server's left and above it,
    // past where the server is.
    let zone = e.laid(&id("id3")).unwrap().clone();
    let limits = Physical::resize_limits(&e, &zone);
    assert!(limits.unbounded && limits.children.is_empty());
    let r = e.resize_bounds(
        &zone,
        hiero_core::engine::Corner::TopLeft,
        Point::new(before.rect.right() - zone.rect.x, 0.0),
    );
    assert!(r.width < zone.rect.width);
    e.commit_resize(&id("id3"), r);
    let zone = e.laid(&id("id3")).unwrap().clone();
    let after = e.laid(&server).unwrap().clone();
    assert_eq!(after.el.parent_id, Some(id("id3")));
    assert!(
        after.rect.x >= zone.rect.x + zone.padding,
        "{after:?} in {zone:?}"
    );
    assert!(after.rect.right() <= zone.rect.right() - zone.padding);
    // The network follows it, and its other zones too.
    let network = e.laid(&id("id2")).unwrap();
    assert_eq!(network.rect.width, zone.rect.width + network.padding * 2.0);
    assert_eq!(rect(&e, "id4").width, zone.rect.width);
}

#[test]
fn a_zone_on_its_own_has_no_footer() {
    let e = engine();
    assert_eq!(e.laid(&id("id1")).unwrap().footer, 0.0);
    assert!(e.laid(&id("id3")).unwrap().footer > 0.0);
}

#[test]
fn removing_the_last_zone_removes_the_network() {
    let mut e = engine();
    for zone in ["id3", "id4"] {
        e.select(&id(zone));
        e.delete_selection();
    }
    assert!(e.element(&id("id2")).is_some());
    e.select(&id("id5"));
    e.delete_selection();
    assert!(e.element(&id("id2")).is_none());
    assert_eq!(
        e.announcement,
        "Restricted and its network Intranet removed."
    );
}

fn zone_labels(e: &PEngine, network: &str) -> Vec<String> {
    stacked_in(e, &id(network))
        .iter()
        .map(|z| z.el.label.clone())
        .collect()
}

#[test]
fn a_pasted_zone_joins_the_stack_under_its_original() {
    let mut e = engine();
    e.select(&id("id3"));
    let clip = e.copy_selection().unwrap();
    e.paste(&clip);
    assert_eq!(
        zone_labels(&e, "id2"),
        ["Perimeter", "Perimeter", "Business", "Restricted"]
    );
    // Cut and pasted, a zone goes back into its network. The zone under it has moved up
    // into its place, so it goes under that one.
    e.select(&id("id4"));
    let clip = e.cut_selection().unwrap();
    assert_eq!(
        zone_labels(&e, "id2"),
        ["Perimeter", "Perimeter", "Restricted"]
    );
    e.paste(&clip);
    assert_eq!(
        zone_labels(&e, "id2"),
        ["Perimeter", "Perimeter", "Restricted", "Business"]
    );
}

#[test]
fn a_pasted_network_brings_its_zones_and_arrows() {
    let mut e = engine();
    e.palette_drop(PhysicalKind::Server, Point::new(200.0, 400.0));
    let first = e.selection[0].clone();
    e.palette_drop(PhysicalKind::Server, Point::new(400.0, 400.0));
    let second = e.selection[0].clone();
    e.add_connection(&first, &second);
    e.select(&id("id2"));
    let clip = e.copy_selection().unwrap();
    e.paste(&clip);
    let network = e.selection[0].clone();
    assert_eq!(
        zone_labels(&e, network.as_str()),
        ["Perimeter", "Business", "Restricted"]
    );
    assert_eq!(e.connections().len(), 2);
}

#[test]
fn servers_stay_within_their_zone_and_step_into_the_next() {
    let mut e = engine();
    e.select(&id("id3"));
    e.add_at_free_position(PhysicalKind::Server);
    let server = e.selected().unwrap().clone();
    assert_eq!(server.el.parent_id, Some(id("id3")));
    // Perimeter is 600×200 at y=320 with a 20 header, footer, and padding. A server counts
    // down to its name's end, not its area's, so its top can go as far down as leaves that
    // above the footer. Half steps reach the edge; the next crosses it.
    let zone = e.laid(&id("id3")).unwrap().clone();
    let bottom = zone.rect.bottom() - zone.padding - zone.footer;
    let lowest = bottom - e.fit_size(&server).height;
    assert!(e.fit_size(&server).height < server.rect.height);
    let steps = ((lowest - server.rect.y) / 10.0).round();
    assert!(steps >= 4.0, "{steps}");
    for step in 1..=steps as u32 {
        e.arrow_key(server.id(), Dir::Down, false);
        let moved = e.laid(server.id()).unwrap();
        assert_eq!(moved.el.parent_id, Some(id("id3")));
        assert_eq!(moved.rect.y, server.rect.y + 10.0 * f64::from(step));
    }
    e.arrow_key(server.id(), Dir::Down, false);
    let moved = e.element(server.id()).unwrap();
    assert_eq!(moved.parent_id, Some(id("id4")), "stepped into Business");
}

#[test]
fn arrows_to_a_database_follow_its_types_port() {
    let mut e = engine();
    let mut add = |kind| {
        e.select(&id("id3"));
        e.add_at_free_position(kind);
        e.selection[0].clone()
    };
    let (web, worker, db) = (
        add(PhysicalKind::Server),
        add(PhysicalKind::Server),
        add(PhysicalKind::Database),
    );
    e.add_connection(&web, &db);
    let custom = e.add_connection(&worker, &db).unwrap();
    let mut props = e.connection(&custom).unwrap().props.clone();
    props.port = "6000".into();
    e.set_connection_props(&custom, props);
    e.add_connection(&db, &web);
    let ports = |e: &PEngine| -> Vec<String> {
        e.connections()
            .iter()
            .map(|c| c.props.port.clone())
            .collect()
    };
    assert_eq!(ports(&e), ["5432", "6000", "443"]);

    let mut with = e.element(&db).unwrap().clone();
    with.props.database_type = Some(crate::model::DatabaseType::Mysql);
    Physical::apply_element(&mut e, &db, with.clone(), Some(id("id3")));
    // Only the arrow to it on its old default moves; one given its own port, and one from
    // it, keep theirs.
    assert_eq!(ports(&e), ["3306", "6000", "443"]);
    assert!(
        e.announcement.ends_with("Its arrow now uses port 3306."),
        "{}",
        e.announcement
    );

    with.props.database_type = None;
    Physical::apply_element(&mut e, &db, with, Some(id("id3")));
    assert_eq!(ports(&e), ["5432", "6000", "443"]);
}

#[test]
fn arrows_start_with_the_targets_protocol() {
    let mut e = engine();
    e.select(&id("id3"));
    e.add_at_free_position(PhysicalKind::Server);
    e.select(&id("id3"));
    e.add_at_free_position(PhysicalKind::Database);
    e.select(&id("id3"));
    e.add_at_free_position(PhysicalKind::Storage);
    let server = e
        .elements()
        .iter()
        .find(|x| x.kind == PhysicalKind::Server)
        .unwrap()
        .id
        .clone();
    let database = e
        .elements()
        .iter()
        .find(|x| x.kind == PhysicalKind::Database)
        .unwrap()
        .id
        .clone();
    let storage = e
        .elements()
        .iter()
        .find(|x| x.kind == PhysicalKind::Storage)
        .unwrap()
        .id
        .clone();
    e.add_connection(&server, &database);
    assert_eq!(
        e.announcement,
        "Arrow from Server to Database added, over TCP:5432."
    );
    e.add_connection(&server, &storage);
    assert_eq!(e.connections()[1].props.tag(), "TCP:445");
    e.add_connection(&database, &server);
    assert_eq!(e.connections()[2].props.tag(), "HTTPS:443");
}

#[test]
fn firewalls_stand_on_their_own() {
    let mut e = engine();
    let mut elements = e.elements().to_vec();
    let mut firewall = elements[0].clone();
    firewall.id = id("fw");
    firewall.kind = PhysicalKind::Firewall;
    firewall.parent_id = Some(id("id2"));
    elements.push(firewall);
    e.set_elements(elements);
    assert_eq!(e.element(&id("fw")).unwrap().parent_id, None);
}

#[test]
fn instance_counts_are_validated() {
    let e = engine();
    let mut server = e.elements()[0].clone();
    server.kind = PhysicalKind::Server;
    server.props.instance_count = Some(InstanceCount::Exactly(0));
    assert!(Physical::validate_element(&server).is_err());
    server.props.instance_count = Some(InstanceCount::Between(100, 50));
    assert!(Physical::validate_element(&server).is_err());
    for ok in [
        InstanceCount::Exactly(3),
        InstanceCount::AtLeast(50),
        InstanceCount::Between(50, 100),
    ] {
        server.props.instance_count = Some(ok);
        assert!(Physical::validate_element(&server).is_ok());
    }
}

#[test]
fn an_icon_dropped_in_a_zone_goes_in_it_and_an_aws_group_is_a_zone() {
    let mut e = engine();
    let icon = |id| crate::icons::icon(id).unwrap();
    add_icon(
        &mut e,
        icon("aws:amazon-ec2"),
        Some(Point::new(300.0, 420.0)),
    );
    let ec2 = e.selected().unwrap().el.clone();
    assert_eq!(ec2.kind, PhysicalKind::Icon);
    assert_eq!(ec2.parent_id, Some(id("id3")));
    assert!(e.announcement.contains("Amazon EC2"), "{}", e.announcement);
    add_icon(
        &mut e,
        icon("aws-grp:region"),
        Some(Point::new(1200.0, 420.0)),
    );
    let region = e.selected().unwrap().el.clone();
    assert_eq!(
        (region.kind, &*region.label),
        (PhysicalKind::Zone, "Region")
    );
    assert_eq!(region.props.icon_id.as_deref(), Some("aws-grp:region"));
    // Round what's there, so an overlay, but not in a network.
    assert!(region.props.overlay);
    add_icon(
        &mut e,
        icon("aws-grp:public-subnet"),
        Some(Point::new(300.0, 420.0)),
    );
    let subnet = e.selected().unwrap().el.clone();
    assert_eq!(subnet.parent_id, Some(id("id2")));
    assert!(!subnet.props.overlay);
}

#[test]
fn an_arrow_to_an_icon_starts_with_its_services_protocol() {
    let mut e = engine();
    e.select(&id("id3"));
    e.add_at_free_position(PhysicalKind::Server);
    let server = e.selection[0].clone();
    for (icon, tag) in [
        ("aws:amazon-redshift", "TCP:5439"),
        ("aws:amazon-efs", "NFS:2049"),
        ("gcp:alloydb", "TCP:5432"),
        ("gcp:cloud-run", "HTTPS:443"),
    ] {
        e.select(&id("id3"));
        add_icon(&mut e, crate::icons::icon(icon).unwrap(), None);
        let added = e.selection[0].clone();
        let arrow = e.add_connection(&server, &added).unwrap();
        assert_eq!(e.connection(&arrow).unwrap().props.tag(), tag, "{icon}");
    }
}

#[test]
fn a_zones_usual_font_size_isnt_stored_and_an_unknown_icon_is_refused() {
    let mut e = engine();
    let zone = e.element(&id("id3")).unwrap().clone();
    let mut with = zone.clone();
    with.props.font_size = Some(ZONE_FONT_SIZE);
    Physical::apply_element(&mut e, &zone.id, with.clone(), zone.parent_id.clone());
    assert_eq!(e.element(&zone.id).unwrap().props.font_size, None);
    with.props.icon_id = Some("aws:not-real".into());
    assert!(Physical::validate_element(&with).is_err());
}

/// A zone with a server in it, and an overlay over both.
fn with_overlay() -> PEngine {
    let elements = serde_json::from_value(serde_json::json!([
        { "id": "z1", "kind": "zone", "label": "Back", "x": 40, "y": 40, "width": 400, "height": 300 },
        { "id": "z2", "kind": "zone", "label": "VPC", "overlay": true,
          "x": 60, "y": 60, "width": 400, "height": 300 },
        { "id": "s1", "kind": "server", "label": "Web", "parentId": "z2", "x": 100, "y": 100 },
    ]));
    Engine::new(elements.unwrap(), Vec::new(), PhysicalColors::default()).with_measure(&ESTIMATE)
}

#[test]
fn an_overlay_holds_nothing() {
    let mut e = with_overlay();
    // What a file puts in one is on its own.
    assert_eq!(e.laid(&id("s1")).unwrap().parent_label, None);
    // What's dropped in one goes in the zone under it.
    e.palette_drop(PhysicalKind::Server, Point::new(300.0, 200.0));
    let dropped = e.selected().unwrap().el.clone();
    assert_eq!(dropped.parent_id, Some(id("z1")));
    // A zone made an overlay lets go of what it held.
    let mut with = e.element(&id("z1")).unwrap().clone();
    with.props.overlay = true;
    Physical::apply_element(&mut e, &id("z1"), with, None);
    assert_eq!(e.element(&dropped.id).unwrap().parent_id, None);
}

#[test]
fn zones_outside_a_network_change_places_over_and_under_each_other() {
    use crate::zones::{ZoneOrder, reorder_zone, zone_order};
    let mut e = with_overlay();
    let order = |e: &PEngine| {
        let zones = e.layout().iter().filter(|l| l.el.kind.stacks());
        zones.map(|l| l.el.id.0.clone()).collect::<Vec<_>>()
    };
    let ways = |backward, forward| Some(ZoneOrder { backward, forward });
    assert_eq!(zone_order(&e, &id("z2")), ways(true, false));
    reorder_zone(&mut e, &id("z2"), true);
    assert_eq!(order(&e), ["z1", "z2"]);
    reorder_zone(&mut e, &id("z2"), false);
    assert_eq!(order(&e), ["z2", "z1"]);
    assert_eq!(e.announcement, "VPC sent backward.");
    assert_eq!(zone_order(&e, &id("z2")), ways(false, true));
    // One in a network has its place in it.
    assert_eq!(zone_order(&engine(), &id("id3")), None);
}

#[test]
fn zones_and_networks_are_sized_in_half_grid_steps() {
    let mut e = with_overlay();
    e.resize_key(&id("z2"), Corner::BottomRight, Dir::Right, false);
    e.resize_key(&id("z2"), Corner::BottomRight, Dir::Down, false);
    assert_eq!(rect(&e, "z2"), Rect::new(60.0, 60.0, 410.0, 310.0));
    let mut e = engine();
    let before = rect(&e, "id2");
    e.resize_key(&id("id2"), Corner::BottomRight, Dir::Down, false);
    let after = rect(&e, "id2");
    assert_eq!(after.height, before.height + 10.0);
    let zones: f64 = stacked_in(&e, &id("id2"))
        .iter()
        .map(|z| z.rect.height)
        .sum();
    assert_eq!(zones, after.height - 40.0);
}
