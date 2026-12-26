use super::*;
use crate::layout::{components_in_order, layers_in_order};
use hiero_core::count::InstanceCount;
use hiero_core::text::EstimateText;

static ESTIMATE: EstimateText = EstimateText;

fn engine() -> DEngine {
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

fn labels_in(e: &DEngine, layer: &str) -> Vec<String> {
    components_in_order(e.elements(), &id(layer))
        .into_iter()
        .map(|c| c.label)
        .collect()
}

fn rename(e: &mut DEngine, i: &str, label: &str) {
    let label = label.to_owned();
    e.replace(&id(i), |mut el| {
        el.label = label;
        el
    });
}

#[test]
fn the_first_component_comes_with_a_layer() {
    let mut e = engine();
    e.add_at_free_position(DeployedKind::Component);
    assert_eq!(e.elements().len(), 2);
    let layer = e.laid(&id("id2")).unwrap();
    assert_eq!(
        layer.rect,
        hiero_core::geometry::Rect::new(20.0, 20.0, 860.0, 250.0)
    );
    let component = e.laid(&id("id1")).unwrap();
    assert_eq!(
        component.rect,
        hiero_core::geometry::Rect::new(40.0, 60.0, 260.0, 190.0)
    );
}

#[test]
fn a_row_with_protocols_starts_lower_to_keep_its_gap_under_the_name() {
    let mut e = engine();
    e.add_at_free_position(DeployedKind::Component);
    e.add_at_free_position(DeployedKind::Component);
    let rect = |e: &DEngine, i: &str| e.laid(&id(i)).unwrap().rect;
    assert_eq!(rect(&e, "id1").y, 60.0);
    assert_eq!(rect(&e, "id2").height, 250.0);
    // The bar stands 10 above its component, so the row moves down 10, both components
    // with it, and the layer grows by as much.
    e.replace(&id("id1"), |mut c| {
        c.props.protocols = Some(vec!["HTTPS".into()]);
        c
    });
    assert_eq!(rect(&e, "id1").y, 70.0);
    assert_eq!(rect(&e, "id3").y, 70.0);
    assert_eq!(rect(&e, "id2").height, 260.0);
}

#[test]
fn components_go_after_the_selected_one_and_swap() {
    let mut e = engine();
    e.add_at_free_position(DeployedKind::Component);
    rename(&mut e, "id1", "A");
    e.add_at_free_position(DeployedKind::Component);
    rename(&mut e, "id3", "B");
    e.select(&id("id1"));
    e.add_at_free_position(DeployedKind::Component);
    rename(&mut e, "id4", "C");
    assert_eq!(labels_in(&e, "id2"), ["A", "C", "B"]);
    e.select(&id("id4"));
    e.arrow_key(&id("id4"), Dir::Right, false);
    assert_eq!(labels_in(&e, "id2"), ["A", "B", "C"]);
    assert_eq!(e.announcement, "C, 3 of 3 in Layer.");
}

#[test]
fn components_move_between_layers_and_layers_reorder() {
    let mut e = engine();
    e.add_at_free_position(DeployedKind::Component);
    e.add_at_free_position(DeployedKind::Layer);
    e.arrow_key(&id("id1"), Dir::Down, false);
    assert_eq!(e.element(&id("id1")).unwrap().parent_id, Some(id("id3")));
    e.arrow_key(&id("id3"), Dir::Up, false);
    let order: Vec<ElementId> = layers_in_order(e.elements())
        .into_iter()
        .map(|l| l.id)
        .collect();
    assert_eq!(order, [id("id3"), id("id2")]);
}

#[test]
fn removing_a_layer_removes_its_components() {
    let mut e = engine();
    e.add_at_free_position(DeployedKind::Component);
    e.add_at_free_position(DeployedKind::Component);
    e.select(&id("id2"));
    e.delete_selection();
    assert!(e.elements().is_empty());
    assert_eq!(e.announcement, "Layer and its 2 components removed.");
}

#[test]
fn pasted_components_go_after_the_original_and_layers_bring_theirs() {
    let mut e = engine();
    e.add_at_free_position(DeployedKind::Component);
    rename(&mut e, "id1", "A");
    e.add_at_free_position(DeployedKind::Component);
    rename(&mut e, "id3", "B");
    e.select(&id("id1"));
    let clip = e.copy_selection().unwrap();
    e.paste(&clip);
    assert_eq!(labels_in(&e, "id2"), ["A", "A", "B"]);

    e.select(&id("id2"));
    let text = e.copy_selection().unwrap().to_text();
    assert!(!text.contains("connections"));
    let clip = hiero_core::clipboard::Clip::<DeployedComponent>::from_text(&text).unwrap();
    e.paste(&clip);
    let layers: Vec<ElementId> = layers_in_order(e.elements())
        .into_iter()
        .map(|l| l.id)
        .collect();
    assert_eq!(layers.len(), 2);
    assert_eq!(layers[0], id("id2"));
    assert_eq!(labels_in(&e, layers[1].as_str()), ["A", "A", "B"]);
}

#[test]
fn tech_stack_keeps_catalogue_order() {
    let mut e = engine();
    e.add_at_free_position(DeployedKind::Component);
    toggle_tech(&mut e, &id("id1"), "docker");
    toggle_tech(&mut e, &id("id1"), "aws");
    assert_eq!(
        e.element(&id("id1")).unwrap().props.tech_stack.as_deref(),
        Some(&["aws".to_owned(), "docker".to_owned()][..])
    );
    toggle_tech(&mut e, &id("id1"), "aws");
    toggle_tech(&mut e, &id("id1"), "docker");
    assert_eq!(e.element(&id("id1")).unwrap().props.tech_stack, None);
}

#[test]
fn hidden_details_read_like_the_bars() {
    let mut e = engine();
    e.add_at_free_position(DeployedKind::Component);
    e.replace(&id("id1"), |mut c| {
        c.props.protocols = Some(vec!["HTTPS".into(), "JWT".into()]);
        c.props.instance_count = Some(InstanceCount::Between(50, 100));
        c.description = Some("Serves pages\nCaches".into());
        c
    });
    let laid = e.laid(&id("id1")).unwrap().clone();
    assert_eq!(
        e.accessible_label(&laid),
        "Component, Core Component, 1 of 1 in Layer, protocols HTTPS and JWT, description: Serves pages; Caches, 50 to 100 instances"
    );
}
