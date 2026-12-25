//! Deployment: environments, nodes, infrastructure nodes, instances, and health checks.

use super::{
    Archetype, Ctx, ElementRef, ElementType, Holder, Named, Parser, R, Tokens, fail, js_number,
};

impl Parser<'_> {
    pub(super) fn register_or_reuse(
        &mut self,
        identifier: Option<&str>,
        environment: usize,
    ) -> R<()> {
        if self
            .identifier_of(Named::Environment(environment))
            .is_none()
            || identifier.is_some()
        {
            self.register(identifier, Named::Environment(environment))?;
        }
        Ok(())
    }

    pub(super) fn add_deployment_node(
        &mut self,
        t: &Tokens,
        identifier: Option<&str>,
        archetype: &Archetype,
    ) -> R<()> {
        let context = self.stack.last().cloned();
        let tokens = t.without_context_start();
        let grammar = "deploymentNode <name> [description] [technology] [tags] [instances] {";
        if tokens.has(6) {
            return fail(format!("Too many tokens, expected: {grammar}"));
        }
        if !tokens.has(1) {
            return fail(format!("Expected: {grammar}"));
        }
        let (parent, environment, group) = match &context {
            Some(Ctx::Element { element, group }) => (
                Some(*element),
                self.model.element(*element).environment.clone(),
                *group,
            ),
            Some(Ctx::Environment {
                environment, group, ..
            }) => (None, self.environments[*environment].clone(), *group),
            _ => return fail("Unexpected tokens"),
        };
        let node = self
            .model
            .add_deployment_node(&environment, &tokens.get(1), parent)?;
        {
            let n = self.model.element_mut(node);
            n.description = if tokens.has(2) {
                tokens.get(2)
            } else {
                archetype.description.clone()
            };
            n.technology = if tokens.has(3) {
                tokens.get(3)
            } else {
                archetype.technology.clone()
            };
        }
        if let Some(group) = group {
            self.model.element_mut(node).group = self.groups[group].name.clone();
            if !self.groups[group].elements.contains(&node) {
                self.groups[group].elements.push(node);
            }
        }
        let own: Vec<String> = if tokens.has(4) {
            Self::split_tags(&tokens.get(4))
        } else {
            Vec::new()
        };
        self.model
            .element_mut(node)
            .add_tags(archetype.tags.iter().chain(&own).map(String::as_str));
        self.apply_archetype_details(Holder::Element(node), archetype)?;
        if tokens.has(5) {
            self.model.element_mut(node).instances = Self::instances(&tokens.get(5))?;
        }
        if t.starts_context() {
            self.stack.push(Ctx::Element {
                element: node,
                group: None,
            });
        }
        self.register(identifier, Named::Element(node))
    }

    /// A deployment node's instance count, as Structurizr allows: a whole number, or a range.
    pub(super) fn instances(text: &str) -> R<String> {
        let digits = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
        if digits(text) && text.parse::<f64>().is_ok_and(|n| n >= 1.0) {
            return Ok(text.to_owned());
        }
        if let Some((low, high)) = text.split_once("..")
            && digits(low)
            && digits(high)
            && high.parse::<f64>().unwrap_or(0.0) > low.parse::<f64>().unwrap_or(0.0)
        {
            return Ok(text.to_owned());
        }
        fail("Number of instances must be a positive integer or a range")
    }

    pub(super) fn add_infrastructure_node(
        &mut self,
        t: &Tokens,
        identifier: Option<&str>,
        archetype: &Archetype,
    ) -> R<()> {
        let Some(Ctx::Element {
            element: parent,
            group,
        }) = self.stack.last().cloned()
        else {
            return fail("Unexpected tokens");
        };
        let tokens = t.without_context_start();
        let grammar = "infrastructureNode <name> [description] [technology] [tags]";
        if tokens.has(5) {
            return fail(format!("Too many tokens, expected: {grammar}"));
        }
        if !tokens.has(1) {
            return fail(format!("Expected: {grammar}"));
        }
        let node = self.model.add_infrastructure_node(parent, &tokens.get(1))?;
        {
            let n = self.model.element_mut(node);
            n.description = if tokens.has(2) {
                tokens.get(2)
            } else {
                archetype.description.clone()
            };
            n.technology = if tokens.has(3) {
                tokens.get(3)
            } else {
                archetype.technology.clone()
            };
        }
        let own: Vec<String> = if tokens.has(4) {
            Self::split_tags(&tokens.get(4))
        } else {
            Vec::new()
        };
        self.model
            .element_mut(node)
            .add_tags(archetype.tags.iter().chain(&own).map(String::as_str));
        self.apply_archetype_details(Holder::Element(node), archetype)?;
        if let Some(group) = group {
            self.model.element_mut(node).group = self.groups[group].name.clone();
            if !self.groups[group].elements.contains(&node) {
                self.groups[group].elements.push(node);
            }
        }
        if t.starts_context() {
            self.stack.push(Ctx::Element {
                element: node,
                group: None,
            });
        }
        self.register(identifier, Named::Element(node))
    }

    pub(super) fn add_instance(
        &mut self,
        t: &Tokens,
        identifier: Option<&str>,
        lower: &str,
    ) -> R<()> {
        let Some(Ctx::Element {
            element: node,
            group,
        }) = self.stack.last().cloned()
        else {
            return fail("Unexpected tokens");
        };
        let tokens = t.without_context_start();
        let keyword = match lower {
            "instanceof" => "instanceOf",
            "softwaresysteminstance" => "softwareSystemInstance",
            _ => "containerInstance",
        };
        let grammar = format!("{keyword} <identifier> [deploymentGroups] [tags]");
        if tokens.has(4) {
            return fail(format!("Too many tokens, expected: {grammar}"));
        }
        if !tokens.has(1) {
            return fail(format!("Expected: {grammar}"));
        }
        let id = tokens.get(1);
        let wanted = match lower {
            "softwaresysteminstance" => Some(ElementType::SoftwareSystem),
            "containerinstance" => Some(ElementType::Container),
            _ => None,
        };
        let model = &self.model;
        let accept = |n: Named| {
            wanted.is_none_or(
                |w| matches!(n, Named::Element(e) if model.element(e).element_type == w),
            )
        };
        let found = self.lookup_in(&id, self.stack.last(), &accept);
        let element = match found {
            Some(Named::Element(e)) => Some(e),
            _ => None,
        };
        let element = if lower == "instanceof" {
            let Some(e) = element else {
                return fail(format!("The element \"{id}\" does not exist"));
            };
            if !matches!(
                self.model.element(e).element_type,
                ElementType::SoftwareSystem | ElementType::Container
            ) {
                return fail(format!(
                    "The element \"{id}\" must be a software system or a container"
                ));
            }
            e
        } else {
            match element {
                Some(e) if Some(self.model.element(e).element_type) == wanted => e,
                _ => {
                    return fail(format!(
                        "The {} \"{id}\" does not exist",
                        if lower == "softwaresysteminstance" {
                            "software system"
                        } else {
                            "container"
                        }
                    ));
                }
            }
        };
        let groups = if tokens.has(2) {
            self.deployment_groups_named(&tokens.get(2), node)
        } else {
            Vec::new()
        };
        let instance = self.model.add_instance(node, element, &groups)?;
        if tokens.has(3) {
            let tags = tokens.get(3);
            self.model.element_mut(instance).add_tags(tags.split(','));
        }
        if let Some(group) = group {
            self.model.element_mut(instance).group = self.groups[group].name.clone();
            if !self.groups[group].elements.contains(&instance) {
                self.groups[group].elements.push(instance);
            }
        }
        if t.starts_context() {
            self.stack.push(Ctx::Element {
                element: instance,
                group: None,
            });
        }
        self.register(identifier, Named::Element(instance))
    }

    pub(super) fn deployment_groups_named(&mut self, names: &str, node: ElementRef) -> Vec<String> {
        let mut groups: Vec<String> = Vec::new();
        for name in names.split(',') {
            let mut found = self.lookup(name);
            if !matches!(found, Some(Named::DeploymentGroup(_))) {
                let environment = self.model.element(node).environment.clone();
                let env = self.environment(&environment);
                let prefix = self
                    .identifier_of(Named::Environment(env))
                    .unwrap_or_else(|| "undefined".into());
                found = self.find(&format!("{prefix}.{name}"));
            }
            if let Some(Named::DeploymentGroup(d)) = found {
                let name = self.deployment_groups[d].0.clone();
                if !groups.contains(&name) {
                    groups.push(name);
                }
            }
        }
        groups
    }

    pub(super) fn health_check(&mut self, instance: ElementRef, t: &Tokens) -> R<()> {
        let grammar = "healthCheck <name> <url> [interval] [timeout]";
        if t.has(5) {
            return fail(format!("Too many tokens, expected: {grammar}"));
        }
        if !t.has(2) {
            return fail(format!("Expected: {grammar}"));
        }
        let whole = |text: &str| js_number(text).filter(|n| n.fract() == 0.0 && n.is_finite());
        let mut interval = 60;
        let mut timeout = 0;
        if t.has(3) {
            let Some(n) = whole(&t.get(3)) else {
                return fail(format!(
                    "The interval of \"{}\" is not valid - it must be a positive integer (number of seconds)",
                    t.get(3)
                ));
            };
            if n < 1.0 {
                return fail("The interval must be a positive integer (number of seconds)");
            }
            interval = n as i64;
        }
        if t.has(4) {
            let Some(n) = whole(&t.get(4)) else {
                return fail(format!(
                    "The timeout of \"{}\" is not valid - it must be zero or a positive integer (number of milliseconds)",
                    t.get(4)
                ));
            };
            if n < 0.0 {
                return fail(
                    "The timeout must be zero or a positive integer (number of milliseconds)",
                );
            }
            timeout = n as i64;
        }
        let (name, url) = (t.get(1), t.get(2));
        let element = self.model.element_mut(instance);
        if !element
            .health_checks
            .iter()
            .any(|c| c.name == name && c.url == url)
        {
            element
                .health_checks
                .push(super::super::model::HealthCheck {
                    name,
                    url,
                    interval,
                    timeout,
                });
        }
        Ok(())
    }
}
