//! Lines of the model: elements, relationships, what they have, and deployment.

use super::super::{Ctx, ElementType, Holder, Named, Parser, R, Tokens, fail};
use super::{At, done};

impl Parser<'_> {
    /// Relationships, by whichever of their ends are given.
    pub(super) fn relationship_lines(
        &mut self,
        at: &At<'_>,
        t: &Tokens,
        identifier: Option<&str>,
    ) -> R<bool> {
        let &At {
            kind,
            in_element,
            is_model,
            is_environment,
            ..
        } = at;
        if t.size() >= 4 && t.get(1) == "-/>" && t.starts_context() && is_environment {
            return self.no_relationship(&t.without_context_start()).map(done);
        }
        if t.size() > 2
            && self.is_relationship_keyword(&t.get(1))
            && (is_model || is_environment || in_element)
        {
            let archetype = self.archetype("->", &t.get(1));
            let created = self.explicit_relationship(&t.without_context_start(), &archetype)?;
            return self.after_relationships(created, identifier, t).map(done);
        }
        if t.size() >= 2 && self.is_relationship_keyword(&t.get(0)) && in_element {
            let archetype = self.archetype("->", &t.get(0));
            let created = self.implicit_relationship(&t.without_context_start(), &archetype)?;
            return self.after_relationships(created, identifier, t).map(done);
        }
        if let Some(Ctx::Elements { elements, .. }) = kind {
            if t.size() > 2 && self.is_relationship_keyword(&t.get(1)) {
                let archetype = self.archetype("->", &t.get(1));
                let created = self.bulk_explicit_relationship(
                    &t.without_context_start(),
                    &archetype,
                    elements,
                )?;
                if t.starts_context() {
                    self.stack.push(Ctx::Relationships {
                        relationships: created,
                    });
                }
                return Ok(true);
            }
            if t.size() >= 2 && self.is_relationship_keyword(&t.get(0)) {
                let archetype = self.archetype("->", &t.get(1));
                let created = self.bulk_implicit_relationship(
                    &t.without_context_start(),
                    &archetype,
                    elements,
                )?;
                if t.starts_context() {
                    self.stack.push(Ctx::Relationships {
                        relationships: created,
                    });
                }
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Finding elements and relationships declared already.
    pub(super) fn finding(
        &mut self,
        at: &At<'_>,
        t: &Tokens,
        lower: &str,
        identifier: Option<&str>,
    ) -> R<bool> {
        let &At {
            kind,
            in_element,
            in_model_item,
            is_model,
            is_environment,
            ..
        } = at;
        if matches!(lower, "!element" | "!relationship" | "!ref" | "!extend")
            && (in_model_item || is_model)
        {
            return self.find_one(t, lower, identifier).map(done);
        }
        if lower == "!elements" && (is_model || is_environment || in_element) {
            let elements = self.find_elements(&t.without_context_start())?;
            if t.starts_context() {
                self.stack.push(Ctx::Elements {
                    elements,
                    parent: Box::new(kind.cloned().unwrap_or(Ctx::Workspace)),
                });
            }
            return Ok(true);
        }
        if lower == "!relationships" && (is_model || is_environment || in_element) {
            let relationships = self.find_relationships(&t.without_context_start())?;
            if t.starts_context() {
                self.stack.push(Ctx::Relationships { relationships });
            }
            return Ok(true);
        }
        Ok(false)
    }

    /// Elements of the model, and groups of them.
    pub(super) fn element_lines(
        &mut self,
        at: &At<'_>,
        t: &Tokens,
        lower: &str,
        identifier: Option<&str>,
    ) -> R<bool> {
        let &At {
            in_element,
            is_model,
            is_environment,
            element_type,
            ..
        } = at;
        if is_model && self.is_keyword_or_archetype(lower, "element") {
            let archetype = self.archetype("element", lower);
            return self
                .add_element(ElementType::CustomElement, t, identifier, &archetype)
                .map(done);
        }
        if is_model && self.is_keyword_or_archetype(lower, "person") {
            let archetype = self.archetype("person", lower);
            return self
                .add_element(ElementType::Person, t, identifier, &archetype)
                .map(done);
        }
        if is_model && self.is_keyword_or_archetype(lower, "softwareSystem") {
            let archetype = self.archetype("softwaresystem", lower);
            return self
                .add_element(ElementType::SoftwareSystem, t, identifier, &archetype)
                .map(done);
        }
        if element_type == Some(ElementType::SoftwareSystem)
            && self.is_keyword_or_archetype(lower, "container")
        {
            let archetype = self.archetype("container", lower);
            return self
                .add_element(ElementType::Container, t, identifier, &archetype)
                .map(done);
        }
        if element_type == Some(ElementType::Container)
            && self.is_keyword_or_archetype(lower, "component")
        {
            let archetype = self.archetype("component", lower);
            return self
                .add_element(ElementType::Component, t, identifier, &archetype)
                .map(done);
        }
        if is_model && lower == "enterprise" {
            return fail(
                "The enterprise keyword was previously deprecated, and has now been removed - please use group instead (https://docs.structurizr.com/dsl/language#group)",
            );
        }
        if self.is_keyword_or_archetype(lower, "group")
            && (is_model
                || is_environment
                || (in_element
                    && matches!(
                        element_type,
                        Some(
                            ElementType::SoftwareSystem
                                | ElementType::Container
                                | ElementType::DeploymentNode
                        )
                    )))
        {
            return self.group(t, identifier).map(done);
        }
        Ok(false)
    }

    /// What an element or relationship has: its tags, texts, and properties.
    pub(super) fn item_details(&mut self, at: &At<'_>, t: &Tokens, lower: &str) -> R<bool> {
        let &At {
            kind,
            in_element,
            in_model_item,
            is_group_context,
            element_type,
            model_item_holder,
            ..
        } = at;
        if matches!(lower, "tags" | "tag") && in_model_item && !is_group_context {
            return self.tags(model_item_holder, t).map(done);
        }
        if matches!(lower, "tags" | "tag") {
            match kind {
                Some(Ctx::Elements { elements, .. }) => {
                    for &e in elements {
                        self.tags(Some(&Holder::Element(e)), t)?;
                    }
                    return Ok(true);
                }
                Some(Ctx::Relationships { relationships }) => {
                    for &r in relationships {
                        self.tags(Some(&Holder::Relationship(r)), t)?;
                    }
                    return Ok(true);
                }
                _ => {}
            }
        }
        if lower == "description" && in_element && !is_group_context {
            let description = t.one("description <description>")?;
            if let Some(Ctx::Element { element, .. }) = kind {
                self.model.element_mut(*element).description = description;
            }
            return Ok(true);
        }
        if lower == "description"
            && let Some(Ctx::Elements { elements, .. }) = kind
        {
            let description = t.one("description <description>")?;
            for &e in elements {
                self.model
                    .element_mut(e)
                    .description
                    .clone_from(&description);
            }
            return Ok(true);
        }
        let has_technology = |t: ElementType| {
            matches!(
                t,
                ElementType::Container
                    | ElementType::Component
                    | ElementType::DeploymentNode
                    | ElementType::InfrastructureNode
            )
        };
        if lower == "technology"
            && in_element
            && !is_group_context
            && element_type.is_some_and(has_technology)
        {
            let technology = t.one("technology <technology>")?;
            if let Some(Ctx::Element { element, .. }) = kind {
                self.model.element_mut(*element).technology = technology;
            }
            return Ok(true);
        }
        if lower == "technology"
            && let Some(Ctx::Elements { elements, .. }) = kind
        {
            let technology = t.one("technology <technology>")?;
            for &e in elements {
                if has_technology(self.model.element(e).element_type) {
                    self.model.element_mut(e).technology.clone_from(&technology);
                }
            }
            return Ok(true);
        }
        if lower == "technology"
            && let Some(Ctx::Relationships { relationships }) = kind
        {
            let technology = t.one("technology <technology>")?;
            for &r in relationships {
                let rel = self.model.relationship(r);
                if self.model.element(rel.source).is_instance()
                    && self.model.element(rel.destination).is_instance()
                {
                    self.model
                        .relationship_mut(r)
                        .technology
                        .clone_from(&technology);
                }
            }
            return Ok(true);
        }
        if lower == "instances" && element_type == Some(ElementType::DeploymentNode) {
            let instances = Self::instances(&t.one("instances <number|range>")?)?;
            if let Some(Ctx::Element { element, .. }) = kind {
                self.model.element_mut(*element).instances = instances;
            }
            return Ok(true);
        }
        if lower == "url" && in_model_item && !is_group_context {
            let url = t.one("url <url>")?;
            match kind {
                Some(Ctx::Element { element, .. }) => self.model.element_mut(*element).url = url,
                Some(Ctx::Relationship(r)) => self.model.relationship_mut(*r).url = url,
                _ => {}
            }
            return Ok(true);
        }
        if lower == "url" {
            match kind {
                Some(Ctx::Elements { elements, .. }) => {
                    let url = t.one("url <url>")?;
                    for &e in elements {
                        self.model.element_mut(e).url.clone_from(&url);
                    }
                    return Ok(true);
                }
                Some(Ctx::Relationships { relationships }) => {
                    let url = t.one("url <url>")?;
                    for &r in relationships {
                        self.model.relationship_mut(r).url.clone_from(&url);
                    }
                    return Ok(true);
                }
                _ => {}
            }
        }
        if lower == "properties"
            && let Some(holders) = self.property_holders(kind, is_group_context)
        {
            self.stack.push(Ctx::Properties(holders));
            return Ok(true);
        }
        if lower == "perspectives" {
            let holders = if in_model_item && !is_group_context {
                model_item_holder.cloned().map(|h| vec![h])
            } else {
                match kind {
                    Some(Ctx::Elements { elements, .. }) => {
                        Some(elements.iter().map(|&e| Holder::Element(e)).collect())
                    }
                    Some(Ctx::Relationships { relationships }) => Some(
                        relationships
                            .iter()
                            .map(|&r| Holder::Relationship(r))
                            .collect(),
                    ),
                    Some(Ctx::Archetype(k, n)) => Some(vec![Holder::Archetype(k, n.clone())]),
                    _ => None,
                }
            };
            if let Some(holders) = holders {
                self.stack.push(Ctx::Perspectives(holders));
                return Ok(true);
            }
        }
        if lower == "group" && element_type == Some(ElementType::Component) {
            return self.component_group(kind, t).map(done);
        }
        Ok(false)
    }

    /// Deployment environments, and what's in them.
    pub(super) fn deployment_lines(
        &mut self,
        at: &At<'_>,
        t: &Tokens,
        lower: &str,
        identifier: Option<&str>,
    ) -> R<bool> {
        let &At {
            kind,
            is_model,
            is_environment,
            element_type,
            ..
        } = at;
        if lower == "deploymentenvironment" && is_model {
            let name = t
                .without_context_start()
                .exactly(2, "deploymentEnvironment <name> {")?;
            let environment = self.environment(&name);
            if t.starts_context() {
                self.stack.push(Ctx::Environment {
                    environment,
                    group: None,
                    removed: None,
                });
            }
            return self.register_or_reuse(identifier, environment).map(done);
        }
        if lower == "deploymentgroup"
            && let Some(Ctx::Environment { environment, .. }) = kind
        {
            let name = t
                .without_context_start()
                .exactly(2, "deploymentGroup <name>")?;
            self.deployment_groups.push((name, *environment));
            let index = self.deployment_groups.len() - 1;
            return self
                .register(identifier, Named::DeploymentGroup(index))
                .map(done);
        }
        if lower == "deploymentgroup" && element_type == Some(ElementType::DeploymentNode) {
            let Some(Ctx::Element { element: node, .. }) = kind else {
                return Ok(true);
            };
            let names = t
                .without_context_start()
                .exactly(2, "deploymentGroup <deploymentGroups>")?;
            for g in self.deployment_groups_named(&names, *node) {
                self.model.element_mut(*node).deployment_groups.insert(g);
            }
            return Ok(true);
        }
        if self.is_keyword_or_archetype(lower, "deploymentNode")
            && (is_environment || element_type == Some(ElementType::DeploymentNode))
        {
            let archetype = self.archetype("deploymentnode", lower);
            return self
                .add_deployment_node(t, identifier, &archetype)
                .map(done);
        }
        if self.is_keyword_or_archetype(lower, "infrastructureNode")
            && element_type == Some(ElementType::DeploymentNode)
        {
            let archetype = self.archetype("infrastructurenode", lower);
            return self
                .add_infrastructure_node(t, identifier, &archetype)
                .map(done);
        }
        if matches!(
            lower,
            "instanceof" | "softwaresysteminstance" | "containerinstance"
        ) && element_type == Some(ElementType::DeploymentNode)
        {
            return self.add_instance(t, identifier, lower).map(done);
        }
        if lower == "healthcheck"
            && let Some(Ctx::Element { element, .. }) = kind
            && self.model.element(*element).is_instance()
        {
            return self
                .health_check(*element, &t.without_context_start())
                .map(done);
        }
        Ok(false)
    }
}
