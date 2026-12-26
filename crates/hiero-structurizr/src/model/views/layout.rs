//! View element selection, layout persistence, view keys, and implied relationships.

use super::{
    BTreeSet, ColorScheme, ComponentView, ContainerView, DeploymentView, ElementView,
    HIDDEN_ELEMENTS_PROPERTY, HIDDEN_RELATIONSHIPS_PROPERTY, HashMap, HashSet, LandscapeView, Map,
    ModelIndex, ModelType, ModelView, ModelViewChoice, ModelViewKind, OVERVIEW_TYPES, Relationship,
    RelationshipView, Routing, StructurizrRouting, Value, Vertex, View, Workspace, children_of,
    each_element_mut, environment_in, from_stored, index_model, is_hidden, json, kind_word,
    relationship_style, split_hidden, stored_view, structurizr_routing, to_stored,
};

/// The elements a view of `choice` shows: everything at its level, joined to anything or not.
/// The whole model's context: every person, system, and custom element. A system's container
/// view: its containers, and every person, other system, and custom element. A container's
/// component view: its components, its system's other containers, and every person, other
/// system, and custom element. An environment's deployment view: everything deployed in it.
/// None when what it's of isn't in the model.
pub fn view_elements(index: &ModelIndex, choice: &ModelViewChoice) -> Option<Vec<String>> {
    let mut ids: Vec<String> = Vec::new();
    let outside = |ids: &mut Vec<String>, except: Option<&str>| {
        for entry in index.elements() {
            if OVERVIEW_TYPES.contains(&entry.model_type) && Some(entry.id.as_str()) != except {
                ids.push(entry.id.clone());
            }
        }
    };
    match choice.kind {
        ModelViewKind::Context => {
            outside(&mut ids, None);
            Some(ids)
        }
        ModelViewKind::Deployment => {
            for entry in index.elements() {
                if environment_in(index, &entry.id).as_deref() == choice.environment.as_deref() {
                    ids.push(entry.id.clone());
                }
            }
            (!ids.is_empty()).then_some(ids)
        }
        kind => {
            let scope = index.element(choice.scope_id.as_deref()?)?;
            let wanted = if kind == ModelViewKind::Component {
                ModelType::Container
            } else {
                ModelType::SoftwareSystem
            };
            if scope.model_type != wanted {
                return None;
            }
            ids.extend(children_of(index, &scope.id).iter().map(|c| c.id.clone()));
            if kind == ModelViewKind::Component
                && let Some(system) = &scope.parent_id
            {
                ids.extend(
                    children_of(index, system)
                        .iter()
                        .filter(|s| s.id != scope.id)
                        .map(|s| s.id.clone()),
                );
            }
            let except = if kind == ModelViewKind::Component {
                scope.parent_id.as_deref()
            } else {
                Some(scope.id.as_str())
            };
            outside(&mut ids, except);
            Some(ids)
        }
    }
}

/// The relationships hidden from `choice`'s view, as "source->destination": only a deployment
/// view hides any.
pub fn hidden_relationships(
    stored: Option<&ModelView>,
    choice: &ModelViewChoice,
) -> HashSet<String> {
    if choice.kind != ModelViewKind::Deployment {
        return HashSet::new();
    }
    split_hidden(
        stored
            .and_then(|v| v.view.properties.as_ref())
            .and_then(|p| p.get(HIDDEN_RELATIONSHIPS_PROPERTY)),
    )
    .into_iter()
    .collect()
}

/// The elements hidden from `choice`'s view, by id: only a deployment view hides any.
pub fn hidden_elements(stored: Option<&ModelView>, choice: &ModelViewChoice) -> HashSet<String> {
    if choice.kind != ModelViewKind::Deployment {
        return HashSet::new();
    }
    split_hidden(
        stored
            .and_then(|v| v.view.properties.as_ref())
            .and_then(|p| p.get(HIDDEN_ELEMENTS_PROPERTY)),
    )
    .into_iter()
    .collect()
}

/// The elements `choice`'s view shows, those hidden from it left out, with what's in them.
pub fn shown_elements(
    index: &ModelIndex,
    stored: Option<&ModelView>,
    choice: &ModelViewChoice,
) -> Option<Vec<String>> {
    let hidden = hidden_elements(stored, choice);
    let ids = view_elements(index, choice)?;
    Some(
        ids.into_iter()
            .filter(|id| !is_hidden(index, &hidden, id))
            .collect(),
    )
}

