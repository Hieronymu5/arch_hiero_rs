//! The workspace: relationships, styles, and the whole workspace's JSON.

use super::{
    DARK_TEXT, EntryType, Exporter, GROUP_SEPARATOR, HashSet, Map, Value, built_in_tags, json,
    tags_with, text, trimmed,
};

impl Exporter {
    pub(super) fn relationship_json(&self, r: usize) -> Value {
        let rel = &self.relationships[r];
        let mut m = Map::new();
        m.insert("id".into(), json!(rel.id));
        m.insert("sourceId".into(), json!(self.entries[rel.source].id));
        m.insert(
            "destinationId".into(),
            json!(self.entries[rel.destination].id),
        );
        if let Some(d) = &rel.description {
            m.insert("description".into(), json!(d));
        }
        if let Some(t) = &rel.technology {
            m.insert("technology".into(), json!(t));
        }
        if rel.tags.iter().any(|t| t == built_in_tags::ASYNCHRONOUS) {
            m.insert("interactionStyle".into(), json!("Asynchronous"));
        } else if rel.tags.iter().any(|t| t == built_in_tags::SYNCHRONOUS) {
            m.insert("interactionStyle".into(), json!("Synchronous"));
        }
        // A copy between instances has no tags of its own, as Structurizr makes it.
        let tags = match rel.linked {
            Some(linked) => {
                m.insert(
                    "linkedRelationshipId".into(),
                    json!(self.relationships[linked].id),
                );
                rel.tags.join(",")
            }
            None => tags_with(&["Relationship"], &rel.tags),
        };
        m.insert("tags".into(), json!(tags));
        if let Some(u) = &rel.url {
            m.insert("url".into(), json!(u));
        }
        if !rel.properties.is_empty() {
            m.insert(
                "properties".into(),
                Value::Object(rel.properties.iter().cloned().collect()),
            );
        }
        if !rel.perspectives.is_empty() {
            m.insert(
                "perspectives".into(),
                Value::Array(rel.perspectives.clone()),
            );
        }
        Value::Object(m)
    }

    pub(super) fn base_json(&self, e: usize) -> Map<String, Value> {
        let entry = &self.entries[e];
        let mut m = Map::new();
        m.insert("id".into(), json!(entry.id));
        if entry.instance_of.is_none() {
            m.insert("name".into(), json!(entry.name));
        }
        if let Some(d) = &entry.description {
            m.insert("description".into(), json!(d));
        }
        m.insert(
            "tags".into(),
            json!(tags_with(entry.kind.built_in(), &entry.tags)),
        );
        if let Some(u) = &entry.url {
            m.insert("url".into(), json!(u));
        }
        if !entry.properties.is_empty() {
            m.insert(
                "properties".into(),
                Value::Object(entry.properties.iter().cloned().collect()),
            );
        }
        if !entry.perspectives.is_empty() {
            m.insert(
                "perspectives".into(),
                Value::Array(entry.perspectives.clone()),
            );
        }
        if let Some(g) = &entry.group {
            m.insert("group".into(), json!(g));
        }
        if let Some(t) = &entry.technology
            && !matches!(entry.kind, EntryType::Person | EntryType::SoftwareSystem)
        {
            m.insert("technology".into(), json!(t));
        }
        if !entry.relationships.is_empty() {
            m.insert(
                "relationships".into(),
                Value::Array(
                    entry
                        .relationships
                        .iter()
                        .map(|&r| self.relationship_json(r))
                        .collect(),
                ),
            );
        }
        m
    }

    pub(super) fn of(&self, kind: EntryType, parent: Option<usize>) -> Vec<usize> {
        (0..self.entries.len())
            .filter(|&e| self.entries[e].kind == kind && self.entries[e].parent == parent)
            .collect()
    }

    pub(super) fn node_json(&self, n: usize) -> Value {
        let mut m = self.base_json(n);
        m.insert("environment".into(), json!(self.entries[n].environment));
        m.insert(
            "instances".into(),
            json!(
                self.entries[n]
                    .instances
                    .clone()
                    .unwrap_or_else(|| "1".into())
            ),
        );
        let children = self.of(EntryType::DeploymentNode, Some(n));
        if !children.is_empty() {
            m.insert(
                "children".into(),
                Value::Array(children.into_iter().map(|c| self.node_json(c)).collect()),
            );
        }
        let infrastructure = self.of(EntryType::InfrastructureNode, Some(n));
        if !infrastructure.is_empty() {
            m.insert(
                "infrastructureNodes".into(),
                Value::Array(
                    infrastructure
                        .into_iter()
                        .map(|i| {
                            let mut b = self.base_json(i);
                            b.insert("environment".into(), json!(self.entries[i].environment));
                            Value::Object(b)
                        })
                        .collect(),
                ),
            );
        }
        for (kind, key, of_key) in [
            (
                EntryType::SoftwareSystemInstance,
                "softwareSystemInstances",
                "softwareSystemId",
            ),
            (
                EntryType::ContainerInstance,
                "containerInstances",
                "containerId",
            ),
        ] {
            let instances = self.of(kind, Some(n));
            if !instances.is_empty() {
                m.insert(
                    key.into(),
                    Value::Array(
                        instances
                            .into_iter()
                            .map(|i| {
                                let mut b = self.base_json(i);
                                b.insert("environment".into(), json!(self.entries[i].environment));
                                b.insert("instanceId".into(), json!(1));
                                let of = self.entries[i]
                                    .instance_of
                                    .map(|o| self.entries[o].id.clone());
                                b.insert(of_key.into(), json!(of));
                                Value::Object(b)
                            })
                            .collect(),
                    ),
                );
            }
        }
        Value::Object(m)
    }

