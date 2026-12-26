//! Writes a Structurizr workspace as DSL that Structurizr reads back into the same workspace:
//! the same elements, relationships, views and what each view shows, and styles, following the
//! prototype's `dsl-writer.ts`. Only the layout, which the DSL can't hold, image views, which
//! Structurizr can only read from files, and documentation are left out.
//!
//! Every relationship is written, with implied relationships turned off, so the model is what
//! the workspace held. Views list their elements one by one. The DSL is then read back with
//! `parse_dsl`, which follows Structurizr's own rules, and what a view shows that it shouldn't,
//! or doesn't show that it should, is put right with `include` and `exclude`, as is a
//! relationship between deployment instances that Structurizr would make but the workspace
//! doesn't have, with `-/>`.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde_json::{Map, Value};

use super::model::ElementType;
use super::parser::parse_dsl;
use crate::workspace::{DSL_IDENTIFIER_PROPERTY, Workspace};

/// A workspace written as DSL, with what couldn't be written, a sentence each.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DslWriteResult {
    pub dsl: String,
    pub warnings: Vec<String>,
}

/// `workspace` as DSL.
pub fn write_dsl(workspace: &Workspace) -> DslWriteResult {
    let json = serde_json::to_value(workspace).unwrap_or_default();
    let mut plan = Plan::new(&json);
    let first = Writer::new(&mut plan, &Fixes::default()).write();
    let fixes = match parse_dsl(&first, None, &BTreeMap::new()) {
        Ok(parsed) => {
            let parsed = serde_json::to_value(&parsed.workspace).unwrap_or_default();
            plan.fixes(&parsed)
        }
        Err(error) => {
            plan.warn(&format!("The DSL written couldn’t be checked: {error}"));
            return DslWriteResult {
                dsl: first,
                warnings: plan.notes,
            };
        }
    };
    let dsl = Writer::new(&mut plan, &fixes).write();
    DslWriteResult {
        dsl,
        warnings: plan.notes,
    }
}

// What the workspace holds, indexed.

#[derive(Debug, Clone)]
struct Item {
    id: String,
    kind: ElementType,
    json: Map<String, Value>,
    children: Vec<usize>,
    environment: Option<String>,
    /// For an instance: what it's an instance of.
    instance_of: Option<usize>,
    /// Its DSL identifier.
    ident: String,
}

/// What the read-back said to add: identifiers for relationships, and lines in views and
/// environments.
#[derive(Debug, Clone, Default)]
struct Fixes {
    relationships: HashSet<String>,
    views: HashMap<String, Vec<String>>,
    environments: HashMap<String, Vec<String>>,
}

fn built_in_tags(t: ElementType) -> &'static [&'static str] {
    match t {
        ElementType::Person => &["Element", "Person"],
        ElementType::SoftwareSystem => &["Element", "Software System"],
        ElementType::Container => &["Element", "Container"],
        ElementType::Component => &["Element", "Component"],
        ElementType::CustomElement => &["Element"],
        ElementType::DeploymentNode => &["Element", "Deployment Node"],
        ElementType::InfrastructureNode => &["Element", "Infrastructure Node"],
        ElementType::SoftwareSystemInstance => &["Software System Instance"],
        ElementType::ContainerInstance => &["Container Instance"],
    }
}

fn keyword(t: ElementType) -> &'static str {
    match t {
        ElementType::Person => "person",
        ElementType::SoftwareSystem => "softwareSystem",
        ElementType::Container => "container",
        ElementType::Component => "component",
        ElementType::CustomElement => "element",
        ElementType::DeploymentNode => "deploymentNode",
        ElementType::InfrastructureNode => "infrastructureNode",
        ElementType::SoftwareSystemInstance => "softwareSystemInstance",
        ElementType::ContainerInstance => "containerInstance",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ViewKind {
    SystemLandscape,
    SystemContext,
    Container,
    Component,
    Dynamic,
    Deployment,
    Custom,
}

const VIEW_LISTS: [(ViewKind, &str); 7] = [
    (ViewKind::SystemLandscape, "systemLandscapeViews"),
    (ViewKind::SystemContext, "systemContextViews"),
    (ViewKind::Container, "containerViews"),
    (ViewKind::Component, "componentViews"),
    (ViewKind::Dynamic, "dynamicViews"),
    (ViewKind::Deployment, "deploymentViews"),
    (ViewKind::Custom, "customViews"),
];

fn text<'a>(json: &'a Map<String, Value>, key: &str) -> &'a str {
    json.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn list<'a>(json: &'a Value, key: &str) -> &'a [Value] {
    json.get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn object(value: &Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap_or_default()
}