/// `workspace` with `places`, where each element of `choice`'s view is in Structurizr's units,
/// by its model id, kept in the workspace's own view of the same kind and scope, with the
/// model's relationships between them. The view stops laying itself out, as it's been
/// arranged by hand. A view is added when there's none, keyed after what it's of. The same
/// workspace when nothing moved.
pub fn with_view_places(
    workspace: &Workspace,
    choice: &ModelViewChoice,
    places: &[(String, f64, f64)],
) -> Workspace {
    let element_views: Vec<ElementView> = places
        .iter()
        .map(|(id, x, y)| ElementView {
            id: id.clone(),
            x: Some(*x),
            y: Some(*y),
        })
        .collect();
    let stored = stored_view(workspace, choice);
    let same = stored.is_some_and(|s| {
        s.automatic_layout.is_none()
            && s.elements.as_ref().is_some_and(|e| {
                e.len() == element_views.len()
                    && element_views.iter().all(|p| e.iter().any(|q| q == p))
            })
    });
    if same {
        return workspace.clone();
    }
    let hidden = hidden_relationships(stored, choice);
    let ids: HashSet<&str> = places.iter().map(|(id, ..)| id.as_str()).collect();
    let shown = |r: &Relationship| {
        ids.contains(r.source_id.as_str())
            && ids.contains(r.destination_id.as_str())
            && !hidden.contains(&format!("{}->{}", r.source_id, r.destination_id))
    };
    let own = index_model(workspace);
    let mut relationship_views: Vec<RelationshipView> = own
        .relationships()
        .iter()
        .map(|r| &r.relationship)
        .filter(|r| shown(r))
        .map(|r| kept_line(stored, &r.item.id))
        .collect();
    // Implied relationships, which the view keeps only for their lines, while they're shown.
    let full = index_model(&with_implied_relationships(workspace));
    relationship_views.extend(
        stored
            .and_then(|v| v.relationships.as_ref())
            .into_iter()
            .flatten()
            .filter(|kept| {
                own.relationship(&kept.id).is_none()
                    && has_line(kept)
                    && full
                        .relationship(&kept.id)
                        .is_some_and(|r| shown(&r.relationship))
            })
            .cloned(),
    );
    let key = new_view_key(workspace, choice);
    let mut next = workspace.clone();
    let views = next.views.get_or_insert_with(Default::default);
    let placed = |view: &mut ModelView| {
        view.automatic_layout = None;
        view.elements = Some(element_views.clone());
        view.relationships = Some(relationship_views.clone());
    };
    let fresh = || ModelView {
        view: View {
            key: key.clone(),
            ..View::default()
        },
        elements: Some(element_views.clone()),
        relationships: Some(relationship_views.clone()),
        ..ModelView::default()
    };
    match choice.kind {
        ModelViewKind::Context => {
            let list = views.system_landscape_views.get_or_insert_with(Vec::new);
            match list.first_mut() {
                Some(v) => placed(&mut v.view),
                None => list.push(LandscapeView {
                    view: fresh(),
                    ..LandscapeView::default()
                }),
            }
        }
        ModelViewKind::Container => {
            let list = views.container_views.get_or_insert_with(Vec::new);
            match list
                .iter_mut()
                .find(|v| v.view.software_system_id == choice.scope_id)
            {
                Some(v) => placed(&mut v.view),
                None => list.push(ContainerView {
                    view: ModelView {
                        software_system_id: choice.scope_id.clone(),
                        ..fresh()
                    },
                    ..ContainerView::default()
                }),
            }
        }
        ModelViewKind::Component => {
            let list = views.component_views.get_or_insert_with(Vec::new);
            match list
                .iter_mut()
                .find(|v| Some(&v.container_id) == choice.scope_id.as_ref())
            {
                Some(v) => placed(&mut v.view),
                None => list.push(ComponentView {
                    view: fresh(),
                    container_id: choice.scope_id.clone().unwrap_or_default(),
                    ..ComponentView::default()
                }),
            }
        }
        ModelViewKind::Deployment => {
            let environment = choice.environment.clone().unwrap_or_default();
            let list = views.deployment_views.get_or_insert_with(Vec::new);
            match list
                .iter_mut()
                .find(|v| v.environment == environment && v.view.software_system_id.is_none())
            {
                Some(v) => placed(&mut v.view),
                None => list.push(DeploymentView {
                    view: fresh(),
                    environment,
                }),
            }
        }
    }
    next
}

