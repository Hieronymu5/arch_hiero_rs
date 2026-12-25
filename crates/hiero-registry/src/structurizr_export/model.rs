//! The model: each diagram's elements and relationships as Structurizr's people, systems, containers, components, and deployment nodes.

use super::{
    DARK_TEXT, ENVIRONMENT_PROPERTY, Entry, EntryType, Exporter, GREEN, GROUP_SEPARATOR, HashMap,
    InstanceCount, Map, ORANGE, RED, Relationship, Value, add_tag, automatic_layout_of,
    built_in_tags, compare_step_orders, container_shape, environment_of, extra_shape, group_path,
    json, list, object, position, route_fields, text, trimmed,
};

impl Exporter {
    pub(super) fn entry(
        &mut self,
        kind: EntryType,
        name: &str,
        parent: Option<usize>,
        model_id: Option<&str>,
        environment: Option<&str>,
    ) -> usize {
        if let Some(&known) = model_id.and_then(|m| self.by_model_id.get(m)) {
            return known;
        }
        let place = parent.map_or_else(
            || environment.unwrap_or_default().to_owned(),
            |p| self.entries[p].id.clone(),
        );
        let path = format!("{kind:?}\u{0}{place}\u{0}{}", name.trim().to_lowercase());
        let at = if let Some(&e) = self.by_path.get(&path) {
            e
        } else {
            let id = self.new_id();
            let at = self.entries.len();
            self.entries.push(Entry {
                id,
                kind,
                name: name.trim().to_owned(),
                parent,
                children: Vec::new(),
                description: None,
                technology: None,
                metadata: None,
                group: None,
                tags: Vec::new(),
                url: None,
                properties: Vec::new(),
                perspectives: Vec::new(),
                environment: environment.map(str::to_owned),
                instances: None,
                instance_of: None,
                type_name: None,
                relationships: Vec::new(),
            });
            if let Some(p) = parent {
                self.entries[p].children.push(at);
            }
            self.by_path.insert(path, at);
            at
        };
        if let Some(m) = model_id {
            self.by_model_id.insert(m.to_owned(), at);
        }
        at
    }

    /// The element of `kind` named `name` anywhere, if there's one.
    pub(super) fn named(&self, kind: EntryType, name: &str) -> Option<usize> {
        let lower = name.trim().to_lowercase();
        self.entries
            .iter()
            .position(|e| e.kind == kind && e.name.to_lowercase() == lower)
    }

    pub(super) fn is_ancestor(&self, ancestor: usize, of: usize) -> bool {
        let mut at = self.entries[of].parent;
        while let Some(a) = at {
            if a == ancestor {
                return true;
            }
            at = self.entries[a].parent;
        }
        false
    }

    /// Whether Structurizr allows a relationship from `source` to `destination`.
    pub(super) fn permitted(&self, source: usize, destination: usize) -> bool {
        use EntryType as T;
        let (s, d) = (&self.entries[source], &self.entries[destination]);
        s.kind == T::CustomElement
            || d.kind == T::CustomElement
            || (s.kind.is_static() && d.kind.is_static())
            || (s.kind == T::DeploymentNode
                && matches!(d.kind, T::DeploymentNode | T::InfrastructureNode))
            || (s.kind == T::InfrastructureNode && !d.kind.is_static())
            || (s.instance_of.is_some() && d.kind == T::InfrastructureNode)
    }