/// A value as JavaScript writes it in a template: numbers without a needless fraction.
fn js_text(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Number(n) => match n.as_f64() {
            Some(f) if f.fract() == 0.0 && f.abs() < 1e15 => format!("{}", f as i64),
            _ => n.to_string(),
        },
        other => other.to_string(),
    }
}

fn is_identifier(text: &str) -> bool {
    let mut chars = text.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn is_uuid(text: &str) -> bool {
    let parts: Vec<&str> = text.split('-').collect();
    parts.len() == 5
        && parts
            .iter()
            .zip([8, 4, 4, 4, 12])
            .all(|(p, n)| p.len() == n && p.chars().all(|c| matches!(c, 'a'..='f' | '0'..='9')))
}

struct Plan {
    workspace: Value,
    items: Vec<Item>,
    item_at: HashMap<String, usize>,
    top_level: Vec<usize>,
    relationships: Vec<Map<String, Value>>,
    environments: Vec<String>,
    /// The deployment groups of each environment, by name, with their identifiers.
    deployment_groups: Vec<(String, Vec<(String, String)>)>,
    view_keys: Vec<(String, String)>,
    used: HashSet<String>,
    notes: Vec<String>,
    relationship_idents: Vec<(String, String)>,
}

impl Plan {
    fn new(workspace: &Value) -> Self {
        let mut plan = Self {
            workspace: workspace.clone(),
            items: Vec::new(),
            item_at: HashMap::new(),
            top_level: Vec::new(),
            relationships: Vec::new(),
            environments: Vec::new(),
            deployment_groups: Vec::new(),
            view_keys: Vec::new(),
            used: HashSet::new(),
            notes: Vec::new(),
            relationship_idents: Vec::new(),
        };
        let model = workspace.get("model").cloned().unwrap_or(Value::Null);
        for e in list(&model, "customElements") {
            plan.add(object(e), ElementType::CustomElement, None, None);
        }
        for p in list(&model, "people") {
            plan.add(object(p), ElementType::Person, None, None);
        }
        for s in list(&model, "softwareSystems") {
            let system = plan.add(object(s), ElementType::SoftwareSystem, None, None);
            for c in list(s, "containers") {
                let container = plan.add(object(c), ElementType::Container, Some(system), None);
                for x in list(c, "components") {
                    plan.add(object(x), ElementType::Component, Some(container), None);
                }
            }
        }
        let mut instances = Vec::new();
        for n in list(&model, "deploymentNodes") {
            plan.node(n, None, &mut instances);
        }
        for &instance in &instances {
            let json = &plan.items[instance].json;
            let of = json
                .get("softwareSystemId")
                .or_else(|| json.get("containerId"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            plan.items[instance].instance_of = plan.item_at.get(&of).copied();
            let environment = plan.items[instance].environment.clone().unwrap_or_default();
            let groups: Vec<String> = plan.items[instance]
                .json
                .get("deploymentGroups")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect();
            for group in groups {
                plan.group_ident(&environment, &group);
            }
        }
        for i in 0..plan.items.len() {
            if plan.items[i].kind == ElementType::DeploymentNode {
                let environment = plan.items[i].environment.clone().unwrap_or_default();
                let groups: Vec<String> = plan.items[i]
                    .json
                    .get("deploymentGroups")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect();
                for group in groups {
                    plan.group_ident(&environment, &group);
                }
            }
        }
        // Identifiers: the workspace's own, when it kept them, else made from names.
        for i in 0..plan.items.len() {
            let ident = plan.ident_for(i);
            plan.items[i].ident = ident;
        }
        let views = workspace.get("views").cloned().unwrap_or(Value::Null);
        for (_, name) in VIEW_LISTS {
            for view in list(&views, name) {
                plan.view_key(text(&object(view), "key"));
            }
        }
        for name in ["filteredViews", "imageViews"] {
            for view in list(&views, name) {
                plan.view_key(text(&object(view), "key"));
            }
        }
        if has_documentation(workspace) {
            plan.warn("Documentation and decision records aren’t written to the DSL.");
        }
        plan
    }

    fn add(
        &mut self,
        json: Map<String, Value>,
        kind: ElementType,
        parent: Option<usize>,
        environment: Option<String>,
    ) -> usize {
        let at = self.items.len();
        let id = text(&json, "id").to_owned();
        for r in json
            .get("relationships")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            self.relationships.push(object(r));
        }
        match parent {
            Some(p) => self.items[p].children.push(at),
            None => self.top_level.push(at),
        }
        self.item_at.insert(id.clone(), at);
        self.items.push(Item {
            id,
            kind,
            json,
            children: Vec::new(),
            environment,
            instance_of: None,
            ident: String::new(),
        });
        at
    }

    fn node(&mut self, json: &Value, parent: Option<usize>, instances: &mut Vec<usize>) {
        // A nested node is in its top-level node's environment, whatever it says.
        let environment = parent
            .and_then(|p| self.items[p].environment.clone())
            .or_else(|| {
                json.get("environment")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| "Default".into());
        if !self.environments.contains(&environment) {
            self.environments.push(environment.clone());
        }
        let item = self.add(
            object(json),
            ElementType::DeploymentNode,
            parent,
            Some(environment.clone()),
        );
        for i in list(json, "infrastructureNodes") {
            self.add(
                object(i),
                ElementType::InfrastructureNode,
                Some(item),
                Some(environment.clone()),
            );
        }
        for i in list(json, "softwareSystemInstances") {
            instances.push(self.add(
                object(i),
                ElementType::SoftwareSystemInstance,
                Some(item),
                Some(environment.clone()),
            ));
        }
        for i in list(json, "containerInstances") {
            instances.push(self.add(
                object(i),
                ElementType::ContainerInstance,
                Some(item),
                Some(environment.clone()),
            ));
        }
        for child in list(json, "children") {
            self.node(child, Some(item), instances);
        }
    }

    fn item(&self, id: &str) -> Option<&Item> {
        self.item_at.get(id).map(|&i| &self.items[i])
    }

    fn warn(&mut self, note: &str) {
        if !self.notes.iter().any(|n| n == note) {
            self.notes.push(note.to_owned());
        }
    }

    /// Whether the DSL permits an explicit relationship between `r`'s source and destination.
    fn permitted(&self, r: &Map<String, Value>) -> bool {
        let (Some(source), Some(destination)) = (
            self.item(text(r, "sourceId")),
            self.item(text(r, "destinationId")),
        ) else {
            return false;
        };
        use ElementType as T;
        let (s, d) = (source.kind, destination.kind);
        s == T::CustomElement
            || d == T::CustomElement
            || (s.is_static() && d.is_static())
            || (s == T::DeploymentNode && matches!(d, T::DeploymentNode | T::InfrastructureNode))
            || (s == T::InfrastructureNode
                && (matches!(d, T::DeploymentNode | T::InfrastructureNode) || d.is_instance()))
            || (s.is_instance() && d == T::InfrastructureNode)
    }

    /// Whether `r` is one Structurizr makes again between instances, from what they're
    /// instances of.
    fn replicated(&self, r: &Map<String, Value>) -> bool {
        let linked_id = text(r, "linkedRelationshipId");
        if linked_id.is_empty() {
            return false;
        }
        let source = self.item(text(r, "sourceId"));
        let destination = self.item(text(r, "destinationId"));
        let linked = self
            .relationships
            .iter()
            .find(|l| text(l, "id") == linked_id);
        match (
            source.and_then(|s| s.instance_of),
            destination.and_then(|d| d.instance_of),
            linked,
        ) {
            (Some(s), Some(d), Some(l)) => {
                text(l, "sourceId") == self.items[s].id
                    && text(l, "destinationId") == self.items[d].id
            }
            _ => false,
        }
    }

    /// The identifier a relationship is written with, when it needs one.
    fn relationship_ident(&mut self, id: &str) -> String {
        if let Some((_, ident)) = self.relationship_idents.iter().find(|(r, _)| r == id) {
            return ident.clone();
        }
        let ident = self.unique(&format!("r{}", self.relationship_idents.len() + 1));
        self.relationship_idents
            .push((id.to_owned(), ident.clone()));
        ident
    }

    fn group_ident(&mut self, environment: &str, name: &str) -> String {
        if let Some((_, groups)) = self
            .deployment_groups
            .iter()
            .find(|(e, _)| e == environment)
            && let Some((_, ident)) = groups.iter().find(|(n, _)| n == name)
        {
            return ident.clone();
        }
        let base = camel(name);
        let ident = self.unique(if base.is_empty() {
            "deploymentGroup"
        } else {
            &base
        });
        match self
            .deployment_groups
            .iter_mut()
            .find(|(e, _)| e == environment)
        {
            Some((_, groups)) => groups.push((name.to_owned(), ident.clone())),
            None => self.deployment_groups.push((
                environment.to_owned(),
                vec![(name.to_owned(), ident.clone())],
            )),
        }
        ident
    }

    /// The key a view is written with: its own, with what a key can't hold made dashes.
    fn view_key(&mut self, key: &str) -> String {
        if let Some((_, written)) = self.view_keys.iter().find(|(k, _)| k == key) {
            return written.clone();
        }
        let mut safe: String = key
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                    c
                } else {
                    '-'
                }
            })
            .collect();
        if safe.is_empty() {
            safe = "View".into();
        }
        let mut candidate = safe.clone();
        let mut n = 2;
        while self.view_keys.iter().any(|(_, w)| *w == candidate) {
            candidate = format!("{safe}-{n}");
            n += 1;
        }
        self.view_keys.push((key.to_owned(), candidate.clone()));
        candidate
    }

    fn ident_for(&mut self, i: usize) -> String {
        let kept = self.items[i]
            .json
            .get("properties")
            .and_then(|p| p.get(DSL_IDENTIFIER_PROPERTY))
            .and_then(Value::as_str)
            .and_then(|id| id.split('.').next_back())
            .map(str::to_owned);
        if let Some(own) = kept
            && is_identifier(&own)
            && !is_uuid(&own)
            && own.to_lowercase() != "this"
        {
            return self.unique(&own);
        }
        let item = &self.items[i];
        let name = item
            .instance_of
            .map(|o| text(&self.items[o].json, "name").to_owned())
            .filter(|n| !n.is_empty())
            .or_else(|| {
                item.json
                    .get("name")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| keyword(item.kind).to_lowercase());
        let mut base = camel(&name);
        if item.instance_of.is_some() {
            base.push_str("Instance");
        }
        if base.is_empty() {
            base = format!("{:?}", item.kind);
            base = base[..1].to_lowercase() + &base[1..];
        }
        self.unique(&base)
    }

    fn unique(&mut self, base: &str) -> String {
        let starts_word = base
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
        let candidate = if starts_word {
            base.to_owned()
        } else {
            format!("e{base}")
        };
        let start: String = candidate
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .collect();
        let mut candidate = start.clone();
        let mut n = 2;
        while self.used.contains(&candidate.to_lowercase()) {
            candidate = format!("{start}{n}");
            n += 1;
        }
        self.used.insert(candidate.to_lowercase());
        candidate
    }

    /// What to add for `parsed`, the first DSL read back, to hold the workspace exactly.
    #[allow(clippy::too_many_lines)]
    fn fixes(&mut self, parsed: &Value) -> Fixes {
        let back = Plan::new(parsed);
        // Each element read back, as the workspace's, by the identifier it was written with.
        let by_ident: HashMap<String, usize> = self
            .items
            .iter()
            .enumerate()
            .map(|(i, item)| (item.ident.to_lowercase(), i))
            .collect();
        let mut original: HashMap<String, usize> = HashMap::new();
        for item in &back.items {
            let ident = item
                .json
                .get("properties")
                .and_then(|p| p.get(DSL_IDENTIFIER_PROPERTY))
                .and_then(Value::as_str);
            if let Some(&mine) = ident.and_then(|i| by_ident.get(&i.to_lowercase())) {
                original.insert(item.id.clone(), mine);
            }
        }
        let key_of = |r: &Map<String, Value>, map: &dyn Fn(&str) -> Option<String>| {
            format!(
                "{:?}\u{0}{:?}\u{0}{}",
                map(text(r, "sourceId")),
                map(text(r, "destinationId")),
                text(r, "description")
            )
        };
        let mut mine: HashMap<String, usize> = HashMap::new();
        for (i, r) in self.relationships.iter().enumerate() {
            mine.entry(key_of(r, &|id| Some(id.to_owned())))
                .or_insert(i);
        }
        let ids: HashMap<String, (String, String)> = original
            .iter()
            .map(|(back_id, &i)| {
                (
                    back_id.clone(),
                    (self.items[i].id.clone(), self.items[i].ident.clone()),
                )
            })
            .collect();
        let original_id = |id: &str| ids.get(id).map(|(mine, _)| mine.clone());
        let mut relationship_of: HashMap<String, Option<usize>> = HashMap::new();
        for r in &back.relationships {
            relationship_of.insert(
                text(r, "id").to_owned(),
                mine.get(&key_of(r, &original_id)).copied(),
            );
        }
        let ident = |id: &str| ids.get(id).map(|(_, ident)| ident.clone());

        let mut fixes = Fixes::default();
        let push_env = |fixes: &mut Fixes, environment: &str, lines: &[String]| {
            fixes
                .environments
                .entry(environment.to_owned())
                .or_default()
                .extend_from_slice(lines);
        };
        // Relationships Structurizr made between instances that the workspace doesn't have.
        for r in &back.relationships {
            if relationship_of
                .get(text(r, "id"))
                .copied()
                .flatten()
                .is_none()
                && back.replicated(r)
            {
                let (source, destination) = (
                    original.get(text(r, "sourceId")),
                    original.get(text(r, "destinationId")),
                );
                if let (Some(&s), Some(&d)) = (source, destination) {
                    let environment = self.items[s].environment.clone().unwrap_or_default();
                    push_env(
                        &mut fixes,
                        &environment,
                        &[
                            format!(
                                "{} -/> {} {} {{",
                                self.items[s].ident,
                                self.items[d].ident,
                                quote(text(r, "description"))
                            ),
                            "}".into(),
                        ],
                    );
                }
            }
        }
        // Relationships Structurizr made between instances, with the technology changed since.
        for r in &back.relationships {
            if let Some(m) = relationship_of.get(text(r, "id")).copied().flatten()
                && back.replicated(r)
                && text(&self.relationships[m], "technology") != text(r, "technology")
                && let (Some(&s), Some(&d)) = (
                    original.get(text(r, "sourceId")),
                    original.get(text(r, "destinationId")),
                )
            {
                let environment = self.items[s].environment.clone().unwrap_or_default();
                push_env(
                    &mut fixes,
                    &environment,
                    &[
                        format!(
                            "!relationships \"{}->{}\" {{",
                            self.items[s].ident, self.items[d].ident
                        ),
                        format!(
                            "technology {}",
                            quote(text(&self.relationships[m], "technology"))
                        ),
                        "}".into(),
                    ],
                );
            }
        }

        let mut parsed_views: HashMap<String, Map<String, Value>> = HashMap::new();
        let parsed_lists = parsed.get("views").cloned().unwrap_or(Value::Null);
        for (_, name) in VIEW_LISTS {
            for v in list(&parsed_lists, name) {
                let v = object(v);
                parsed_views.insert(text(&v, "key").to_owned(), v);
            }
        }
        let views = self.workspace.get("views").cloned().unwrap_or(Value::Null);
        for (kind, name) in VIEW_LISTS {
            if kind == ViewKind::Dynamic {
                continue;
            }
            for view in list(&views, name) {
                let view = object(view);
                let key = text(&view, "key").to_owned();
                let written_key = self.view_key(&key);
                let Some(read) = parsed_views.get(&written_key) else {
                    continue;
                };
                let mut lines: Vec<String> = Vec::new();
                let wanted: HashSet<String> = view
                    .get("elements")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .map(|e| text(&object(e), "id").to_owned())
                    .collect();
                let mut shown: Vec<String> = Vec::new();
                for e in read
                    .get("elements")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    if let Some(id) = original_id(text(&object(e), "id"))
                        && !shown.contains(&id)
                    {
                        shown.push(id);
                    }
                }
                fn keeps(plan: &Plan, i: usize, wanted: &HashSet<String>) -> bool {
                    wanted.contains(&plan.items[i].id)
                        || plan.items[i]
                            .children
                            .iter()
                            .any(|&c| keeps(plan, c, wanted))
                }
                for id in shown.iter().filter(|id| !wanted.contains(*id)) {
                    let Some(&i) = self.item_at.get(id) else {
                        continue;
                    };
                    if self.items[i].kind != ElementType::DeploymentNode || !keeps(self, i, &wanted)
                    {
                        lines.push(format!("exclude {}", self.items[i].ident));
                    }
                }
                let wanted_relationships: Vec<String> = view
                    .get("relationships")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .map(|r| text(&object(r), "id").to_owned())
                    .collect();
                let mut shown_relationships: Vec<(Option<String>, String)> = Vec::new();
                for r in read
                    .get("relationships")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    let read_id = text(&object(r), "id").to_owned();
                    let mine_id = relationship_of
                        .get(&read_id)
                        .copied()
                        .flatten()
                        .map(|m| text(&self.relationships[m], "id").to_owned());
                    match shown_relationships.iter_mut().find(|(k, _)| *k == mine_id) {
                        Some(entry) => entry.1 = read_id,
                        None => shown_relationships.push((mine_id, read_id)),
                    }
                }
                for (id, read_id) in shown_relationships.clone() {
                    if id
                        .as_ref()
                        .is_none_or(|id| !wanted_relationships.contains(id))
                    {
                        let mine_r = id.as_ref().and_then(|id| {
                            self.relationships.iter().position(|x| text(x, "id") == id)
                        });
                        if let Some(m) = mine_r
                            && !self.replicated(&self.relationships[m])
                        {
                            let rid = text(&self.relationships[m], "id").to_owned();
                            fixes.relationships.insert(rid.clone());
                            lines.push(format!("exclude {}", self.relationship_ident(&rid)));
                        } else {
                            let read_r =
                                back.relationships.iter().find(|x| text(x, "id") == read_id);
                            let (s, d) = (
                                read_r.and_then(|r| ident(text(r, "sourceId"))),
                                read_r.and_then(|r| ident(text(r, "destinationId"))),
                            );
                            if let (Some(s), Some(d)) = (s, d) {
                                lines.push(format!("exclude \"{s}->{d}\""));
                            }
                        }
                    }
                }
                for id in &wanted_relationships {
                    if shown_relationships
                        .iter()
                        .any(|(k, _)| k.as_ref() == Some(id))
                    {
                        continue;
                    }
                    let Some(m) = self.relationships.iter().position(|x| text(x, "id") == id)
                    else {
                        continue;
                    };
                    let r = self.relationships[m].clone();
                    if self.replicated(&r) {
                        let (s, d) = (
                            self.item(text(&r, "sourceId"))
                                .map(|i| i.ident.clone())
                                .unwrap_or_default(),
                            self.item(text(&r, "destinationId"))
                                .map(|i| i.ident.clone())
                                .unwrap_or_default(),
                        );
                        lines.push(format!("include \"{s}->{d}\""));
                    } else if self.permitted(&r) {
                        fixes.relationships.insert(id.clone());
                        lines.push(format!("include {}", self.relationship_ident(id)));
                    }
                }
                if !lines.is_empty() {
                    let mut distinct: Vec<String> = Vec::new();
                    for line in lines {
                        if !distinct.contains(&line) {
                            distinct.push(line);
                        }
                    }
                    fixes.views.insert(key, distinct);
                }
            }
        }
        fixes
    }
}