/// The relationship `id` as `stored` keeps it, with its line, or else as it is.
pub(super) fn kept_line(stored: Option<&ModelView>, id: &str) -> RelationshipView {
    stored
        .and_then(|v| v.relationships.as_ref())
        .and_then(|list| list.iter().find(|r| r.id == id))
        .cloned()
        .unwrap_or_else(|| RelationshipView {
            id: id.to_owned(),
            ..RelationshipView::default()
        })
}

/// Whether a relationship on a view is drawn its own way there: routed, through corners, or
/// with its text moved along it.
fn has_line(view: &RelationshipView) -> bool {
    view.routing.is_some()
        || view.vertices.as_ref().is_some_and(|v| !v.is_empty())
        || view.position.is_some()
}

/// A relationship's line edited on a view: its routing, its corners, in Structurizr's units,
/// and how far along it its text has been moved, unset on the middle.
#[derive(Debug, Clone, PartialEq)]
pub struct RouteEdit {
    pub routing: Routing,
    pub vertices: Vec<Vertex>,
    pub label_position: Option<u8>,
}

/// `workspace` with the lines of relationships edited on `choice`'s view, `routes` by
/// relationship id, kept on it: each routing and text position, left out when it's the
/// relationship style's own, and corners. As corners are only where they are beside the elements, a view with any places
/// its elements, at `places` (as `with_view_places` takes them), and stops laying itself out. The same workspace when nothing changed.
pub fn with_view_relationship_routes(
    workspace: &Workspace,
    choice: &ModelViewChoice,
    places: &[(String, f64, f64)],
    routes: &HashMap<String, RouteEdit>,
) -> Workspace {
    let stored = stored_view(workspace, choice);
    let full = with_implied_relationships(workspace);
    let full_index = index_model(&full);
    let own = index_model(workspace);
    let hidden = hidden_relationships(stored, choice);
    let ids: HashSet<&str> = places.iter().map(|(id, ..)| id.as_str()).collect();
    let configuration = workspace
        .views
        .as_ref()
        .and_then(|v| v.configuration.as_ref());
    let mut any_vertices = false;
    let mut relationships: Vec<RelationshipView> = Vec::new();
    for entry in full_index.relationships() {
        let r = &entry.relationship;
        if !ids.contains(r.source_id.as_str())
            || !ids.contains(r.destination_id.as_str())
            || hidden.contains(&format!("{}->{}", r.source_id, r.destination_id))
        {
            continue;
        }
        let mut line = kept_line(stored, &r.item.id);
        if let Some(edit) = routes.get(&r.item.id) {
            let style = relationship_style(configuration, &entry.tags, ColorScheme::Light);
            let wanted = structurizr_routing(edit.routing).unwrap_or(StructurizrRouting::Direct);
            line.routing =
                (wanted != style.routing.unwrap_or(StructurizrRouting::Direct)).then_some(wanted);
            line.vertices = (!edit.vertices.is_empty()).then(|| edit.vertices.clone());
            // Where its text sits, left out when that's where its style puts it, which is the
            // middle unless the style says.
            let wanted = f64::from(edit.label_position.unwrap_or(50).min(100));
            line.position =
                ((wanted - style.position.unwrap_or(50.0)).abs() > f64::EPSILON).then_some(wanted);
        }
        any_vertices |= line.vertices.as_ref().is_some_and(|v| !v.is_empty());
        // An implied relationship is kept only for its line.
        if own.relationship(&r.item.id).is_none() && !has_line(&line) {
            continue;
        }
        relationships.push(line);
    }
    let laid_out = stored.is_some_and(|v| v.automatic_layout.is_some());
    if stored.and_then(|v| v.relationships.as_ref()) == Some(&relationships)
        && !(any_vertices && laid_out)
    {
        return workspace.clone();
    }
    let mut next = if any_vertices || stored.is_none() {
        with_view_places(workspace, choice, places)
    } else {
        workspace.clone()
    };
    if let Some(view) = stored_view_mut(&mut next, choice) {
        view.relationships = Some(relationships);
    }
    next
}