    pub(super) fn workspace(&mut self) -> Value {
        let used: HashSet<EntryType> = self.entries.iter().map(|e| e.kind).collect();
        let mut element_styles: Vec<Value> = [
            ("Person", EntryType::Person),
            ("Software System", EntryType::SoftwareSystem),
            ("Container", EntryType::Container),
            ("Component", EntryType::Component),
        ]
        .into_iter()
        .filter(|(_, kind)| used.contains(kind))
        .map(|(tag, _)| {
            let mut s = json!({
                "tag": tag,
                "background": hiero_core::palette::BLUE.fill,
                "stroke": hiero_core::palette::BLUE.border,
                "color": DARK_TEXT,
            });
            if tag == "Person" {
                s["shape"] = json!("Person");
            }
            s
        })
        .collect();
        let terminology = self.terminology();
        element_styles.extend(self.styles.iter().map(|(_, s)| Value::Object(s.clone())));
        let main = self.all.first().cloned().unwrap_or_default();
        let mut model = Map::new();
        if self.nested_groups {
            model.insert(
                "properties".into(),
                json!({"structurizr.groupSeparator": GROUP_SEPARATOR}),
            );
        }
        let people: Vec<Value> = self
            .of(EntryType::Person, None)
            .into_iter()
            .map(|e| Value::Object(self.base_json(e)))
            .collect();
        if !people.is_empty() {
            model.insert("people".into(), Value::Array(people));
        }
        let custom: Vec<Value> = self
            .of(EntryType::CustomElement, None)
            .into_iter()
            .map(|e| {
                let mut b = self.base_json(e);
                if let Some(m) = &self.entries[e].metadata {
                    b.insert("metadata".into(), json!(m));
                }
                Value::Object(b)
            })
            .collect();
        if !custom.is_empty() {
            model.insert("customElements".into(), Value::Array(custom));
        }
        let systems: Vec<Value> = self
            .of(EntryType::SoftwareSystem, None)
            .into_iter()
            .map(|s| {
                let mut b = self.base_json(s);
                let containers = self.of(EntryType::Container, Some(s));
                if !containers.is_empty() {
                    b.insert(
                        "containers".into(),
                        Value::Array(
                            containers
                                .into_iter()
                                .map(|c| {
                                    let mut cb = self.base_json(c);
                                    let components = self.of(EntryType::Component, Some(c));
                                    if !components.is_empty() {
                                        cb.insert(
                                            "components".into(),
                                            Value::Array(
                                                components
                                                    .into_iter()
                                                    .map(|x| Value::Object(self.base_json(x)))
                                                    .collect(),
                                            ),
                                        );
                                    }
                                    Value::Object(cb)
                                })
                                .collect(),
                        ),
                    );
                }
                Value::Object(b)
            })
            .collect();
        if !systems.is_empty() {
            model.insert("softwareSystems".into(), Value::Array(systems));
        }
        let nodes: Vec<Value> = self
            .of(EntryType::DeploymentNode, None)
            .into_iter()
            .map(|n| self.node_json(n))
            .collect();
        if !nodes.is_empty() {
            model.insert("deploymentNodes".into(), Value::Array(nodes));
        }
        let mut views: Map<String, Value> = self
            .views
            .iter()
            .map(|(l, v)| ((*l).to_owned(), Value::Array(v.clone())))
            .collect();
        let mut configuration = Map::new();
        // The diagram exported, which the others are under: the top again when imported.
        if let Some(top) = &self.top_key {
            configuration.insert("defaultView".into(), json!(top));
        }
        if !element_styles.is_empty() {
            configuration.insert("styles".into(), json!({"elements": element_styles}));
        }
        if !terminology.is_empty() {
            configuration.insert("terminology".into(), Value::Object(terminology));
        }
        views.insert("configuration".into(), Value::Object(configuration));
        let mut workspace = Map::new();
        workspace.insert(
            "name".into(),
            json!(text(&main, "name").unwrap_or_default()),
        );
        if let Some(d) = trimmed(&main, "description") {
            workspace.insert("description".into(), json!(d));
        }
        workspace.insert("model".into(), Value::Object(model));
        workspace.insert("views".into(), Value::Object(views));
        Value::Object(workspace)
    }
}