// Writing.

struct Writer<'p> {
    plan: &'p mut Plan,
    fixes: &'p Fixes,
    lines: Vec<String>,
    depth: usize,
    /// The relationships written with identifiers: those dynamic views and fixes use.
    named: HashSet<String>,
}

impl<'p> Writer<'p> {
    fn new(plan: &'p mut Plan, fixes: &'p Fixes) -> Self {
        let mut named = fixes.relationships.clone();
        let views = plan.workspace.get("views").cloned().unwrap_or(Value::Null);
        for view in list(&views, "dynamicViews") {
            for step in list(view, "relationships") {
                if step.get("response") != Some(&Value::Bool(true)) {
                    named.insert(text(&object(step), "id").to_owned());
                }
            }
        }
        Self {
            plan,
            fixes,
            lines: Vec::new(),
            depth: 0,
            named,
        }
    }

    fn write(mut self) -> String {
        let ws = object(&self.plan.workspace);
        let name = ws
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("Workspace")
            .to_owned();
        self.open(&format!(
            "workspace {}{}",
            quote(&name),
            trimmed(&[text(&ws, "description").to_owned()])
        ));
        self.line("!impliedRelationships false");
        self.properties(ws.get("properties"));
        self.model();
        self.views();
        self.configuration();
        self.close();
        format!("{}\n", self.lines.join("\n"))
    }