/// The view of `choice` that `workspace` keeps, to change.
fn stored_view_mut<'a>(
    workspace: &'a mut Workspace,
    choice: &ModelViewChoice,
) -> Option<&'a mut ModelView> {
    let views = workspace.views.as_mut()?;
    match choice.kind {
        ModelViewKind::Context => views
            .system_landscape_views
            .as_mut()?
            .first_mut()
            .map(|v| &mut v.view),
        ModelViewKind::Container => views
            .container_views
            .as_mut()?
            .iter_mut()
            .find(|v| v.view.software_system_id == choice.scope_id)
            .map(|v| &mut v.view),
        ModelViewKind::Component => views
            .component_views
            .as_mut()?
            .iter_mut()
            .find(|v| Some(&v.container_id) == choice.scope_id.as_ref())
            .map(|v| &mut v.view),
        ModelViewKind::Deployment => views
            .deployment_views
            .as_mut()?
            .iter_mut()
            .find(|v| {
                Some(&v.environment) == choice.environment.as_ref()
                    && v.view.software_system_id.is_none()
            })
            .map(|v| &mut v.view),
    }
}

/// Every view key the workspace has.
pub fn view_keys(workspace: &Workspace) -> HashSet<String> {
    let value = to_stored(workspace);
    let mut keys = HashSet::new();
    if let Some(views) = value.get("views").and_then(Value::as_object) {
        for list in views.values().filter_map(Value::as_array) {
            for view in list {
                if let Some(key) = view.get("key").and_then(Value::as_str) {
                    keys.insert(key.to_owned());
                }
            }
        }
    }
    keys
}

/// What a Structurizr view's key can be made of.
pub fn is_view_key(key: &str) -> bool {
    !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// A key for a new view of `choice`, after what it's of, such as "Containers-Voyago", that no
/// other view of the workspace has.
pub fn new_view_key(workspace: &Workspace, choice: &ModelViewChoice) -> String {
    let clean = |text: &str| {
        let mut out = String::new();
        let mut dash = false;
        for c in text.chars() {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                if dash {
                    out.push('-');
                }
                dash = false;
                out.push(c);
            } else {
                dash = true;
            }
        }
        if dash {
            out.push('-');
        }
        out
    };
    let index = index_model(workspace);
    let scope_name = choice
        .scope_id
        .as_deref()
        .and_then(|s| index.element(s))
        .map(|e| clean(&e.name).trim_matches('-').to_owned())
        .unwrap_or_default();
    let base = match choice.kind {
        ModelViewKind::Context => "SystemLandscape".to_owned(),
        ModelViewKind::Deployment => {
            let environment = clean(choice.environment.as_deref().unwrap_or(""));
            format!(
                "Deployment-{}",
                if environment.is_empty() {
                    "Default"
                } else {
                    &environment
                }
            )
        }
        kind => {
            let name = if scope_name.is_empty() {
                choice.scope_id.clone().unwrap_or_default()
            } else {
                scope_name
            };
            format!(
                "{}-{name}",
                if kind == ModelViewKind::Container {
                    "Containers"
                } else {
                    "Components"
                }
            )
        }
    };
    let taken = view_keys(workspace);
    let mut key = if is_view_key(&base) {
        base.clone()
    } else {
        kind_word(choice.kind).to_owned()
    };
    let mut n = 2;
    while taken.contains(&key) {
        key = format!("{base}-{n}");
        n += 1;
    }
    key
}

