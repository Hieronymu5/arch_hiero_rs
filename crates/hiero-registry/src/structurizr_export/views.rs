//! Views: each diagram as a Structurizr view, with its key, what it includes, and where things are.

use super::{
    EntryType, Exporter, HashMap, HashSet, Map, Value, ViewKind, ViewOf, add_tag, auto_layout,
    automatic_layout_of, context_title, environment_of, fold_accents, json, list, object, position,
    route_fields, text, trimmed,
};

impl Exporter {
    /// `diagram`'s view key: its own, when it has one no other view has taken, else one made
    /// from its name.
    pub(super) fn key_of(&mut self, diagram: &Map<String, Value>) -> String {
        if let Some(own) = diagram
            .get("structurizrView")
            .and_then(|v| v.get("key"))
            .and_then(Value::as_str)
            .filter(|k| !k.is_empty())
            && !self.keys.contains(&own.to_lowercase())
        {
            self.keys.insert(own.to_lowercase());
            return own.to_owned();
        }
        self.key(text(diagram, "name").unwrap_or_default())
    }

    pub(super) fn key(&mut self, name: &str) -> String {
        let folded = fold_accents(name);
        let mut base = String::new();
        let mut dash = false;
        for c in folded.chars() {
            if c.is_ascii_alphanumeric() {
                if dash && !base.is_empty() {
                    base.push('-');
                }
                dash = false;
                base.push(c);
            } else {
                dash = true;
            }
        }
        if base.is_empty() {
            base = "View".into();
        }
        let mut key = base.clone();
        let mut n = 2;
        while self.keys.contains(&key.to_lowercase()) {
            key = format!("{base}-{n}");
            n += 1;
        }
        self.keys.insert(key.to_lowercase());
        key
    }