    #[allow(clippy::too_many_lines)]
    pub(super) fn c4_diagram(&mut self, diagram: &Map<String, Value>) {
        let elements: Vec<Map<String, Value>> =
            list(diagram, "elements").iter().map(object).collect();
        let by_id: HashMap<String, usize> = elements
            .iter()
            .enumerate()
            .map(|(i, e)| (text(e, "id").unwrap_or_default().to_owned(), i))
            .collect();
        let diagram_id = text(diagram, "id").unwrap_or_default().to_owned();
        let diagram_name = text(diagram, "name").unwrap_or_default().to_owned();
        let environment = environment_of(diagram);
        let mut resolved: HashMap<String, Option<usize>> = HashMap::new();
        for i in 0..elements.len() {
            self.resolve(
                i,
                &elements,
                &by_id,
                &mut resolved,
                &diagram_id,
                &diagram_name,
                &environment,
            );
        }

        // A dynamic diagram's answer is a step back along the relationship it answers.
        let dynamic = text(diagram, "subtype") == Some("dynamic");
        let steps: Vec<(Map<String, Value>, Option<usize>)> = list(diagram, "connections")
            .iter()
            .map(object)
            .map(|connection| {
                let relationship = if dynamic && text(&connection, "kind") == Some("return") {
                    self.answered(&connection, &resolved)
                } else {
                    self.relationship(&connection, &resolved)
                };
                (connection, relationship)
            })
            .collect();
        if dynamic {
            self.dynamic_view(diagram, &elements, &resolved, &steps);
        } else {
            self.view(diagram, &elements, &resolved, &steps);
        }
    }