    fn line(&mut self, text: &str) {
        self.lines
            .push(format!("{}{text}", "    ".repeat(self.depth)));
    }

    fn open(&mut self, text: &str) {
        self.line(&format!("{text} {{"));
        self.depth += 1;
    }

    fn close(&mut self) {
        self.depth -= 1;
        self.line("}");
    }

    fn gap(&mut self) {
        if self.lines.last().is_some_and(|l| !l.trim().is_empty()) {
            self.lines.push(String::new());
        }
    }
}

// Text.

/// `text` as a DSL string: in quotes, with quotes and line breaks escaped.
pub fn quote(text: &str) -> String {
    format!(
        "\"{}\"",
        text.replace('\r', "")
            .replace('"', "\\\"")
            .replace('\n', "\\n")
    )
}

/// `values` as quoted tokens, each after a space, without the empty ones at the end.
fn trimmed(values: &[String]) -> String {
    let mut kept: &[String] = values;
    while kept.last().is_some_and(String::is_empty) {
        kept = &kept[..kept.len() - 1];
    }
    kept.iter().map(|v| format!(" {}", quote(v))).collect()
}

/// A Latin letter without its accent, as Unicode's decomposition gives it, for the letters
/// names most often have.
fn unaccented(c: char) -> Option<&'static str> {
    Some(match c {
        'À'..='Å' | 'Ā' | 'Ă' | 'Ą' => "A",
        'à'..='å' | 'ā' | 'ă' | 'ą' => "a",
        'Ç' | 'Ć' | 'Č' => "C",
        'ç' | 'ć' | 'č' => "c",
        'Ď' => "D",
        'ď' => "d",
        'È'..='Ë' | 'Ē' | 'Ė' | 'Ę' | 'Ě' => "E",
        'è'..='ë' | 'ē' | 'ė' | 'ę' | 'ě' => "e",
        'Ì'..='Ï' | 'Ī' | 'Į' => "I",
        'ì'..='ï' | 'ī' | 'į' => "i",
        'Ñ' | 'Ń' | 'Ň' => "N",
        'ñ' | 'ń' | 'ň' => "n",
        'Ò'..='Ö' | 'Ō' | 'Ő' => "O",
        'ò'..='ö' | 'ō' | 'ő' => "o",
        'Ř' => "R",
        'ř' => "r",
        'Ś' | 'Š' | 'Ş' => "S",
        'ś' | 'š' | 'ş' => "s",
        'Ť' | 'Ţ' => "T",
        'ť' | 'ţ' => "t",
        'Ù'..='Ü' | 'Ū' | 'Ů' | 'Ű' => "U",
        'ù'..='ü' | 'ū' | 'ů' | 'ű' => "u",
        'Ý' | 'Ÿ' => "Y",
        'ý' | 'ÿ' => "y",
        'Ź' | 'Ż' | 'Ž' => "Z",
        'ź' | 'ż' | 'ž' => "z",
        _ => return None,
    })
}