    #[allow(clippy::too_many_lines)]
    pub(super) fn view(
        &mut self,
        diagram: &Map<String, Value>,
        elements: &[Map<String, Value>],
        resolved: &HashMap<String, Option<usize>>,
        steps: &[(Map<String, Value>, Option<usize>)],
    ) {
        let entry_of = |e: &Map<String, Value>| {
            resolved
                .get(text(e, "id").unwrap_or_default())
                .copied()
                .flatten()
        };
        let shown: Vec<(&Map<String, Value>, usize)> = elements
            .iter()
            .filter_map(|e| Some((e, entry_of(e)?)))
            .collect();
        let subtype = text(diagram, "subtype").unwrap_or("context");
        let diagram_id = text(diagram, "id").unwrap_or_default().to_owned();
        let diagram_name = text(diagram, "name").unwrap_or_default().to_owned();
        let boundaries = |kind: &str| -> Vec<(&Map<String, Value>, usize)> {
            shown
                .iter()
                .filter(|(e, _)| {
                    text(e, "kind") == Some("boundary")
                        && text(e, "boundaryType").unwrap_or("system") == kind
                })
                .copied()
                .collect()
        };
        // Of several boundaries, the one round the most elements of `kind`.
        let holding = |list: Vec<(&Map<String, Value>, usize)>, kind: &str| -> Option<usize> {
            let count = |b: &Map<String, Value>| {
                shown
                    .iter()
                    .filter(|(e, _)| {
                        text(e, "kind") == Some(kind) && text(e, "parentId") == text(b, "id")
                    })
                    .count()
            };
            let mut list = list;
            list.sort_by_key(|(b, _)| std::cmp::Reverse(count(b)));
            list.first().map(|(_, e)| *e)
        };
        // The element the diagram says it's of, when it's of the kind its view is of.
        let own_scope = diagram
            .get("structurizrView")
            .and_then(|v| v.get("scopeId"))
            .and_then(Value::as_str)
            .and_then(|id| resolved.get(id).copied().flatten());
        let own = |kind: EntryType| own_scope.filter(|&s| self.entries[s].kind == kind);
        let opened = |kind: EntryType| {
            self.opened_by
                .get(&diagram_id)
                .and_then(|list| list.iter().copied().find(|&e| self.entries[e].kind == kind))
        };
        let first_parent = |kind: EntryType| {
            shown
                .iter()
                .map(|(_, e)| *e)
                .find(|&e| self.entries[e].kind == kind)
                .and_then(|e| self.entries[e].parent)
        };
        let (mut kind, mut scope) = match subtype {
            "deployment" => (ViewKind::Deployment, None),
            "container" => (
                ViewKind::Container,
                own(EntryType::SoftwareSystem)
                    .or_else(|| holding(boundaries("system"), "container"))
                    .or_else(|| opened(EntryType::SoftwareSystem))
                    .or_else(|| first_parent(EntryType::Container)),
            ),
            "component" => (
                ViewKind::Component,
                own(EntryType::Container)
                    .or_else(|| holding(boundaries("container"), "component"))
                    .or_else(|| opened(EntryType::Container))
                    .or_else(|| first_parent(EntryType::Component)),
            ),
            "landscape" => (ViewKind::SystemLandscape, None),
            _ if !shown.is_empty()
                && shown
                    .iter()
                    .all(|(_, e)| self.entries[*e].kind == EntryType::CustomElement) =>
            {
                (ViewKind::Custom, None)
            }
            _ => {
                // A context view is of the system it's named after, as Structurizr names them,
                // else the one that opens a container diagram, else the only blue one.
                let systems: Vec<&(&Map<String, Value>, usize)> = shown
                    .iter()
                    .filter(|(e, _)| text(e, "kind") == Some("system"))
                    .collect();
                let title = context_title(&diagram_name);
                let named: Vec<_> = systems
                    .iter()
                    .filter(|(e, _)| {
                        title
                            .as_deref()
                            .is_some_and(|t| text(e, "label") == Some(t))
                    })
                    .collect();
                let detailed: Vec<_> = systems
                    .iter()
                    .filter(|(e, _)| self.opens_containers(e))
                    .collect();
                let blue: Vec<_> = systems
                    .iter()
                    .filter(|(e, _)| matches!(text(e, "color"), None | Some("blue")))
                    .collect();
                let focus = [named, detailed, blue]
                    .into_iter()
                    .find(|l| l.len() == 1)
                    .map(|l| l[0].1);
                let scope = own(EntryType::SoftwareSystem).or(focus);
                (
                    if scope.is_some() {
                        ViewKind::SystemContext
                    } else {
                        ViewKind::SystemLandscape
                    },
                    scope,
                )
            }
        };
        if matches!(kind, ViewKind::Container | ViewKind::Component) && scope.is_none() {
            self.report.add(
                if kind == ViewKind::Container {
                    "Container diagrams with nothing to show they detail became landscape views"
                } else {
                    "Component diagrams with nothing to show they detail became landscape views"
                },
                Some(&diagram_name),
            );
            kind = ViewKind::SystemLandscape;
            scope = None;
        }

        let mut ids: Vec<String> = Vec::new();
        let mut placed: Vec<Value> = Vec::new();
        let mut external_boundaries = false;
        for &(element, entry) in &shown {
            let e = &self.entries[entry];
            if ids.contains(&e.id) || (Some(entry) == scope && kind != ViewKind::SystemContext) {
                continue;
            }
            if text(element, "kind") == Some("boundary") && e.kind != EntryType::DeploymentNode {
                external_boundaries |= Some(entry) != scope;
                continue;
            }
            let not_in_scope = (kind == ViewKind::Container && Some(entry) == scope)
                || (kind == ViewKind::Component
                    && (Some(entry) == scope
                        || scope.and_then(|s| self.entries[s].parent) == Some(entry)));
            if !kind.allows(e.kind) || not_in_scope || self.clashes(entry, &ids) {
                let what = format!("{} ({diagram_name})", e.name);
                self.report.add(
                    "Elements a Structurizr view of their diagram’s kind can’t show were left out of it",
                    Some(&what),
                );
                continue;
            }
            ids.push(e.id.clone());
            placed.push(
                json!({"id": e.id, "x": position(element, "x"), "y": position(element, "y")}),
            );
        }
        if kind == ViewKind::SystemContext
            && let Some(s) = scope
            && !ids.contains(&self.entries[s].id)
        {
            ids.push(self.entries[s].id.clone());
            placed.insert(0, json!({"id": self.entries[s].id, "x": 0, "y": 0}));
        }
        let mut relationship_views: Vec<Value> = Vec::new();
        let mut added: HashSet<String> = HashSet::new();
        for (connection, r) in steps {
            let Some(r) = *r else {
                continue;
            };
            let rel = &self.relationships[r];
            if ids.contains(&self.entries[rel.source].id)
                && ids.contains(&self.entries[rel.destination].id)
                && added.insert(rel.id.clone())
            {
                let mut m = Map::new();
                m.insert("id".into(), json!(rel.id));
                route_fields(&mut m, connection);
                relationship_views.push(Value::Object(m));
            }
        }
        let key = self.key_of(diagram);
        let mut view = Map::new();
        view.insert("key".into(), json!(key));
        view.insert("title".into(), json!(diagram_name));
        if let Some(d) = trimmed(diagram, "description") {
            view.insert("description".into(), json!(d));
        }
        if let Some(s) = scope {
            let field = if kind == ViewKind::Component {
                "containerId"
            } else {
                "softwareSystemId"
            };
            view.insert(field.into(), json!(self.entries[s].id));
        }
        if kind == ViewKind::Deployment {
            view.insert("environment".into(), json!(environment_of(diagram)));
        }
        if kind == ViewKind::Container && external_boundaries {
            view.insert(
                "externalSoftwareSystemBoundariesVisible".into(),
                json!(true),
            );
        }
        if kind == ViewKind::Component && external_boundaries {
            view.insert("externalContainerBoundariesVisible".into(), json!(true));
        }
        if let Some(layout) = automatic_layout_of(diagram, self.auto_layout) {
            view.insert("automaticLayout".into(), layout);
        }
        view.insert("elements".into(), Value::Array(placed));
        view.insert("relationships".into(), Value::Array(relationship_views));
        if let Some(animations) = self.animations(diagram, elements, resolved, &ids) {
            view.insert("animations".into(), animations);
        }
        self.push_view(kind.list(), Value::Object(view));
        if self.is_top(diagram) {
            self.top_key = Some(key);
        }
        self.view_of.insert(
            diagram_id,
            ViewOf {
                ids: ids.into_iter().collect(),
            },
        );
    }