/// `workspace` as ArchHiero shows it, to write as DSL that Structurizr shows the same: with
/// the relationships its relationships imply and their copies on deployed instances, as
/// Structurizr reads the DSL with implied relationships off, and each deployment view holding
/// every relationship between its elements that isn't hidden from it.
pub fn as_shown(workspace: &Workspace) -> Workspace {
    let mut full = with_implied_relationships(workspace);
    let relationships: Vec<(String, String, String)> = index_model(&full)
        .relationships()
        .iter()
        .map(|r| {
            let r = &r.relationship;
            (
                r.item.id.clone(),
                r.source_id.clone(),
                r.destination_id.clone(),
            )
        })
        .collect();
    if let Some(list) = full
        .views
        .as_mut()
        .and_then(|v| v.deployment_views.as_mut())
    {
        for view in list {
            let ids: HashSet<String> = view
                .view
                .elements
                .iter()
                .flatten()
                .map(|e| e.id.clone())
                .collect();
            let hidden: HashSet<String> = split_hidden(
                view.view
                    .view
                    .properties
                    .as_ref()
                    .and_then(|p| p.get(HIDDEN_RELATIONSHIPS_PROPERTY)),
            )
            .into_iter()
            .collect();
            let kept: HashMap<String, RelationshipView> = view
                .view
                .relationships
                .iter()
                .flatten()
                .map(|r| (r.id.clone(), r.clone()))
                .collect();
            view.view.relationships = Some(
                relationships
                    .iter()
                    .filter(|(_, s, d)| {
                        ids.contains(s) && ids.contains(d) && !hidden.contains(&format!("{s}->{d}"))
                    })
                    .map(|(id, ..)| {
                        kept.get(id).cloned().unwrap_or_else(|| RelationshipView {
                            id: id.clone(),
                            ..RelationshipView::default()
                        })
                    })
                    .collect(),
            );
        }
    }
    full
}

/// An element, then the container and system it's in.
fn lineage(index: &ModelIndex, id: &str) -> Vec<String> {
    let mut ids = Vec::new();
    let mut at = index.element(id);
    while let Some(entry) = at {
        ids.push(entry.id.clone());
        at = entry.parent_id.as_deref().and_then(|p| index.element(p));
    }
    ids
}

/// The deployment groups of `id` and the nodes it's on.
pub fn deployment_groups_of(index: &ModelIndex, id: &str) -> BTreeSet<String> {
    let mut groups = BTreeSet::new();
    let mut at = index.element(id);
    while let Some(entry) = at {
        groups.extend(entry.deployment_groups.iter().cloned());
        at = entry.parent_id.as_deref().and_then(|p| index.element(p));
    }
    groups
}

/// Whether two instances share a deployment group, or neither is in any.
pub fn same_deployment_groups(a: &BTreeSet<String>, b: &BTreeSet<String>) -> bool {
    (a.is_empty() && b.is_empty()) || a.iter().any(|g| b.contains(g))
}

