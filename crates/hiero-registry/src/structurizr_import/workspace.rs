//! The workspace: a diagram for each view, in a tree, with stable ids.

use super::{
    Context, Converted, DIAGRAM_FILE_FORMAT, DIAGRAM_FILE_VERSION, DiagramFile, DiagramFileError,
    DiagramId, FilterMode, HashMap, HashSet, ImportOptions, ImportReport, Map, ModelIndex,
    ModelType, ModelView, StoredDiagram, SubDiagram, Value, View, ViewIn, ViewKind, Workspace,
    WorkspaceImport, diagram_from_file, dynamic_view_to_c4, dynamic_view_to_sequence,
    generated_landscape, index_model, json, limits, object, ops, static_view_to_diagram, text,
};

/// A view to import, with what it's about, and the diagram it becomes.
pub(super) struct Planned {
    key: String,
    order: f64,
    kind: ViewKind,
    /// The element it's about: the system, container, or dynamic view's scope.
    scope_id: Option<String>,
    /// The view it came from, for a filtered view to filter.
    view: Option<ViewIn>,
    /// A filtered view's base, which it goes under.
    parent_key: Option<String>,
    converted: Converted,
}

/// `workspace`'s views as diagrams, with a report of what couldn't be imported, or why it
/// couldn't be imported at all.
pub fn workspace_to_diagrams(
    workspace: &Workspace,
    options: ImportOptions<'_>,
) -> Result<WorkspaceImport, String> {
    let mut report = ImportReport::default();
    for field in &options.ignored {
        report.add("Fields ArchHiero doesn’t read were left out", Some(field));
    }
    let mut context = Context {
        workspace,
        index: index_model(workspace),
        report,
        layout_from_json: options.layout_from_json,
        now: options.now,
        new_id: options
            .new_id
            .unwrap_or_else(|| Box::new(|_: &str, _: &str| DiagramId::new_v4().0)),
    };
    let chosen = |key: &str| {
        options
            .views
            .as_ref()
            .is_none_or(|v| v.iter().any(|k| k == key))
    };
    let mut planned: Vec<Planned> = Vec::new();
    let empty = hiero_core::structurizr::workspace::Views::default();
    let views = workspace.views.as_ref().unwrap_or(&empty);
    let plan = |view: ViewIn,
                kind: ViewKind,
                scope_id: Option<String>,
                context: &mut Context<'_, '_>,
                planned: &mut Vec<Planned>| {
        if !chosen(view.key()) {
            return;
        }
        let converted = match kind {
            ViewKind::Dynamic if options.dynamic_as_c4 => {
                dynamic_view_to_c4(&view, scope_id.as_deref(), context)
            }
            ViewKind::Dynamic => dynamic_view_to_sequence(&view, context),
            _ => static_view_to_diagram(&view, kind, context, None),
        };
        planned.push(Planned {
            key: view.key().to_owned(),
            order: view.model.view.order.unwrap_or(f64::MAX),
            kind,
            scope_id,
            view: Some(view),
            parent_key: None,
            converted,
        });
    };
    let model_view = |model: &ModelView| ViewIn {
        model: model.clone(),
        ..ViewIn::default()
    };
    for v in views.system_landscape_views.iter().flatten() {
        plan(
            model_view(&v.view),
            ViewKind::Landscape,
            None,
            &mut context,
            &mut planned,
        );
    }
    for v in views.system_context_views.iter().flatten() {
        let scope = v.view.software_system_id.clone();
        plan(
            model_view(&v.view),
            ViewKind::Context,
            scope,
            &mut context,
            &mut planned,
        );
    }
    for v in views.container_views.iter().flatten() {
        let mut view = model_view(&v.view);
        view.shows_other_boundaries = v.external_software_system_boundaries_visible == Some(true);
        let scope = v.view.software_system_id.clone();
        plan(view, ViewKind::Container, scope, &mut context, &mut planned);
    }
    for v in views.component_views.iter().flatten() {
        let mut view = model_view(&v.view);
        view.container_id = Some(v.container_id.clone());
        view.shows_other_boundaries = v.external_container_boundaries_visible == Some(true);
        plan(
            view,
            ViewKind::Component,
            Some(v.container_id.clone()),
            &mut context,
            &mut planned,
        );
    }
    for v in views.custom_views.iter().flatten() {
        plan(
            model_view(v),
            ViewKind::Custom,
            None,
            &mut context,
            &mut planned,
        );
    }
    for v in views.dynamic_views.iter().flatten() {
        let scope = v.element_id.clone();
        plan(
            model_view(&v.view),
            ViewKind::Dynamic,
            scope,
            &mut context,
            &mut planned,
        );
    }
    for v in views.deployment_views.iter().flatten() {
        let mut view = model_view(&v.view);
        view.environment = Some(v.environment.clone());
        let scope = v.view.software_system_id.clone();
        plan(
            view,
            ViewKind::Deployment,
            scope,
            &mut context,
            &mut planned,
        );
    }
    let filters: Vec<_> = views
        .filtered_views
        .iter()
        .flatten()
        .filter(|f| chosen(&f.view.key))
        .cloned()
        .collect();
    if options.filtered_as_diagrams {
        let made = filtered_diagrams(&filters, &planned, &mut context);
        planned.extend(made);
    }
    for view in views.image_views.iter().flatten() {
        context
            .report
            .add("Image views aren’t imported", Some(&view.view.key));
    }
    for theme in views
        .configuration
        .iter()
        .flat_map(|c| c.themes.iter().flatten())
    {
        context.report.add(
            "Themes weren’t applied, as their icons weren’t fetched",
            Some(theme),
        );
    }
    if has_documentation(workspace) {
        context
            .report
            .add("Documentation and decision records aren’t imported", None);
    }
    if planned.is_empty() && context.index.elements().is_empty() {
        return Err("The workspace has nothing in it to import.".into());
    }
    planned.sort_by(|a, b| a.order.total_cmp(&b.order));

    // The top: the default view if it's a landscape, else the first landscape, else the
    // default view, else the only view about the whole model or a system as a whole, else the
    // first. A landscape of the whole model is made for the top only when several views would
    // need one.
    let default_key = views
        .configuration
        .as_ref()
        .and_then(|c| c.default_view.clone());
    let is_default = |p: &Planned| Some(&p.key) == default_key.as_ref();
    let landscape_at = |pred: &dyn Fn(&Planned) -> bool| {
        planned
            .iter()
            .position(|p| p.kind == ViewKind::Landscape && pred(p))
    };
    let top_level: Vec<usize> = planned
        .iter()
        .enumerate()
        .filter(|(_, p)| {
            p.parent_key.is_none()
                && (matches!(p.kind, ViewKind::Context | ViewKind::Custom)
                    || (matches!(p.kind, ViewKind::Dynamic | ViewKind::Deployment)
                        && p.scope_id.is_none()))
        })
        .map(|(i, _)| i)
        .collect();
    let root_at = landscape_at(&is_default)
        .or_else(|| landscape_at(&|_| true))
        .or_else(|| {
            planned
                .iter()
                .position(|p| is_default(p) && p.parent_key.is_none())
        })
        .or_else(|| (top_level.len() == 1).then(|| top_level[0]))
        .or_else(|| {
            top_level
                .is_empty()
                .then(|| planned.iter().position(|p| p.parent_key.is_none()))
                .flatten()
        });
    let (mut all, root) = match root_at {
        Some(at) => (planned, at),
        None => {
            let converted = generated_landscape(&mut context);
            let mut all = vec![Planned {
                key: String::new(),
                order: -1.0,
                kind: ViewKind::Landscape,
                scope_id: None,
                view: None,
                parent_key: None,
                converted,
            }];
            all.extend(planned);
            (all, 0)
        }
    };

    distinct_names(&mut all);
    let parent_of = parents(&all, root, &context.index, default_key.as_deref());
    if !options.filtered_as_diagrams {
        add_filtered_scenes(&filters, &mut all, &mut context);
    }
    linked(&mut all, &context.index, default_key.as_deref());

    // Each diagram after the one it's under.
    let mut ordered: Vec<(usize, Option<usize>)> = Vec::new();
    let mut queue = std::collections::VecDeque::from([root]);
    while let Some(at) = queue.pop_front() {
        ordered.push((at, parent_of[at]));
        queue.extend((0..all.len()).filter(|&i| i != root && parent_of[i] == Some(at)));
    }
    let id_of = |i: usize| {
        all[i]
            .converted
            .diagram
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let mut made: Vec<(StoredDiagram, Option<String>)> = Vec::new();
    for (at, parent) in ordered {
        let diagram = &all[at].converted.diagram;
        let name = all[at].converted.name().to_owned();
        let file = json!({
            "format": DIAGRAM_FILE_FORMAT,
            "version": DIAGRAM_FILE_VERSION,
            "diagram": Value::Object(diagram.clone()),
        });
        let mut stored = diagram_from_file(&file).map_err(|DiagramFileError(e)| {
            format!("“{name}” couldn’t be made into a diagram: {e}")
        })?;
        // Arranged as the type arranges it, such as a sequence diagram's participants in a row.
        let ops = ops(stored.meta.diagram_type);
        if let Ok(arranged) = ops.arranged(&stored.content, &stored.colors) {
            stored.content = arranged;
        }
        made.push((stored, parent.map(id_of)));
    }
    let mut made = made.into_iter();
    let (top, _) = made
        .next()
        .ok_or("The workspace has nothing in it to import.")?;
    Ok(WorkspaceImport {
        files: DiagramFile {
            diagram: top,
            sub_diagrams: made
                .map(|(diagram, parent)| SubDiagram {
                    parent: DiagramId(parent.unwrap_or_default()),
                    diagram,
                })
                .collect(),
        },
        report: context.report.lines(),
    })
}

/// The view each view goes under, by index. Of several views of the same kind about the same
/// element, the default one, else the first, is the one the element links to, and the others
/// sit beside it.
pub(super) fn parents(
    all: &[Planned],
    root: usize,
    index: &ModelIndex,
    default_key: Option<&str>,
) -> Vec<Option<usize>> {
    let primary = primary_views(all, default_key);
    let system_of = |id: Option<&str>| {
        id.and_then(|id| index.element(id))
            .and_then(|e| e.parent_id.clone())
    };
    let view_of = |kind: ViewKind, id: Option<&str>| {
        id.and_then(|id| primary.get(&(kind_key(kind), id.to_owned())).copied())
    };
    all.iter()
        .enumerate()
        .map(|(i, view)| {
            if i == root {
                return None;
            }
            if let Some(parent_key) = &view.parent_key {
                return Some(
                    all.iter()
                        .position(|p| p.key == *parent_key)
                        .unwrap_or(root),
                );
            }
            let scope = view.scope_id.as_deref();
            let parent = match view.kind {
                ViewKind::Container => view_of(ViewKind::Context, scope),
                ViewKind::Component => {
                    let system = system_of(scope);
                    view_of(ViewKind::Container, system.as_deref())
                        .or_else(|| view_of(ViewKind::Context, system.as_deref()))
                }
                ViewKind::Deployment => view_of(ViewKind::Container, scope)
                    .or_else(|| view_of(ViewKind::Context, scope)),
                ViewKind::Dynamic => {
                    match scope.and_then(|s| index.element(s)).map(|e| e.model_type) {
                        Some(ModelType::Container) => {
                            let system = system_of(scope);
                            view_of(ViewKind::Component, scope)
                                .or_else(|| view_of(ViewKind::Container, system.as_deref()))
                                .or_else(|| view_of(ViewKind::Context, system.as_deref()))
                        }
                        Some(ModelType::SoftwareSystem) => view_of(ViewKind::Container, scope)
                            .or_else(|| view_of(ViewKind::Context, scope)),
                        _ => None,
                    }
                }
                _ => None,
            }
            .unwrap_or(root);
            Some(if parent == i { root } else { parent })
        })
        .collect()
}

/// A kind of view as the primary views are keyed by it: a filtered view as a diagram is of
/// its base's kind.
pub(super) const fn kind_key(kind: ViewKind) -> u8 {
    kind as u8
}

/// The view elements link to, for each kind of view and element, by index.
pub(super) fn primary_views(
    all: &[Planned],
    default_key: Option<&str>,
) -> HashMap<(u8, String), usize> {
    let mut sorted: Vec<usize> = (0..all.len()).collect();
    sorted.sort_by(|&a, &b| {
        let default = |i: usize| Some(all[i].key.as_str()) == default_key;
        default(b)
            .cmp(&default(a))
            .then(all[a].order.total_cmp(&all[b].order))
    });
    let mut primary = HashMap::new();
    for i in sorted {
        if let Some(scope) = &all[i].scope_id {
            primary
                .entry((kind_key(all[i].kind), scope.clone()))
                .or_insert(i);
        }
    }
    primary
}

/// Each view's diagram with its elements linking to the diagrams that detail them: a system
/// to its context view, or from its context view, to its container view, and a container to
/// its component view.
pub(super) fn linked(all: &mut [Planned], index: &ModelIndex, default_key: Option<&str>) {
    let primary = primary_views(all, default_key);
    let ids: Vec<String> = all
        .iter()
        .map(|p| {
            text(&p.converted.diagram, "id")
                .unwrap_or_default()
                .to_owned()
        })
        .collect();
    let kinds: Vec<ViewKind> = all.iter().map(|p| p.kind).collect();
    let detail_of = |model_id: &str, at: usize| -> Option<usize> {
        let get = |kind: ViewKind| primary.get(&(kind_key(kind), model_id.to_owned())).copied();
        let candidates = match index.element(model_id).map(|e| e.model_type) {
            Some(ModelType::SoftwareSystem) => {
                vec![get(ViewKind::Context), get(ViewKind::Container)]
            }
            Some(ModelType::Container) => vec![get(ViewKind::Component)],
            _ => vec![],
        };
        candidates.into_iter().flatten().find(|&c| {
            c != at && !(kinds[at] == ViewKind::Container && kinds[c] == ViewKind::Context)
        })
    };
    for at in 0..all.len() {
        if all[at].kind == ViewKind::Dynamic {
            continue;
        }
        let links: Vec<(usize, String)> = all[at]
            .converted
            .elements()
            .iter()
            .enumerate()
            .filter(|(_, e)| text(object(e), "kind") != Some("boundary"))
            .filter_map(|(i, e)| {
                let model_id = all[at].converted.model_id_of(text(object(e), "id")?)?;
                Some((i, ids[detail_of(model_id, at)?].clone()))
            })
            .collect();
        if let Some(Value::Array(elements)) = all[at].converted.diagram.get_mut("elements") {
            for (i, id) in links {
                if let Some(element) = elements[i].as_object_mut() {
                    element.insert("subDiagramId".into(), json!(id));
                }
            }
        }
    }
}

/// Each filtered view as a diagram of its own, under the diagram of the view it filters: that
/// view, with the elements the filter keeps, by their tags, and the relationships between
/// them. Deployment nodes are kept, as what's deployed on them is what's filtered.
pub(super) fn filtered_diagrams(
    filters: &[hiero_core::structurizr::workspace::FilteredView],
    planned: &[Planned],
    context: &mut Context<'_, '_>,
) -> Vec<Planned> {
    let mut made = Vec::new();
    for filter in filters {
        let base = planned.iter().find(|p| p.key == filter.base_view_key);
        let Some((base, base_view)) = base
            .filter(|b| b.kind != ViewKind::Dynamic)
            .and_then(|b| Some((b, b.view.as_ref()?)))
        else {
            context.report.add(
                "Filtered views of views that weren’t imported were left out",
                Some(&filter.view.key),
            );
            continue;
        };
        let wanted: HashSet<&str> = filter.tags.iter().flatten().map(String::as_str).collect();
        let include = filter.mode == FilterMode::Include;
        let kept: HashSet<String> = base_view
            .model
            .elements
            .iter()
            .flatten()
            .filter_map(|placed| context.index.element(&placed.id))
            .filter(|entry| {
                entry.model_type == ModelType::DeploymentNode
                    || entry.tags.iter().any(|t| wanted.contains(t.as_str())) == include
            })
            .map(|entry| entry.id.clone())
            .collect();
        let mut view = base_view.clone();
        view.model.view = View {
            key: filter.view.key.clone(),
            order: filter.view.order,
            title: filter.view.title.clone(),
            name: Some(
                filter
                    .view
                    .name
                    .clone()
                    .unwrap_or_else(|| format!("Filtered: {}", base.converted.name())),
            ),
            description: filter
                .view
                .description
                .clone()
                .or_else(|| base_view.model.view.description.clone()),
            properties: base_view.model.view.properties.clone(),
            generated_key: None,
        };
        view.model.animations = Some(Vec::new());
        view.model.elements = Some(
            base_view
                .model
                .elements
                .iter()
                .flatten()
                .filter(|e| kept.contains(&e.id))
                .cloned()
                .collect(),
        );
        view.model.relationships = Some(
            base_view
                .model
                .relationships
                .iter()
                .flatten()
                .filter(|r| {
                    context.index.relationship(&r.id).is_some_and(|e| {
                        kept.contains(&e.relationship.source_id)
                            && kept.contains(&e.relationship.destination_id)
                    })
                })
                .cloned()
                .collect(),
        );
        let converted = static_view_to_diagram(&view, base.kind, context, None);
        made.push(Planned {
            key: filter.view.key.clone(),
            order: filter.view.order.unwrap_or(f64::MAX),
            kind: base.kind,
            scope_id: None,
            view: None,
            parent_key: Some(base.key.clone()),
            converted,
        });
    }
    made
}

/// Each filtered view as a scene on the diagram of the view it filters: a tag holding the
/// elements it keeps, and a scene showing it. Elements it doesn't keep that are in no other
/// tag are put in a tag of their own, so the scene hides them. A last scene, Everything, shows
/// the whole view, as viewing starts on the last scene.
pub(super) fn add_filtered_scenes(
    filters: &[hiero_core::structurizr::workspace::FilteredView],
    all: &mut [Planned],
    context: &mut Context<'_, '_>,
) {
    for base in all.iter_mut() {
        let mine: Vec<_> = filters
            .iter()
            .filter(|f| f.base_view_key == base.key)
            .collect();
        if mine.is_empty() {
            continue;
        }
        let diagram = &mut base.converted.diagram;
        let list = |key: &str, diagram: &Map<String, Value>| -> Vec<Value> {
            diagram
                .get(key)
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
        };
        let mut tags = list("tags", diagram);
        let mut scenes = list("scenes", diagram);
        let elements = list("elements", diagram);
        let mut in_tags: Vec<Vec<String>> = elements
            .iter()
            .map(|e| {
                e.get("tags")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .collect();
        for (i, filter) in mine.iter().enumerate() {
            let name = filter
                .view
                .title
                .clone()
                .unwrap_or_else(|| filter.view.key.clone());
            let tag_id = format!("filter-{}", i + 1);
            tags.push(json!({"id": tag_id, "name": unique_name(&name, &tags)}));
            let scene_name = unique_name(&name, &scenes);
            scenes.push(json!({"id": format!("scene-filter-{}", i + 1), "name": scene_name, "tags": [tag_id]}));
            let wanted: HashSet<&str> = filter.tags.iter().flatten().map(String::as_str).collect();
            for (at, element) in elements.iter().enumerate() {
                let element = object(element);
                let model_id = text(element, "id")
                    .and_then(|id| base.converted.model_ids.iter().find(|(e, _)| e == id))
                    .map(|(_, m)| m.as_str());
                if text(element, "kind") == Some("boundary") {
                    continue;
                }
                let Some(model_id) = model_id else {
                    continue;
                };
                let has = context
                    .index
                    .element(model_id)
                    .is_some_and(|e| e.tags.iter().any(|t| wanted.contains(t.as_str())));
                if has == (filter.mode == FilterMode::Include) {
                    in_tags[at].push(tag_id.clone());
                }
            }
        }
        let untagged: Vec<usize> = elements
            .iter()
            .enumerate()
            .filter(|(at, e)| {
                text(object(e), "kind") != Some("boundary") && in_tags[*at].is_empty()
            })
            .map(|(at, _)| at)
            .collect();
        if !untagged.is_empty() {
            let name = unique_name("Filtered out", &tags);
            tags.push(json!({"id": "filter-rest", "name": name}));
            for at in untagged {
                in_tags[at].push("filter-rest".into());
            }
        }
        // Viewing starts on the last scene, which is the whole view again.
        let all_tags: Vec<Value> = tags.iter().filter_map(|t| t.get("id").cloned()).collect();
        let everything = unique_name("Everything", &scenes);
        scenes.push(json!({"id": "scene-filter-all", "name": everything, "tags": all_tags}));
        let elements: Vec<Value> = elements
            .into_iter()
            .zip(in_tags)
            .map(|(mut e, t)| {
                if !t.is_empty()
                    && let Some(e) = e.as_object_mut()
                {
                    e.insert("tags".into(), json!(t));
                }
                e
            })
            .collect();
        diagram.insert("tags".into(), Value::Array(tags));
        diagram.insert("scenes".into(), Value::Array(scenes));
        diagram.insert("elements".into(), Value::Array(elements));
    }
    for filter in filters {
        if !all.iter().any(|p| p.key == filter.base_view_key) {
            context.report.add(
                "Filtered views of views that weren’t imported were left out",
                Some(&filter.view.key),
            );
        }
    }
}

/// Gives diagrams that would share a name, such as two views of the same system's containers
/// named after it by Structurizr, their view's key after it: "Container View: Shop
/// (Payments)".
pub(super) fn distinct_names(all: &mut [Planned]) {
    let mut count: HashMap<String, usize> = HashMap::new();
    for p in all.iter() {
        *count.entry(p.converted.name().to_lowercase()).or_default() += 1;
    }
    for view in all.iter_mut() {
        let name = view.converted.name().to_owned();
        if !view.key.is_empty() && count[&name.to_lowercase()] > 1 {
            let suffix = format!(" ({})", view.key);
            let room = limits::NAME.saturating_sub(suffix.chars().count());
            let named: String = name.chars().take(room).collect::<String>() + &suffix;
            view.converted.diagram.insert("name".into(), json!(named));
        }
    }
}

/// `name`, cut to a tag's or scene's length, and numbered when another has it, ignoring case.
pub(super) fn unique_name(name: &str, taken: &[Value]) -> String {
    let cut = |text: &str, max: usize| text.trim().chars().take(max).collect::<String>();
    let used: HashSet<String> = taken
        .iter()
        .filter_map(|t| t.get("name").and_then(Value::as_str))
        .map(str::to_lowercase)
        .collect();
    let mut candidate = cut(name, limits::TAG_NAME);
    if candidate.is_empty() {
        candidate = "Filter".into();
    }
    let mut n = 2;
    while used.contains(&candidate.to_lowercase()) {
        let suffix = format!(" ({n})");
        candidate = cut(name, limits::TAG_NAME - suffix.chars().count()) + &suffix;
        n += 1;
    }
    candidate
}

pub(super) fn has_documentation(workspace: &Workspace) -> bool {
    let some = |d: Option<&hiero_core::structurizr::workspace::Documentation>| {
        d.is_some_and(|d| {
            d.sections.as_ref().is_some_and(|s| !s.is_empty())
                || d.decisions.as_ref().is_some_and(|s| !s.is_empty())
        })
    };
    some(workspace.documentation.as_ref())
        || workspace
            .model
            .iter()
            .flat_map(|m| m.software_systems.iter().flatten())
            .any(|s| {
                some(s.documentation.as_ref())
                    || s.containers
                        .iter()
                        .flatten()
                        .any(|c| some(c.documentation.as_ref()))
            })
}

/// Ids made from each view's key and the workspace, the same each time it's imported, so
/// importing it again updates its diagrams.
pub fn stable_ids(workspace: &Workspace) -> impl FnMut(&str, &str) -> String + '_ {
    move |key, diagram_type| hiero_core::structurizr::ids::import_id(workspace, key, diagram_type)
}