    /// Whether `element`, a system, opens a container diagram.
    pub(super) fn opens_containers(&self, element: &Map<String, Value>) -> bool {
        let Some(sub) = text(element, "subDiagramId") else {
            return false;
        };
        self.all
            .iter()
            .any(|d| text(d, "id") == Some(sub) && text(d, "subtype") == Some("container"))
    }

    /// Whether `entry`'s parent or child is already among `ids`, which Structurizr doesn't
    /// allow.
    pub(super) fn clashes(&self, entry: usize, ids: &[String]) -> bool {
        let e = &self.entries[entry];
        if matches!(
            e.kind,
            EntryType::DeploymentNode | EntryType::InfrastructureNode
        ) || e.instance_of.is_some()
        {
            return false;
        }
        let mut parent = e.parent;
        while let Some(p) = parent {
            if ids.contains(&self.entries[p].id) {
                return true;
            }
            parent = self.entries[p].parent;
        }
        (0..self.entries.len())
            .any(|o| ids.contains(&self.entries[o].id) && self.is_ancestor(entry, o))
    }

    /// A diagram's scenes as animation steps: each shows what the scene shows that none before
    /// did.
    pub(super) fn animations(
        &mut self,
        diagram: &Map<String, Value>,
        elements: &[Map<String, Value>],
        resolved: &HashMap<String, Option<usize>>,
        ids: &[String],
    ) -> Option<Value> {
        let scenes = list(diagram, "scenes");
        if scenes.is_empty() {
            return None;
        }
        let mut seen: Vec<String> = Vec::new();
        let mut steps: Vec<Vec<String>> = Vec::new();
        for (i, scene) in scenes.iter().enumerate() {
            let scene_tags: Vec<&str> = scene
                .get("tags")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            let shown: Vec<String> = elements
                .iter()
                .filter(|e| {
                    let tags = list(e, "tags");
                    tags.is_empty()
                        || tags
                            .iter()
                            .filter_map(Value::as_str)
                            .any(|t| scene_tags.contains(&t))
                })
                .filter_map(|e| {
                    resolved
                        .get(text(e, "id").unwrap_or_default())
                        .copied()
                        .flatten()
                })
                .map(|e| self.entries[e].id.clone())
                .filter(|id| ids.contains(id))
                .collect();
            if i > 0 && seen.iter().any(|id| !shown.contains(id)) {
                self.report.add(
                    "Scenes that hide what an earlier scene showed became steps that only add",
                    text(diagram, "name"),
                );
            }
            let mut step: Vec<String> = Vec::new();
            for id in shown {
                if !seen.contains(&id) {
                    seen.push(id.clone());
                    step.push(id);
                }
            }
            if !step.is_empty() {
                steps.push(step);
            }
        }
        Some(Value::Array(
            steps
                .into_iter()
                .enumerate()
                .map(|(i, elements)| json!({"order": i + 1, "elements": elements}))
                .collect(),
        ))
    }

