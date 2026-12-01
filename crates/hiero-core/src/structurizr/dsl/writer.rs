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
use crate::structurizr::workspace::{DSL_IDENTIFIER_PROPERTY, Workspace};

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

    // The model.

    fn model(&mut self) {
        self.gap();
        self.open("model");
        let properties = self
            .plan
            .workspace
            .get("model")
            .and_then(|m| m.get("properties"))
            .cloned();
        self.properties(properties.as_ref());
        let top: Vec<usize> = self
            .plan
            .top_level
            .iter()
            .copied()
            .filter(|&i| self.plan.items[i].kind != ElementType::DeploymentNode)
            .collect();
        self.grouped(&top);
        let statics: Vec<Map<String, Value>> = self
            .plan
            .relationships
            .iter()
            .filter(|r| {
                !self.is_deployment(text(r, "sourceId"))
                    && !self.is_deployment(text(r, "destinationId"))
            })
            .cloned()
            .collect();
        if !statics.is_empty() {
            self.gap();
            for r in &statics {
                self.relationship(r);
            }
        }
        for environment in self.plan.environments.clone() {
            self.gap();
            self.open(&format!("deploymentEnvironment {}", quote(&environment)));
            let groups = self
                .plan
                .deployment_groups
                .iter()
                .find(|(e, _)| *e == environment)
                .map(|(_, g)| g.clone())
                .unwrap_or_default();
            for (name, ident) in groups {
                self.line(&format!("{ident} = deploymentGroup {}", quote(&name)));
            }
            let nodes: Vec<usize> = self
                .plan
                .top_level
                .iter()
                .copied()
                .filter(|&i| {
                    let item = &self.plan.items[i];
                    item.kind == ElementType::DeploymentNode
                        && item.environment.as_deref() == Some(environment.as_str())
                })
                .collect();
            self.grouped(&nodes);
            let own: Vec<Map<String, Value>> = self
                .plan
                .relationships
                .iter()
                .filter(|r| {
                    (self.is_deployment(text(r, "sourceId"))
                        || self.is_deployment(text(r, "destinationId")))
                        && self.environment_of(r).as_deref() == Some(environment.as_str())
                        && !self.plan.replicated(r)
                })
                .cloned()
                .collect();
            for r in &own {
                if !self.plan.permitted(r) {
                    self.plan.warn(
                        "Explicit relationships that Structurizr doesn’t allow in a deployment environment (such as directly between deployed instances) were left out of the DSL.",
                    );
                    continue;
                }
                self.relationship(r);
            }
            for line in self
                .fixes
                .environments
                .get(&environment)
                .cloned()
                .unwrap_or_default()
            {
                if line == "}" {
                    self.close();
                } else if let Some(head) = line.strip_suffix(" {") {
                    self.open(head);
                } else {
                    self.line(&line);
                }
            }
            self.close();
        }
        self.close();
    }

    fn is_deployment(&self, id: &str) -> bool {
        self.plan.item(id).is_some_and(|i| {
            matches!(
                i.kind,
                ElementType::DeploymentNode
                    | ElementType::InfrastructureNode
                    | ElementType::SoftwareSystemInstance
                    | ElementType::ContainerInstance
            )
        })
    }

    fn environment_of(&self, r: &Map<String, Value>) -> Option<String> {
        self.plan
            .item(text(r, "sourceId"))
            .and_then(|i| i.environment.clone())
            .or_else(|| {
                self.plan
                    .item(text(r, "destinationId"))
                    .and_then(|i| i.environment.clone())
            })
    }

    /// `items`, those in a group inside its block, nested by the group separator.
    fn grouped(&mut self, items: &[usize]) {
        let separator = self
            .plan
            .workspace
            .get("model")
            .and_then(|m| m.get("properties"))
            .and_then(|p| p.get("structurizr.groupSeparator"))
            .and_then(Value::as_str)
            .map(str::to_owned);
        let paths: HashMap<usize, Vec<String>> = items
            .iter()
            .map(|&i| {
                let group = text(&self.plan.items[i].json, "group").trim().to_owned();
                let path = if group.is_empty() {
                    Vec::new()
                } else {
                    match separator.as_deref().filter(|s| !s.is_empty()) {
                        Some(s) => group.split(s).map(str::to_owned).collect(),
                        None => vec![group],
                    }
                };
                (i, path)
            })
            .collect();
        self.write_level(items, 0, &paths);
    }

    fn write_level(&mut self, level: &[usize], depth: usize, paths: &HashMap<usize, Vec<String>>) {
        for &i in level.iter().filter(|i| paths[i].len() == depth) {
            self.element(i);
        }
        let mut names: Vec<String> = Vec::new();
        for &i in level.iter().filter(|i| paths[i].len() > depth) {
            let name = paths[&i][depth].clone();
            if !names.contains(&name) {
                names.push(name);
            }
        }
        for name in names {
            self.open(&format!("group {}", quote(&name)));
            let inner: Vec<usize> = level
                .iter()
                .copied()
                .filter(|i| paths[i].len() > depth && paths[i][depth] == name)
                .collect();
            self.write_level(&inner, depth + 1, paths);
            self.close();
        }
    }

    #[allow(clippy::too_many_lines)]
    fn element(&mut self, i: usize) {
        let item = self.plan.items[i].clone();
        let json = &item.json;
        let t = |key: &str| text(json, key).to_owned();
        let tags = own_tags(json.get("tags").and_then(Value::as_str), item.kind).join(",");
        let name = t("name");
        let environment = item.environment.clone().unwrap_or_default();
        let groups_of = |plan: &mut Plan| -> Vec<String> {
            json.get("deploymentGroups")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(|g| plan.group_ident(&environment, g))
                .collect()
        };
        let args: Vec<String> = match item.kind {
            ElementType::Person | ElementType::SoftwareSystem => vec![name, t("description"), tags],
            ElementType::CustomElement => vec![name, t("metadata"), t("description"), tags],
            ElementType::Container | ElementType::Component | ElementType::InfrastructureNode => {
                vec![name, t("description"), t("technology"), tags]
            }
            ElementType::DeploymentNode => {
                let instances = t("instances");
                vec![
                    name,
                    t("description"),
                    t("technology"),
                    tags,
                    if !instances.is_empty() && instances != "1" {
                        instances
                    } else {
                        String::new()
                    },
                ]
            }
            _ => vec![groups_of(self.plan).join(","), tags],
        };
        let instance = item.kind.is_instance();
        let written = if instance {
            let of = item
                .instance_of
                .map_or_else(|| "?".to_owned(), |o| self.plan.items[o].ident.clone());
            format!(
                "{} = {} {of}{}",
                item.ident,
                keyword(item.kind),
                trimmed(&args)
            )
        } else {
            format!("{} = {}{}", item.ident, keyword(item.kind), trimmed(&args))
        };
        let url = t("url");
        let description = t("description");
        let properties = json.get("properties").cloned();
        let perspectives: Vec<Value> = json
            .get("perspectives")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let node_groups = if item.kind == ElementType::DeploymentNode {
            groups_of(self.plan)
        } else {
            Vec::new()
        };
        let checks: Vec<Value> = json
            .get("healthChecks")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let has_body = !url.is_empty()
            || (instance && !description.is_empty())
            || own_properties(properties.as_ref())
            || !perspectives.is_empty()
            || !node_groups.is_empty()
            || !checks.is_empty()
            || !item.children.is_empty();
        if !has_body {
            self.line(&written);
            return;
        }
        self.open(&written);
        if !url.is_empty() {
            self.line(&format!("url {}", quote(&url)));
        }
        if instance && !description.is_empty() {
            self.line(&format!("description {}", quote(&description)));
        }
        if own_properties(properties.as_ref()) {
            self.properties(properties.as_ref());
        }
        if !perspectives.is_empty() {
            self.perspectives(&perspectives);
        }
        if !node_groups.is_empty() {
            self.line(&format!("deploymentGroup {}", node_groups.join(",")));
        }
        for check in &checks {
            let check = object(check);
            let interval = check.get("interval").map_or_else(|| "60".into(), js_text);
            let timeout = check.get("timeout").map_or_else(|| "0".into(), js_text);
            self.line(&format!(
                "healthCheck {} {} {interval} {timeout}",
                quote(text(&check, "name")),
                quote(text(&check, "url"))
            ));
        }
        if !item.children.is_empty() {
            use ElementType as T;
            let order = [
                T::Container,
                T::Component,
                T::InfrastructureNode,
                T::SoftwareSystemInstance,
                T::ContainerInstance,
                T::DeploymentNode,
            ];
            let mut children = item.children.clone();
            children.sort_by_key(|&c| {
                order
                    .iter()
                    .position(|t| *t == self.plan.items[c].kind)
                    .unwrap_or(usize::MAX)
            });
            self.grouped(&children);
        }
        self.close();
    }

    fn relationship(&mut self, r: &Map<String, Value>) {
        let (Some(source), Some(destination)) = (
            self.plan.item(text(r, "sourceId")).map(|i| i.ident.clone()),
            self.plan
                .item(text(r, "destinationId"))
                .map(|i| i.ident.clone()),
        ) else {
            return;
        };
        let tags: Vec<&str> = text(r, "tags")
            .split(',')
            .map(str::trim)
            .filter(|t| !t.is_empty() && *t != "Relationship")
            .collect();
        let id = text(r, "id").to_owned();
        let name = if self.named.contains(&id) {
            format!("{} = ", self.plan.relationship_ident(&id))
        } else {
            String::new()
        };
        let written = format!(
            "{name}{source} -> {destination}{}",
            trimmed(&[
                text(r, "description").to_owned(),
                text(r, "technology").to_owned(),
                tags.join(","),
            ])
        );
        let url = text(r, "url").to_owned();
        let properties = r
            .get("properties")
            .filter(|p| own_properties(Some(p)))
            .cloned();
        let perspectives: Vec<Value> = r
            .get("perspectives")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        if url.is_empty() && properties.is_none() && perspectives.is_empty() {
            self.line(&written);
            return;
        }
        self.open(&written);
        if !url.is_empty() {
            self.line(&format!("url {}", quote(&url)));
        }
        self.properties(properties.as_ref());
        if !perspectives.is_empty() {
            self.perspectives(&perspectives);
        }
        self.close();
    }

    fn properties(&mut self, properties: Option<&Value>) {
        let entries: Vec<(String, String)> = properties
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
            .filter(|(name, _)| *name != DSL_IDENTIFIER_PROPERTY && *name != "structurizr.dsl")
            .map(|(k, v)| (k.clone(), js_text(v)))
            .collect();
        if entries.is_empty() {
            return;
        }
        self.open("properties");
        for (name, value) in entries {
            self.line(&format!("{} {}", quote(&name), quote(&value)));
        }
        self.close();
    }

    fn perspectives(&mut self, perspectives: &[Value]) {
        self.open("perspectives");
        for p in perspectives {
            let p = object(p);
            let (name, description, value, url) = (
                text(&p, "name"),
                text(&p, "description"),
                text(&p, "value"),
                text(&p, "url"),
            );
            if url.is_empty() {
                self.line(&format!(
                    "{} {}{}",
                    quote(name),
                    quote(description),
                    trimmed(&[value.to_owned()])
                ));
            } else {
                self.open(&format!("perspective {}", quote(name)));
                if !description.is_empty() {
                    self.line(&format!("description {}", quote(description)));
                }
                if !value.is_empty() {
                    self.line(&format!("value {}", quote(value)));
                }
                self.line(&format!("url {}", quote(url)));
                self.close();
            }
        }
        self.close();
    }

    // The views.

    fn views(&mut self) {
        let views = self
            .plan
            .workspace
            .get("views")
            .cloned()
            .unwrap_or(Value::Null);
        self.gap();
        self.open("views");
        enum Entry {
            Model(ViewKind, Map<String, Value>),
            Filtered(Map<String, Value>),
        }
        let mut all: Vec<(f64, Entry)> = Vec::new();
        let order_of = |v: &Map<String, Value>| {
            v.get("order")
                .and_then(Value::as_f64)
                .unwrap_or(f64::INFINITY)
        };
        for (kind, name) in VIEW_LISTS {
            for view in list(&views, name) {
                let view = object(view);
                all.push((order_of(&view), Entry::Model(kind, view)));
            }
        }
        for view in list(&views, "filteredViews") {
            let view = object(view);
            all.push((order_of(&view), Entry::Filtered(view)));
        }
        // Structurizr only reads an image view's picture from a file, or a server it's been
        // told it may fetch from, so image views are left to the workspace's JSON.
        if !list(&views, "imageViews").is_empty() {
            self.plan
                .warn("Image views aren’t written to the DSL; the workspace’s JSON keeps them.");
        }
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, entry) in all {
            match entry {
                Entry::Model(kind, view) => self.model_view(kind, &view),
                Entry::Filtered(view) => {
                    let base = self.plan.view_key(text(&view, "baseViewKey"));
                    let key = self.plan.view_key(text(&view, "key"));
                    let tags: Vec<String> = view
                        .get("tags")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect();
                    let head = format!(
                        "filtered {base} {} {} {key}{}",
                        text(&view, "mode").to_lowercase(),
                        quote(&tags.join(",")),
                        trimmed(&[text(&view, "description").to_owned()])
                    );
                    if self.has_view_body(&view, true) {
                        self.open(&head);
                        self.view_body(&view, true);
                        self.close();
                    } else {
                        self.line(&head);
                    }
                }
            }
        }
        self.styles();
        let configuration = views.get("configuration").cloned().unwrap_or(Value::Null);
        let themes: Vec<String> = list(&configuration, "themes")
            .iter()
            .filter_map(Value::as_str)
            .map(quote)
            .collect();
        if !themes.is_empty() {
            self.line(&format!("themes {}", themes.join(" ")));
        }
        self.terminology();
        self.properties(configuration.get("properties"));
        self.close();
    }

    fn has_view_body(&self, view: &Map<String, Value>, with_title: bool) -> bool {
        (with_title && !text(view, "title").is_empty())
            || self.is_default(view)
            || own_properties(view.get("properties"))
    }

    fn is_default(&self, view: &Map<String, Value>) -> bool {
        self.plan
            .workspace
            .get("views")
            .and_then(|v| v.get("configuration"))
            .and_then(|c| c.get("defaultView"))
            .and_then(Value::as_str)
            == Some(text(view, "key"))
    }

    /// A view's title, default, and properties.
    fn view_body(&mut self, view: &Map<String, Value>, with_title: bool) {
        if with_title && !text(view, "title").is_empty() {
            self.line(&format!("title {}", quote(text(view, "title"))));
        }
        if self.is_default(view) {
            self.line("default");
        }
        if own_properties(view.get("properties")) {
            self.properties(view.get("properties"));
        }
    }

    fn model_view(&mut self, kind: ViewKind, view: &Map<String, Value>) {
        let key = self.plan.view_key(text(view, "key"));
        let scope_of = |plan: &Plan, field: &str| -> String {
            view.get(field)
                .and_then(Value::as_str)
                .and_then(|id| plan.item(id))
                .map_or_else(|| "*".to_owned(), |i| i.ident.clone())
        };
        let description = trimmed(&[text(view, "description").to_owned()]);
        let head = match kind {
            ViewKind::SystemLandscape => format!("systemLandscape {key}{description}"),
            ViewKind::SystemContext => format!(
                "systemContext {} {key}{description}",
                scope_of(self.plan, "softwareSystemId")
            ),
            ViewKind::Container => format!(
                "container {} {key}{description}",
                scope_of(self.plan, "softwareSystemId")
            ),
            ViewKind::Component => format!(
                "component {} {key}{description}",
                scope_of(self.plan, "containerId")
            ),
            ViewKind::Dynamic => format!(
                "dynamic {} {key}{description}",
                scope_of(self.plan, "elementId")
            ),
            ViewKind::Deployment => format!(
                "deployment {} {} {key}{description}",
                scope_of(self.plan, "softwareSystemId"),
                quote(
                    view.get("environment")
                        .and_then(Value::as_str)
                        .unwrap_or("Default")
                )
            ),
            ViewKind::Custom => format!("custom {key} {}{description}", quote(text(view, "title"))),
        };
        self.open(&head);
        self.view_body(view, kind != ViewKind::Custom);
        if kind == ViewKind::Dynamic {
            self.steps(view);
        } else {
            self.contents(kind, view);
        }
        for line in self
            .fixes
            .views
            .get(text(view, "key"))
            .cloned()
            .unwrap_or_default()
        {
            self.line(&line);
        }
        if let Some(layout) = view.get("automaticLayout").and_then(Value::as_object) {
            self.line(&auto_layout(layout));
        }
        if kind != ViewKind::Dynamic {
            self.animation(kind, view);
        }
        self.close();
    }

    fn contents(&mut self, kind: ViewKind, view: &Map<String, Value>) {
        let items: Vec<usize> = view
            .get("elements")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|e| self.plan.item_at.get(text(&object(e), "id")).copied())
            .collect();
        let included: Vec<usize> = if kind == ViewKind::Deployment {
            // An instance or infrastructure node brings the deployment nodes it's on. A node is
            // only included itself when nothing in the view is on it, as including it includes
            // all that is.
            let in_view: HashSet<&str> = items
                .iter()
                .map(|&i| self.plan.items[i].id.as_str())
                .collect();
            items
                .iter()
                .copied()
                .filter(|&i| {
                    let item = &self.plan.items[i];
                    item.kind != ElementType::DeploymentNode
                        || !item
                            .children
                            .iter()
                            .any(|&c| in_view.contains(self.plan.items[c].id.as_str()))
                })
                .collect()
        } else {
            items
        };
        for chunk in included.chunks(8) {
            let idents: Vec<String> = chunk
                .iter()
                .map(|&i| self.plan.items[i].ident.clone())
                .collect();
            self.line(&format!("include {}", idents.join(" ")));
        }
    }

    fn animation(&mut self, kind: ViewKind, view: &Map<String, Value>) {
        let steps: Vec<Vec<String>> = view
            .get("animations")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|step| {
                step.get("elements")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .filter_map(|id| self.plan.item(id))
                    .filter(|item| match kind {
                        ViewKind::Deployment => {
                            item.kind == ElementType::InfrastructureNode || item.kind.is_instance()
                        }
                        ViewKind::Custom => item.kind == ElementType::CustomElement,
                        _ => {
                            item.kind != ElementType::CustomElement && !self.is_deployment(&item.id)
                        }
                    })
                    .map(|item| item.ident.clone())
                    .collect::<Vec<_>>()
            })
            .filter(|step| !step.is_empty())
            .collect();
        if steps.is_empty() {
            return;
        }
        self.open("animation");
        for step in steps {
            self.line(&step.join(" "));
        }
        self.close();
    }

    fn steps(&mut self, view: &Map<String, Value>) {
        for step in view
            .get("relationships")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
        {
            let step = object(&step);
            let Some(r) = self
                .plan
                .relationships
                .iter()
                .find(|x| text(x, "id") == text(&step, "id"))
                .cloned()
            else {
                continue;
            };
            let order = if text(&step, "order").is_empty() {
                String::new()
            } else {
                format!("{}: ", text(&step, "order"))
            };
            let description = text(&step, "description").to_owned();
            let written = if step.get("response") == Some(&Value::Bool(true)) {
                let source = self
                    .plan
                    .item(text(&r, "destinationId"))
                    .map(|i| i.ident.clone())
                    .unwrap_or_default();
                let destination = self
                    .plan
                    .item(text(&r, "sourceId"))
                    .map(|i| i.ident.clone())
                    .unwrap_or_default();
                format!(
                    "{order}{source} -> {destination}{}",
                    trimmed(&[description, text(&r, "technology").to_owned()])
                )
            } else {
                format!(
                    "{order}{}{}",
                    self.plan.relationship_ident(text(&r, "id")),
                    trimmed(&[description])
                )
            };
            // Structurizr can't read a step's block after its description, so its link and
            // properties are left out.
            if !text(&step, "url").is_empty() || own_properties(step.get("properties")) {
                self.plan
                    .warn("Links and properties on dynamic views’ steps aren’t written.");
            }
            self.line(&written);
        }
    }

    // Styles and the rest.

    fn styles(&mut self) {
        let styles = self
            .plan
            .workspace
            .get("views")
            .and_then(|v| v.get("configuration"))
            .and_then(|c| c.get("styles"))
            .cloned()
            .unwrap_or(Value::Null);
        let elements = list(&styles, "elements").to_vec();
        let relationships = list(&styles, "relationships").to_vec();
        if elements.is_empty() && relationships.is_empty() {
            return;
        }
        self.open("styles");
        for scheme in [None, Some("Light"), Some("Dark")] {
            let of = |s: &Value| s.get("colorScheme").and_then(Value::as_str) == scheme;
            let e: Vec<&Value> = elements.iter().filter(|s| of(s)).collect();
            let r: Vec<&Value> = relationships.iter().filter(|s| of(s)).collect();
            if e.is_empty() && r.is_empty() {
                continue;
            }
            if let Some(scheme) = scheme {
                self.open(&scheme.to_lowercase());
            }
            for s in e {
                self.style(
                    "element",
                    &object(s),
                    &[
                        "shape",
                        "icon",
                        "width",
                        "height",
                        "background",
                        "stroke",
                        "strokeWidth",
                        "color",
                        "fontSize",
                        "border",
                        "opacity",
                        "metadata",
                        "description",
                        "iconPosition",
                    ],
                );
            }
            for s in r {
                self.style(
                    "relationship",
                    &object(s),
                    &[
                        "thickness",
                        "color",
                        "style",
                        "dashed",
                        "routing",
                        "jump",
                        "fontSize",
                        "width",
                        "position",
                        "opacity",
                        "metadata",
                        "description",
                    ],
                );
            }
            if scheme.is_some() {
                self.close();
            }
        }
        self.close();
    }

    fn style(&mut self, keyword: &str, style: &Map<String, Value>, fields: &[&str]) {
        self.open(&format!("{keyword} {}", quote(text(style, "tag"))));
        for &name in fields {
            if let Some(value) = style.get(name) {
                let written = if name == "icon" {
                    quote(&js_text(value))
                } else {
                    js_text(value)
                };
                self.line(&format!("{name} {written}"));
            }
        }
        self.properties(style.get("properties"));
        self.close();
    }

    fn terminology(&mut self) {
        let configuration = self
            .plan
            .workspace
            .get("views")
            .and_then(|v| v.get("configuration"))
            .cloned()
            .unwrap_or(Value::Null);
        let mut terms: Vec<(String, String)> = Vec::new();
        for (term, value) in configuration
            .get("terminology")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            if term == "enterprise" || term == "code" {
                self.plan.warn(&format!(
                    "The {term} term isn’t written, as the DSL no longer has it."
                ));
                continue;
            }
            let value = js_text(value);
            if !value.is_empty() {
                terms.push((term.clone(), value));
            }
        }
        let metadata = match configuration.get("metadataSymbols").and_then(Value::as_str) {
            Some("SquareBrackets") => Some("square"),
            Some("RoundBrackets") => Some("round"),
            Some("CurlyBrackets") => Some("curly"),
            Some("AngleBrackets") => Some("angle"),
            Some("DoubleAngleBrackets") => Some("double-angle"),
            Some("None") => Some("none"),
            _ => None,
        };
        if terms.is_empty() && metadata.is_none() {
            return;
        }
        self.open("terminology");
        for (term, value) in terms {
            self.line(&format!("{term} {}", quote(&value)));
        }
        if let Some(metadata) = metadata {
            self.line(&format!("metadata {metadata}"));
        }
        self.close();
    }

    fn configuration(&mut self) {
        let configuration = self
            .plan
            .workspace
            .get("configuration")
            .cloned()
            .unwrap_or(Value::Null);
        let scope = configuration.get("scope").and_then(Value::as_str);
        let visibility = configuration.get("visibility").and_then(Value::as_str);
        let users = list(&configuration, "users").to_vec();
        if scope.is_none() && visibility.is_none() && users.is_empty() {
            return;
        }
        self.gap();
        self.open("configuration");
        if let Some(scope) = scope {
            self.line(&format!("scope {}", scope.to_lowercase()));
        }
        if let Some(visibility) = visibility {
            self.line(&format!("visibility {}", visibility.to_lowercase()));
        }
        if !users.is_empty() {
            self.open("users");
            for u in &users {
                let u = object(u);
                let role = if text(&u, "role") == "ReadWrite" {
                    "write"
                } else {
                    "read"
                };
                self.line(&format!("{} {role}", quote(text(&u, "username"))));
            }
            self.close();
        }
        self.close();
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
