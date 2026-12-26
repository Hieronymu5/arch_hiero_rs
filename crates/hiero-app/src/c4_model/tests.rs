use super::*;

#[test]
fn colours_the_palette_from_the_workspaces_styles() {
    let workspace: Workspace = serde_json::from_value(serde_json::json!({
        "name": "W",
        "views": { "configuration": { "styles": { "elements": [
            { "tag": "Person", "background": "#ffe599" },
            { "tag": "Software System", "background": "#2e7d32" },
            { "tag": "Container", "stroke": "#123456" },
        ] } } }
    }))
    .unwrap();
    let context = palette_for(ModelViewKind::Context);
    let colors = palette_colors(&workspace, &context);
    let by_label = |label: &str| {
        let (index, _) = context
            .iter()
            .find(|(i, l)| l.unwrap_or_else(|| hiero_c4::model::PALETTE[*i].entry_label()) == label)
            .unwrap();
        colors[index].clone()
    };
    // A yellow background itself; the C4 colour nearest a background, by its border.
    assert_eq!(by_label("Person"), "#ffe599");
    assert_eq!(
        by_label("Software System"),
        hiero_core::palette::GREEN.border
    );
    // Unstyled: blue's border.
    assert_eq!(by_label("Element"), hiero_core::palette::BLUE.border);
    let container = palette_for(ModelViewKind::Container);
    let colors = palette_colors(&workspace, &container);
    assert_eq!(colors[&container[0].0], "#123456");
}

#[test]
fn back_returns_to_the_view_a_link_was_followed_from() {
    let bakery = hiero_store::seed_diagrams()
        .into_iter()
        .find(|d| d.meta.name == "Bakery & Coffee Shop")
        .unwrap();
    let mut model = ModelEditor::new(&bakery);
    let start = model.view.clone().unwrap();
    assert_eq!(start.kind, ModelViewKind::Deployment);
    // Nothing followed yet: Back leaves the model.
    assert!(!model.go_back());
    let index = index_model(&model.workspace);
    let api = index
        .elements()
        .iter()
        .find(|e| e.name == "Middle Tier API" && e.model_type == ModelType::Container)
        .unwrap()
        .id
        .clone();
    model.follow_to(ModelViewChoice::of(ModelViewKind::Component, &api));
    assert_eq!(model.view.as_ref().unwrap().kind, ModelViewKind::Component);
    assert!(model.go_back());
    assert_eq!(model.view, Some(start));
    assert!(!model.go_back());
}