    #[allow(clippy::too_many_arguments, clippy::too_many_lines)]
    pub(super) fn resolve(
        &mut self,
        i: usize,
        elements: &[Map<String, Value>],
        by_id: &HashMap<String, usize>,
        resolved: &mut HashMap<String, Option<usize>>,
        diagram_id: &str,
        diagram_name: &str,
        environment: &str,
    ) -> Option<usize> {
        let element = &elements[i];
        let id = text(element, "id").unwrap_or_default().to_owned();
        if let Some(r) = resolved.get(&id) {
            return *r;
        }
        resolved.insert(id.clone(), None);
        let model_id = text(element, "modelId").map(str::to_owned);
        let model_id = model_id.as_deref();
        let label = text(element, "label").unwrap_or_default().to_owned();
        let kind = text(element, "kind").unwrap_or_default().to_owned();
        let boundary_type =
            |e: &Map<String, Value>| text(e, "boundaryType").unwrap_or("system").to_owned();
        let enclosing = |wanted: &str| -> Option<usize> {
            let mut at = text(element, "parentId")
                .and_then(|p| by_id.get(p))
                .copied();
            while let Some(a) = at {
                let b = &elements[a];
                if text(b, "kind") == Some("boundary") && boundary_type(b) == wanted {
                    return Some(a);
                }
                at = text(b, "parentId").and_then(|p| by_id.get(p)).copied();
            }
            None
        };
        let node = enclosing("deployment-node");
        let system_boundary = enclosing("system");
        let container_boundary = enclosing("container");
        let opener = |this: &Self, kind: EntryType| {
            this.opened_by
                .get(diagram_id)
                .and_then(|list| list.iter().copied().find(|&e| this.entries[e].kind == kind))
        };
        let fallback_system = |this: &mut Self| {
            let system = this.entry(EntryType::SoftwareSystem, diagram_name, None, None, None);
            this.report.add(
                "Containers drawn outside a system were put in a system named after their diagram",
                Some(diagram_name),
            );
            system
        };
        let system_of = |this: &mut Self, resolved: &mut HashMap<String, Option<usize>>| {
            system_boundary
                .and_then(|b| {
                    this.resolve(
                        b,
                        elements,
                        by_id,
                        resolved,
                        diagram_id,
                        diagram_name,
                        environment,
                    )
                })
                .or_else(|| opener(this, EntryType::SoftwareSystem))
        };
        let entry = match kind.as_str() {
            "person" => self.entry(EntryType::Person, &label, None, model_id, None),
            "element" => {
                let e = self.entry(EntryType::CustomElement, &label, None, model_id, None);
                if self.entries[e].metadata.is_none() {
                    self.entries[e].metadata = trimmed(element, "typeName");
                }
                e
            }
            "system" | "container" => {
                if let Some(node) = node {
                    let node = self.resolve(
                        node,
                        elements,
                        by_id,
                        resolved,
                        diagram_id,
                        diagram_name,
                        environment,
                    )?;
                    self.instance(element, node, diagram_name)
                } else if kind == "system" {
                    self.entry(EntryType::SoftwareSystem, &label, None, model_id, None)
                } else {
                    let system = match system_of(self, resolved) {
                        Some(s) => s,
                        None => match self
                            .named(EntryType::Container, &label)
                            .and_then(|c| self.entries[c].parent)
                        {
                            Some(s) => s,
                            None => fallback_system(self),
                        },
                    };
                    self.entry(EntryType::Container, &label, Some(system), model_id, None)
                }
            }
            "component" => {
                let container = container_boundary
                    .and_then(|b| {
                        self.resolve(
                            b,
                            elements,
                            by_id,
                            resolved,
                            diagram_id,
                            diagram_name,
                            environment,
                        )
                    })
                    .or_else(|| opener(self, EntryType::Container))
                    .or_else(|| {
                        self.named(EntryType::Component, &label)
                            .and_then(|c| self.entries[c].parent)
                    });
                let container = match container {
                    Some(c) => c,
                    None => {
                        let system = match system_of(self, resolved) {
                            Some(s) => s,
                            None => fallback_system(self),
                        };
                        let c = self.entry(
                            EntryType::Container,
                            diagram_name,
                            Some(system),
                            None,
                            None,
                        );
                        self.report.add(
                            "Components drawn outside a container were put in a container named after their diagram",
                            Some(diagram_name),
                        );
                        c
                    }
                };
                self.entry(
                    EntryType::Component,
                    &label,
                    Some(container),
                    model_id,
                    None,
                )
            }
            "infrastructure-node" => {
                let Some(node) = node else {
                    self.report.add(
                        "Infrastructure nodes outside a deployment node were left out",
                        Some(&label),
                    );
                    return None;
                };
                let parent = self.resolve(
                    node,
                    elements,
                    by_id,
                    resolved,
                    diagram_id,
                    diagram_name,
                    environment,
                );
                self.entry(
                    EntryType::InfrastructureNode,
                    &label,
                    parent,
                    model_id,
                    Some(environment),
                )
            }
            "boundary" => match boundary_type(element).as_str() {
                "system" => self.entry(EntryType::SoftwareSystem, &label, None, model_id, None),
                "container" => {
                    let system = match system_of(self, resolved) {
                        Some(s) => s,
                        None => match self
                            .named(EntryType::Container, &label)
                            .and_then(|c| self.entries[c].parent)
                        {
                            Some(s) => s,
                            None => fallback_system(self),
                        },
                    };
                    self.entry(EntryType::Container, &label, Some(system), model_id, None)
                }
                "deployment-node" => {
                    let parent = node.and_then(|n| {
                        self.resolve(
                            n,
                            elements,
                            by_id,
                            resolved,
                            diagram_id,
                            diagram_name,
                            environment,
                        )
                    });
                    let e = self.entry(
                        EntryType::DeploymentNode,
                        &label,
                        parent,
                        model_id,
                        Some(environment),
                    );
                    if let Some(count) = element
                        .get("instanceCount")
                        .and_then(|c| serde_json::from_value::<InstanceCount>(c.clone()).ok())
                        && self.entries[e].instances.is_none()
                    {
                        match count {
                            InstanceCount::Exactly(n) => {
                                self.entries[e].instances = Some(n.to_string());
                            }
                            InstanceCount::Between(low, high) => {
                                self.entries[e].instances = Some(format!("{low}..{high}"));
                            }
                            InstanceCount::AtLeast(_) => self.report.add(
                                "Instance counts Structurizr can’t hold were left out",
                                Some(&count.to_string()),
                            ),
                        }
                    }
                    e
                }
                // Groups and enterprises are what's in them.
                _ => return None,
            },
            _ => {
                self.report.add(
                    "Elements of kinds Structurizr doesn’t have were left out",
                    Some(&label),
                );
                return None;
            }
        };
        resolved.insert(id, Some(entry));
        self.details(entry, element);
        let group = group_path(element, elements, by_id);
        if !group.is_empty()
            && self.entries[entry].group.is_none()
            && self.entries[entry].kind != EntryType::DeploymentNode
        {
            self.nested_groups |= group.len() > 1;
            self.entries[entry].group = Some(group.join(GROUP_SEPARATOR));
        }
        if let Some(sub) = text(element, "subDiagramId") {
            self.opened_by
                .entry(sub.to_owned())
                .or_default()
                .push(entry);
        }
        Some(entry)
    }