/// `text` with its accented Latin letters plain, as Unicode's decomposition leaves them once
/// their accents are dropped: "Zürich" is "Zurich".
pub fn fold_accents(text: &str) -> String {
    text.chars()
        .map(|c| unaccented(c).map_or_else(|| c.to_string(), str::to_owned))
        .collect()
}

/// Such as "voyagoBookingPlatform" for "Voyago Booking Platform", and "atm" for "ATM".
fn camel(name: &str) -> String {
    let folded = fold_accents(name);
    let words: Vec<&str> = folded
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    words
        .iter()
        .enumerate()
        .map(|(i, word)| {
            let mut chars = word.chars();
            let first = chars.next().unwrap_or_default();
            let rest: String = chars.collect();
            if i > 0 {
                format!("{}{rest}", first.to_ascii_uppercase())
            } else if *word == word.to_ascii_uppercase() {
                // An acronym starting the name is all lower case: "API Gateway" is apiGateway.
                word.to_ascii_lowercase()
            } else {
                format!("{}{rest}", first.to_ascii_lowercase())
            }
        })
        .collect()
}

fn own_tags(tags: Option<&str>, t: ElementType) -> Vec<String> {
    let built_in = built_in_tags(t);
    tags.unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|tag| !tag.is_empty() && !built_in.contains(tag))
        .map(str::to_owned)
        .collect()
}