    /// A sequence diagram as a dynamic view, of the elements its participants are named after.
    #[allow(clippy::too_many_lines)]
    pub(super) fn sequence_diagram(
        &mut self,
        diagram: &Map<String, Value>,
        parent_id: Option<&str>,
    ) {
        let parent_ids: HashSet<String> = parent_id
            .and_then(|p| self.view_of.get(p))
            .map(|v| v.ids.clone())
            .unwrap_or_default();
        let mut participants: HashMap<String, usize> = HashMap::new();
        for element in list(diagram, "elements").iter().map(object) {
            let label = text(&element, "label").unwrap_or_default().to_owned();
            use EntryType as T;
            let types: &[EntryType] = if text(&element, "kind") == Some("actor") {
                &[T::Person]
            } else {
                &[
                    T::Component,
                    T::Container,
                    T::SoftwareSystem,
                    T::Person,
                    T::CustomElement,
                ]
            };
            let lower = label.trim().to_lowercase();
            let matches: Vec<usize> = (0..self.entries.len())
                .filter(|&e| {
                    types.contains(&self.entries[e].kind)
                        && self.entries[e].name.to_lowercase() == lower
                })
                .collect();
            let entry = matches
                .iter()
                .copied()
                .find(|&e| parent_ids.contains(&self.entries[e].id))
                .or_else(|| matches.first().copied());
            let entry = match entry {
                Some(e) => e,
                None => {
                    let kind = if text(&element, "kind") == Some("actor") {
                        T::Person
                    } else {
                        T::SoftwareSystem
                    };
                    let e = self.entry(kind, &label, None, None, None);
                    self.report.add(
                        "Participants named after nothing on a C4 diagram became people or systems",
                        Some(&label),
                    );
                    e
                }
            };
            participants.insert(text(&element, "id").unwrap_or_default().to_owned(), entry);
        }
        // In scope: the container of its components, else the system of its containers.
        let used: Vec<usize> = participants.values().copied().collect();
        let parents = |kind: EntryType| -> Vec<usize> {
            let mut out = Vec::new();
            for &e in &used {
                if self.entries[e].kind == kind
                    && let Some(p) = self.entries[e].parent
                    && !out.contains(&p)
                {
                    out.push(p);
                }
            }
            out
        };
        let (components, containers) =
            (parents(EntryType::Component), parents(EntryType::Container));
        let scope = if components.len() == 1 {
            Some(components[0])
        } else if !components.is_empty() {
            None
        } else if containers.len() == 1 {
            Some(containers[0])
        } else {
            None
        };
        let fits = |this: &Self, entry: usize| {
            let kind = this.entries[entry].kind;
            if matches!(kind, EntryType::Person | EntryType::CustomElement) {
                return true;
            }
            let Some(scope) = scope else {
                return kind == EntryType::SoftwareSystem;
            };
            if entry == scope || Some(entry) == this.entries[scope].parent {
                return false;
            }
            this.entries[scope].kind == EntryType::Container || kind != EntryType::Component
        };
        let diagram_name = text(diagram, "name").unwrap_or_default().to_owned();
        let mut steps: Vec<Value> = Vec::new();
        let mut step_ids: Vec<String> = Vec::new();
        let mut ids: Vec<String> = Vec::new();
        for message in list(diagram, "connections").iter().map(object) {
            let source = participants
                .get(text(&message, "sourceId").unwrap_or_default())
                .copied();
            let destination = participants
                .get(text(&message, "targetId").unwrap_or_default())
                .copied();
            let label = trimmed(&message, "label");
            let what = label.clone().unwrap_or_else(|| diagram_name.clone());
            let (Some(source), Some(destination)) = (source, destination) else {
                self.report.add(
                    "Messages a Structurizr dynamic view can’t show were left out",
                    Some(&what),
                );
                continue;
            };
            if source == destination
                || !fits(self, source)
                || !fits(self, destination)
                || self.is_ancestor(source, destination)
                || self.is_ancestor(destination, source)
            {
                self.report.add(
                    "Messages a Structurizr dynamic view can’t show were left out",
                    Some(&what),
                );
                continue;
            }
            if text(&message, "kind") == Some("return")
                && let Some(call) = self
                    .relationships
                    .iter()
                    .find(|r| r.source == destination && r.destination == source)
                    .map(|r| r.id.clone())
                && step_ids.contains(&call)
            {
                let mut m = Map::new();
                m.insert("id".into(), json!(call));
                if let Some(label) = &label {
                    m.insert("description".into(), json!(label));
                }
                m.insert("order".into(), json!((steps.len() + 1).to_string()));
                m.insert("response".into(), json!(true));
                steps.push(Value::Object(m));
                continue;
            }
            let wanted = label.clone().unwrap_or_default();
            let found = self
                .relationships
                .iter()
                .position(|r| {
                    r.source == source
                        && r.destination == destination
                        && r.description.as_deref().unwrap_or_default() == wanted
                })
                .or_else(|| {
                    self.relationships
                        .iter()
                        .position(|r| r.source == source && r.destination == destination)
                });
            let r = match found {
                Some(r) => r,
                None => {
                    if !self.permitted(source, destination) {
                        self.report.add(
                            "Messages a Structurizr dynamic view can’t show were left out",
                            Some(&what),
                        );
                        continue;
                    }
                    let r = self.relate(source, destination, label.as_deref(), None, None);
                    self.report.add(
                        "Messages with no matching relationship added one to the model",
                        Some(&wanted),
                    );
                    r
                }
            };
            for e in [source, destination] {
                let id = self.entries[e].id.clone();
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
            let rel = &self.relationships[r];
            let mut m = Map::new();
            m.insert("id".into(), json!(rel.id));
            if let Some(label) = label.filter(|l| Some(l) != rel.description.as_ref()) {
                m.insert("description".into(), json!(label));
            }
            m.insert("order".into(), json!((steps.len() + 1).to_string()));
            step_ids.push(rel.id.clone());
            steps.push(Value::Object(m));
        }
        let key = self.key(&diagram_name);
        let mut view = Map::new();
        view.insert("key".into(), json!(key));
        view.insert("title".into(), json!(diagram_name));
        if let Some(d) = trimmed(diagram, "description") {
            view.insert("description".into(), json!(d));
        }
        if let Some(s) = scope {
            view.insert("elementId".into(), json!(self.entries[s].id));
        }
        // Its steps are in order, but have nowhere drawn for Structurizr to place them.
        view.insert("automaticLayout".into(), auto_layout());
        view.insert(
            "elements".into(),
            Value::Array(
                ids.iter()
                    .map(|id| json!({"id": id, "x": 0, "y": 0}))
                    .collect(),
            ),
        );
        view.insert("relationships".into(), Value::Array(steps));
        self.push_view("dynamicViews", Value::Object(view));
    }

    /// Types of people and systems, such as "Customer": the word Structurizr uses for them
    /// all, when all of them have the same one, else a tag on each.
    pub(super) fn terminology(&mut self) -> Map<String, Value> {
        let mut terms = Map::new();
        for (kind, term) in [
            (EntryType::Person, "person"),
            (EntryType::SoftwareSystem, "softwareSystem"),
        ] {
            let all: Vec<usize> = (0..self.entries.len())
                .filter(|&e| self.entries[e].kind == kind)
                .collect();
            let mut names: Vec<Option<String>> = Vec::new();
            for &e in &all {
                let name = self.entries[e].type_name.clone();
                if !names.contains(&name) {
                    names.push(name);
                }
            }
            if let [Some(only)] = names.as_slice() {
                terms.insert(term.into(), json!(only));
                continue;
            }
            for e in all {
                if let Some(type_name) = self.entries[e].type_name.clone() {
                    add_tag(&mut self.entries[e].tags, &type_name);
                    self.report.add(
                        "Types of people and systems, such as [Customer], became tags",
                        Some(&type_name),
                    );
                }
            }
        }
        terms
    }
}
