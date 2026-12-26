//! Writing a workspace's model as Structurizr DSL.

use super::{
    DSL_IDENTIFIER_PROPERTY, ElementType, HashMap, Map, Plan, Value, Writer, js_text, keyword,
    object, own_properties, own_tags, quote, text, trimmed,
};

impl Writer<'_> {
    pub(super) fn model(&mut self) {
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

    pub(super) fn is_deployment(&self, id: &str) -> bool {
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

    pub(super) fn environment_of(&self, r: &Map<String, Value>) -> Option<String> {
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
    pub(super) fn grouped(&mut self, items: &[usize]) {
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

    pub(super) fn write_level(
        &mut self,
        level: &[usize],
        depth: usize,
        paths: &HashMap<usize, Vec<String>>,
    ) {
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
    pub(super) fn element(&mut self, i: usize) {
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

    pub(super) fn relationship(&mut self, r: &Map<String, Value>) {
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

    pub(super) fn properties(&mut self, properties: Option<&Value>) {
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

    pub(super) fn perspectives(&mut self, perspectives: &[Value]) {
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
}