fn own_properties(properties: Option<&Value>) -> bool {
    properties
        .and_then(Value::as_object)
        .is_some_and(|p| p.keys().any(|k| k != DSL_IDENTIFIER_PROPERTY))
}

fn auto_layout(layout: &Map<String, Value>) -> String {
    let direction = match layout.get("rankDirection").and_then(Value::as_str) {
        Some("BottomTop") => "bt",
        Some("LeftRight") => "lr",
        Some("RightLeft") => "rl",
        _ => "tb",
    };
    let number =
        |key: &str, default: &str| layout.get(key).map_or_else(|| default.to_owned(), js_text);
    format!(
        "autoLayout {direction} {} {} {} {}",
        number("rankSeparation", "300"),
        number("nodeSeparation", "300"),
        number("edgeSeparation", "0"),
        layout
            .get("vertices")
            .map_or_else(|| "false".to_owned(), js_text)
    )
}

fn has_documentation(workspace: &Value) -> bool {
    let some = |d: Option<&Value>| {
        d.is_some_and(|d| !list(d, "sections").is_empty() || !list(d, "decisions").is_empty())
    };
    some(workspace.get("documentation"))
        || workspace
            .get("model")
            .map(|m| list(m, "softwareSystems"))
            .unwrap_or_default()
            .iter()
            .any(|s| {
                some(s.get("documentation"))
                    || list(s, "containers")
                        .iter()
                        .any(|c| some(c.get("documentation")))
            })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_become_identifiers_and_text_is_quoted() {
        assert_eq!(camel("Voyago Booking Platform"), "voyagoBookingPlatform");
        assert_eq!(camel("API Gateway"), "apiGateway");
        assert_eq!(camel("Zürich Office"), "zurichOffice");
        assert_eq!(quote("Say \"hi\"\nthen go"), "\"Say \\\"hi\\\"\\nthen go\"");
        assert_eq!(
            trimmed(&["a".into(), String::new(), "b".into(), String::new()]),
            " \"a\" \"\" \"b\""
        );
    }
}

mod model;
mod styles;
mod views;