/// `workspace` with the relationships its relationships imply, as Structurizr's default
/// strategy adds them: one from each of a relationship's source and the system and container
/// it's in, to each of its destination and the system and container that's in, unless one is
/// inside the other or there's one between them already, and copies of each on the instances
/// deployed of its ends in the same environment and deployment group. Each says which it was
/// implied by. A model whose DSL already implied them gains none, so it's the same either way.
pub fn with_implied_relationships(workspace: &Workspace) -> Workspace {
    let index = index_model(workspace);
    let relationships: Vec<&crate::workspace::Relationship> = index
        .relationships()
        .iter()
        .map(|r| &r.relationship)
        .collect();
    let is_static = |id: &str| index.element(id).is_some_and(|e| e.model_type.is_static());
    let mut pairs: HashSet<(String, String)> = relationships
        .iter()
        .map(|r| (r.source_id.clone(), r.destination_id.clone()))
        .collect();
    let taken: HashSet<String> = index
        .elements()
        .iter()
        .map(|e| e.id.clone())
        .chain(relationships.iter().map(|r| r.item.id.clone()))
        .collect();
    let mut next = 0;
    let mut new_id = || loop {
        next += 1;
        let id = format!("implied-{next}");
        if !taken.contains(&id) {
            return id;
        }
    };
    let mut added: Vec<Value> = Vec::new();
    let mut implied_static: Vec<Value> = Vec::new();
    let made = |id: String,
                source: &str,
                destination: &str,
                r: &crate::workspace::Relationship,
                tagged: bool| {
        let mut m = Map::new();
        m.insert("id".into(), json!(id));
        m.insert("sourceId".into(), json!(source));
        m.insert("destinationId".into(), json!(destination));
        if let Some(d) = r.description.as_deref().filter(|d| !d.is_empty()) {
            m.insert("description".into(), json!(d));
        }
        if let Some(t) = r.technology.as_deref().filter(|t| !t.is_empty()) {
            m.insert("technology".into(), json!(t));
        }
        if let Some(style) = &r.interaction_style {
            m.insert(
                "interactionStyle".into(),
                serde_json::to_value(style).unwrap_or_default(),
            );
        }
        if tagged {
            m.insert("tags".into(), json!("Relationship"));
        }
        m.insert("linkedRelationshipId".into(), json!(r.item.id));
        Value::Object(m)
    };
    for r in &relationships {
        if !is_static(&r.source_id) || !is_static(&r.destination_id) {
            continue;
        }
        let sources = lineage(&index, &r.source_id);
        let destinations = lineage(&index, &r.destination_id);
        for source in &sources {
            for destination in &destinations {
                if destinations.contains(source) || sources.contains(destination) {
                    continue;
                }
                if !pairs.insert((source.clone(), destination.clone())) {
                    continue;
                }
                let implied = made(new_id(), source, destination, r, true);
                added.push(implied.clone());
                implied_static.push(implied);
            }
        }
    }
    // Copies of static relationships, given and implied, on the instances deployed of their
    // ends, in the same environment and deployment group, unless there's one already.
    struct Deployed {
        id: String,
        of: String,
        environment: Option<String>,
        groups: BTreeSet<String>,
    }
    let instances: Vec<Deployed> = index
        .elements()
        .iter()
        .filter(|e| {
            matches!(
                e.model_type,
                ModelType::ContainerInstance | ModelType::SoftwareSystemInstance
            )
        })
        .map(|e| Deployed {
            id: e.id.clone(),
            of: e.instance_of.clone().unwrap_or_default(),
            environment: environment_in(&index, &e.id),
            groups: deployment_groups_of(&index, &e.id),
        })
        .collect();
    if !instances.is_empty() {
        let mut described: HashSet<(String, String, String)> = relationships
            .iter()
            .map(|r| {
                (
                    r.source_id.clone(),
                    r.destination_id.clone(),
                    r.description.clone().unwrap_or_default(),
                )
            })
            .collect();
        let implied_typed: Vec<crate::workspace::Relationship> = implied_static
            .iter()
            .filter_map(|v| serde_json::from_value(v.clone()).ok())
            .collect();
        let statics = relationships
            .iter()
            .copied()
            .chain(implied_typed.iter())
            .filter(|r| is_static(&r.source_id) && is_static(&r.destination_id));
        for r in statics {
            for source in instances.iter().filter(|i| i.of == r.source_id) {
                for destination in &instances {
                    if destination.of != r.destination_id
                        || source.id == destination.id
                        || source.environment != destination.environment
                        || !same_deployment_groups(&source.groups, &destination.groups)
                    {
                        continue;
                    }
                    let key = (
                        source.id.clone(),
                        destination.id.clone(),
                        r.description.clone().unwrap_or_default(),
                    );
                    if !described.insert(key) {
                        continue;
                    }
                    added.push(made(new_id(), &source.id, &destination.id, r, false));
                }
            }
        }
    }
    if added.is_empty() {
        return workspace.clone();
    }
    let mut value = to_stored(workspace);
    each_element_mut(&mut value, &mut |element| {
        let id = element
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let mine: Vec<Value> = added
            .iter()
            .filter(|r| r.get("sourceId").and_then(Value::as_str) == Some(id.as_str()))
            .cloned()
            .collect();
        if !mine.is_empty() {
            crate::model::walk::list_mut(element, "relationships").extend(mine);
        }
    });
    from_stored(Some(&value))
}

/// The relationship of `workspace` an arrow drawn between model elements `source` and
/// `destination` stands for, if there's one: an implied one's, the relationship it was
/// implied by.
pub fn relationship_between(workspace: &Workspace, relationship_id: &str) -> Option<String> {
    let index = index_model(workspace);
    if index.relationship(relationship_id).is_some() {
        return Some(relationship_id.to_owned());
    }
    let full = with_implied_relationships(workspace);
    let full_index = index_model(&full);
    let mut at = full_index.relationship(relationship_id)?;
    // Back along what it was implied by, to one the model has.
    for _ in 0..8 {
        let linked = at.relationship.linked_relationship_id.as_deref()?;
        if index.relationship(linked).is_some() {
            return Some(linked.to_owned());
        }
        at = full_index.relationship(linked)?;
    }
    None
}