    /// The relationship an answer on a dynamic diagram answers: the one from where it ends to
    /// where it starts, made when there's none.
    pub(super) fn answered(
        &mut self,
        answer: &Map<String, Value>,
        resolved: &HashMap<String, Option<usize>>,
    ) -> Option<usize> {
        let source = resolved
            .get(text(answer, "targetId").unwrap_or_default())
            .copied()
            .flatten();
        let destination = resolved
            .get(text(answer, "sourceId").unwrap_or_default())
            .copied()
            .flatten();
        if let Some(r) = self
            .relationships
            .iter()
            .position(|r| Some(r.source) == source && Some(r.destination) == destination)
        {
            return Some(r);
        }
        let mut swapped = answer.clone();
        swapped.insert(
            "sourceId".into(),
            answer.get("targetId").cloned().unwrap_or(Value::Null),
        );
        swapped.insert(
            "targetId".into(),
            answer.get("sourceId").cloned().unwrap_or(Value::Null),
        );
        swapped.remove("kind");
        self.relationship(&swapped, resolved)
    }

    /// A dynamic diagram as a dynamic view: of the container its components are in, or the
    /// system its containers are in, or of neither, unless the diagram says what it's of, with
    /// its steps in order, each with its own description when it differs from its
    /// relationship's.
    pub(super) fn dynamic_view(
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
            .filter(|e| text(e, "kind") != Some("boundary"))
            .filter_map(|e| Some((e, entry_of(e)?)))
            .collect();
        let own = diagram
            .get("structurizrView")
            .and_then(|v| v.get("scopeId"))
            .and_then(Value::as_str)
            .and_then(|id| resolved.get(id).copied().flatten());
        let parents = |kind: EntryType| -> Vec<usize> {
            let mut out: Vec<usize> = Vec::new();
            for &(_, e) in &shown {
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
        let scope = own
            .filter(|&o| {
                matches!(
                    self.entries[o].kind,
                    EntryType::SoftwareSystem | EntryType::Container
                )
            })
            .or_else(|| (components.len() == 1).then(|| components[0]))
            .or_else(|| (components.is_empty() && containers.len() == 1).then(|| containers[0]));
        use EntryType as T;
        let allowed = |t: EntryType| match scope.map(|s| self.entries[s].kind) {
            Some(T::Container) => matches!(
                t,
                T::Person | T::SoftwareSystem | T::Container | T::Component | T::CustomElement
            ),
            Some(_) => matches!(
                t,
                T::Person | T::SoftwareSystem | T::Container | T::CustomElement
            ),
            None => matches!(t, T::Person | T::SoftwareSystem | T::CustomElement),
        };
        let diagram_name = text(diagram, "name").unwrap_or_default().to_owned();
        let mut ids: Vec<String> = Vec::new();
        let mut placed: Vec<Value> = Vec::new();
        for &(element, entry) in &shown {
            let e = &self.entries[entry];
            if ids.contains(&e.id) || Some(entry) == scope {
                continue;
            }
            if !allowed(e.kind) || scope.and_then(|s| self.entries[s].parent) == Some(entry) {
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
        let mut ordered: Vec<(usize, &Map<String, Value>, usize)> = steps
            .iter()
            .enumerate()
            .filter_map(|(i, (c, r))| {
                let r = (*r)?;
                let rel = &self.relationships[r];
                (ids.contains(&self.entries[rel.source].id)
                    && ids.contains(&self.entries[rel.destination].id))
                .then_some((i, c, r))
            })
            .collect();
        ordered.sort_by(|a, b| {
            compare_step_orders(text(a.1, "order"), text(b.1, "order")).then(a.0.cmp(&b.0))
        });
        let relationships: Vec<Value> = ordered
            .iter()
            .enumerate()
            .map(|(n, (_, connection, r))| {
                let rel = &self.relationships[*r];
                let mut m = Map::new();
                m.insert("id".into(), json!(rel.id));
                if let Some(d) = trimmed(connection, "description")
                    && Some(&d) != rel.description.as_ref()
                {
                    m.insert("description".into(), json!(d));
                }
                m.insert(
                    "order".into(),
                    json!(trimmed(connection, "order").unwrap_or_else(|| (n + 1).to_string())),
                );
                if text(connection, "kind") == Some("return") {
                    m.insert("response".into(), json!(true));
                }
                route_fields(&mut m, connection);
                Value::Object(m)
            })
            .collect();
        let key = self.key_of(diagram);
        let mut view = Map::new();
        view.insert("key".into(), json!(key));
        view.insert("title".into(), json!(diagram_name));
        if let Some(d) = trimmed(diagram, "description") {
            view.insert("description".into(), json!(d));
        }
        if let Some(s) = scope {
            view.insert("elementId".into(), json!(self.entries[s].id));
        }
        if let Some(layout) = automatic_layout_of(diagram, self.auto_layout) {
            view.insert("automaticLayout".into(), layout);
        }
        view.insert("elements".into(), Value::Array(placed));
        view.insert("relationships".into(), Value::Array(relationships));
        self.push_view("dynamicViews", Value::Object(view));
        if self.is_top(diagram) {
            self.top_key = Some(key);
        }
    }

    /// An instance, on `node`, of the system or container `element` is drawn as.
    pub(super) fn instance(
        &mut self,
        element: &Map<String, Value>,
        node: usize,
        diagram_name: &str,
    ) -> usize {
        let system = text(element, "kind") == Some("system");
        let label = text(element, "label").unwrap_or_default().to_owned();
        let of = match self.named(
            if system {
                EntryType::SoftwareSystem
            } else {
                EntryType::Container
            },
            &label,
        ) {
            Some(of) => of,
            None => {
                let of = if system {
                    self.entry(EntryType::SoftwareSystem, &label, None, None, None)
                } else {
                    let parent =
                        self.entry(EntryType::SoftwareSystem, diagram_name, None, None, None);
                    self.entry(EntryType::Container, &label, Some(parent), None, None)
                };
                self.report.add(
                    "Deployed systems and containers drawn on no other diagram were added to the model",
                    Some(&label),
                );
                of
            }
        };
        let model_id = text(element, "modelId").map(str::to_owned);
        if let Some(&known) = model_id.as_ref().and_then(|m| self.by_model_id.get(m)) {
            return known;
        }
        // Copies without ids, on several diagrams, are one instance; those with ids are their
        // own, as a node can hold several instances of the same thing.
        let kind = if system {
            EntryType::SoftwareSystemInstance
        } else {
            EntryType::ContainerInstance
        };
        let name = model_id
            .clone()
            .unwrap_or_else(|| self.entries[of].id.clone());
        let environment = self.entries[node].environment.clone();
        let instance = self.entry(
            kind,
            &name,
            Some(node),
            model_id.as_deref(),
            environment.as_deref(),
        );
        self.entries[instance].instance_of = Some(of);
        instance
    }

    /// What `element` says about `entry`, where it says nothing else has.
    pub(super) fn details(&mut self, entry: usize, element: &Map<String, Value>) {
        let description = trimmed(element, "description");
        let instance_description = self.entries[entry]
            .instance_of
            .and_then(|o| self.entries[o].description.clone());
        // An instance is drawn with what it's an instance of's description, which it needn't
        // repeat.
        if let Some(description) = description.filter(|d| Some(d) != instance_description.as_ref())
        {
            match &self.entries[entry].description {
                None => self.entries[entry].description = Some(description),
                Some(existing) if *existing != description => {
                    let name = self.entries[entry].name.clone();
                    self.report.add(
                        "Elements described differently on different diagrams kept the first description",
                        Some(&name),
                    );
                }
                Some(_) => {}
            }
        }
        // An instance is drawn with what it's an instance of's perspectives too, which it
        // needn't repeat.
        let inherited: Vec<Value> = self.entries[entry]
            .instance_of
            .map(|o| self.entries[o].perspectives.clone())
            .unwrap_or_default();
        let e = &mut self.entries[entry];
        if e.technology.is_none() {
            e.technology = trimmed(element, "technology");
        }
        if matches!(e.kind, EntryType::Person | EntryType::SoftwareSystem) && e.type_name.is_none()
        {
            e.type_name = trimmed(element, "typeName");
        }
        for label in list(element, "labels").iter().filter_map(Value::as_str) {
            add_tag(&mut e.tags, label);
        }
        if e.url.is_none() {
            e.url = text(element, "url").map(str::to_owned);
        }
        for (k, v) in element
            .get("properties")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            if k != ENVIRONMENT_PROPERTY && !e.properties.iter().any(|(n, _)| n == k) {
                e.properties.push((k.clone(), v.clone()));
            }
        }
        for p in list(element, "perspectives") {
            if inherited.contains(p) {
                continue;
            }
            if !e
                .perspectives
                .iter()
                .any(|q| q.get("name") == p.get("name"))
            {
                e.perspectives.push(p.clone());
            }
        }
        self.look(entry, element);
    }

    pub(super) fn style(&mut self, entry: usize, tag: &str, fields: Map<String, Value>) {
        let mut style = Map::new();
        style.insert("tag".into(), json!(tag));
        style.extend(fields);
        match self.styles.iter_mut().find(|(t, _)| t == tag) {
            Some(existing) => existing.1 = style,
            None => self.styles.push((tag.to_owned(), style)),
        }
        add_tag(&mut self.entries[entry].tags, tag);
    }

    /// `element`'s color and shape, as tags with styles.
    pub(super) fn look(&mut self, entry: usize, element: &Map<String, Value>) {
        if text(element, "kind") == Some("boundary")
            && self.entries[entry].kind != EntryType::DeploymentNode
        {
            return;
        }
        let shape = |shape: &str| -> Map<String, Value> {
            let mut m = Map::new();
            m.insert("shape".into(), json!(shape));
            m
        };
        if let Some((tag, s)) = text(element, "containerType").and_then(container_shape) {
            self.style(entry, tag, shape(s));
        }
        if let Some((tag, s)) = text(element, "c4Shape").and_then(extra_shape) {
            self.style(entry, tag, shape(s));
        }
        if let Some(icon) = text(element, "icon") {
            // One tag for each icon, however many elements have it.
            let same = self
                .styles
                .iter()
                .find(|(t, s)| t.starts_with("ArchHiero Icon ") && text(s, "icon") == Some(icon))
                .map(|(t, _)| t.clone());
            let numbered = self
                .styles
                .iter()
                .filter(|(t, _)| t.starts_with("ArchHiero Icon "))
                .count();
            let tag = same.unwrap_or_else(|| format!("ArchHiero Icon {}", numbered + 1));
            let mut fields = Map::new();
            fields.insert("icon".into(), json!(icon));
            self.style(entry, &tag, fields);
        }
        let color = match text(element, "color") {
            Some("green") => Some(("Green", GREEN)),
            Some("orange") => Some(("Orange", ORANGE)),
            Some("red") => Some(("Red", RED)),
            _ => None,
        };
        if let Some((label, colors)) = color {
            let mut fields = Map::new();
            fields.insert("background".into(), json!(colors.fill));
            fields.insert("stroke".into(), json!(colors.border));
            fields.insert("color".into(), json!(DARK_TEXT));
            self.style(entry, &format!("ArchHiero {label}"), fields);
        }
        let mut own = Map::new();
        for (from, to) in [
            ("fillColor", "background"),
            ("strokeColor", "stroke"),
            ("fontColor", "color"),
        ] {
            if let Some(v) = text(element, from) {
                own.insert(to.into(), json!(v));
            }
        }
        match text(element, "borderStyle") {
            Some("dashed") => {
                own.insert("border".into(), json!("Dashed"));
            }
            Some("dotted") => {
                own.insert("border".into(), json!("Dotted"));
            }
            _ => {}
        }
        if let Some(opacity) = element.get("opacity").and_then(Value::as_f64)
            && opacity != 100.0
        {
            own.insert("opacity".into(), element["opacity"].clone());
        }
        if !own.is_empty() {
            let same = self
                .styles
                .iter()
                .find(|(t, s)| {
                    t.starts_with("ArchHiero Style ") && {
                        let mut s = s.clone();
                        s.remove("tag");
                        s == own
                    }
                })
                .map(|(t, _)| t.clone());
            let numbered = self
                .styles
                .iter()
                .filter(|(t, _)| t.starts_with("ArchHiero Style "))
                .count();
            let tag = same.unwrap_or_else(|| format!("ArchHiero Style {}", numbered + 1));
            self.style(entry, &tag, own);
        }
    }

    pub(super) fn relationship(
        &mut self,
        connection: &Map<String, Value>,
        resolved: &HashMap<String, Option<usize>>,
    ) -> Option<usize> {
        let source = resolved
            .get(text(connection, "sourceId").unwrap_or_default())
            .copied()
            .flatten();
        let destination = resolved
            .get(text(connection, "targetId").unwrap_or_default())
            .copied()
            .flatten();
        let description =
            trimmed(connection, "description").or_else(|| trimmed(connection, "label"));
        let shown = description.clone().unwrap_or_default();
        let (Some(source), Some(destination)) = (source, destination) else {
            self.report
                .add("Arrows to or from a group were left out", Some(&shown));
            return None;
        };
        if source == destination
            || self.is_ancestor(source, destination)
            || self.is_ancestor(destination, source)
        {
            self.report.add(
                "Arrows between an element and what it’s in were left out",
                Some(&shown),
            );
            return None;
        }
        let instances = self.entries[source].instance_of.is_some()
            && self.entries[destination].instance_of.is_some();
        if !instances && !self.permitted(source, destination) {
            self.report.add(
                "Arrows Structurizr doesn’t allow between those kinds of element were left out",
                Some(&shown),
            );
            return None;
        }
        let model_id = text(connection, "modelId").map(str::to_owned);
        let technology = trimmed(connection, "technology");
        let known = model_id
            .as_ref()
            .and_then(|m| self.relationships_by_model_id.get(m))
            .copied();
        // Between instances, Structurizr only has copies of the relationship between what
        // they're instances of, so that's made too, and the copy linked to it.
        let linked = if instances {
            let (s, d) = (
                self.entries[source].instance_of.unwrap_or(source),
                self.entries[destination].instance_of.unwrap_or(destination),
            );
            Some(self.relate(s, d, description.as_deref(), technology.as_deref(), None))
        } else {
            None
        };
        let r = match known {
            Some(r) => r,
            None => self.relate(
                source,
                destination,
                description.as_deref(),
                technology.as_deref(),
                linked,
            ),
        };
        if let Some(m) = model_id {
            self.relationships_by_model_id.insert(m, r);
        }
        let rel = &mut self.relationships[r];
        for label in list(connection, "labels").iter().filter_map(Value::as_str) {
            add_tag(&mut rel.tags, label);
        }
        if text(connection, "kind") == Some("async") {
            add_tag(&mut rel.tags, built_in_tags::ASYNCHRONOUS);
        }
        if rel.url.is_none() {
            rel.url = text(connection, "url").map(str::to_owned);
        }
        for (k, v) in connection
            .get("properties")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            if !rel.properties.iter().any(|(n, _)| n == k) {
                rel.properties.push((k.clone(), v.clone()));
            }
        }
        for p in list(connection, "perspectives") {
            if !rel
                .perspectives
                .iter()
                .any(|q| q.get("name") == p.get("name"))
            {
                rel.perspectives.push(p.clone());
            }
        }
        Some(r)
    }

    /// The relationship from `source` to `destination` described so, made when there's none.
    pub(super) fn relate(
        &mut self,
        source: usize,
        destination: usize,
        description: Option<&str>,
        technology: Option<&str>,
        linked: Option<usize>,
    ) -> usize {
        if let Some(existing) = self.relationships.iter().position(|r| {
            r.source == source
                && r.destination == destination
                && r.description.as_deref().unwrap_or_default() == description.unwrap_or_default()
        }) {
            return existing;
        }
        let id = self.new_id();
        let at = self.relationships.len();
        self.relationships.push(Relationship {
            id,
            source,
            destination,
            linked,
            description: description.filter(|d| !d.is_empty()).map(str::to_owned),
            technology: technology
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .map(str::to_owned),
            tags: Vec::new(),
            url: None,
            properties: Vec::new(),
            perspectives: Vec::new(),
        });
        self.entries[source].relationships.push(at);
        at
    }
}
