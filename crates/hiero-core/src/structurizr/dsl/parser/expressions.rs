//! Expressions naming elements and relationships, such as element.type==Container.

use super::{
    Ctx, ElementRef, ElementType, Item, Named, Parser, R, RelationshipRef, Tokens, ViewKind,
    distinct, fail, is_expression, is_properties_expression,
};

impl Parser<'_> {
    /// The elements and relationships `identifier` names, a group's elements for a group.
    pub(super) fn identifier_items(&self, identifier: &str, view: Option<usize>) -> R<Vec<Item>> {
        let mut items: Vec<Item> = self
            .elements_named(identifier, view)
            .into_iter()
            .map(Item::E)
            .collect();
        if let Some(r) = self.relationship(identifier) {
            items.push(Item::R(r));
            let id = self.model.relationship(r).id.clone();
            for &other in &self.model.relationships {
                if self
                    .model
                    .relationship(other)
                    .linked_relationship_id
                    .as_deref()
                    == Some(id.as_str())
                {
                    items.push(Item::R(other));
                }
            }
        }
        if items.is_empty() {
            return fail(format!(
                "The element/relationship \"{identifier}\" does not exist"
            ));
        }
        Ok(items)
    }

    pub(super) fn elements_named(&self, identifier: &str, view: Option<usize>) -> Vec<ElementRef> {
        let elements = match self.lookup(identifier) {
            Some(Named::Element(e)) => vec![e],
            Some(Named::Group(g)) => self.groups[g].elements.clone(),
            _ => Vec::new(),
        };
        if view.and_then(|v| self.view_kind(v)) != Some(ViewKind::Deployment) {
            return elements;
        }
        elements
            .into_iter()
            .flat_map(|e| {
                if matches!(
                    self.model.element(e).element_type,
                    ElementType::SoftwareSystem | ElementType::Container
                ) {
                    (0..self.model.element_count())
                        .filter(|&i| {
                            let el = self.model.element(i);
                            el.is_instance() && el.instance_of == Some(e)
                        })
                        .collect()
                } else {
                    vec![e]
                }
            })
            .collect()
    }

    /// What `expression` selects, as Structurizr's `ExpressionParser` does.
    pub(super) fn expression(&self, expression: &str, view: Option<usize>) -> R<Vec<Item>> {
        if expression.contains(" && ") {
            let mut parts = expression.split(" && ");
            let (a, b) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
            let right = self.evaluate(b, view)?;
            return Ok(self
                .evaluate(a, view)?
                .into_iter()
                .filter(|i| right.contains(i))
                .collect());
        }
        if expression.contains(" || ") {
            let mut parts = expression.split(" || ");
            let (a, b) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
            let mut all = self.evaluate(a, view)?;
            all.extend(self.evaluate(b, view)?);
            return Ok(distinct(all));
        }
        self.evaluate(expression, view)
    }

    #[allow(clippy::too_many_lines)]
    pub(super) fn evaluate(&self, expr: &str, view: Option<usize>) -> R<Vec<Item>> {
        let model = &self.model;
        let all_elements = || (0..model.element_count()).map(Item::E);
        let lower = expr.to_lowercase();
        let after = |prefix: &str| expr.get(prefix.len()..).unwrap_or("").to_owned();
        let view_kind = view.and_then(|v| self.view_kind(v));
        if let Some(rest) = expr.strip_prefix("element==") {
            return if is_expression(rest) {
                self.evaluate(rest, view)
            } else {
                self.identifier_items(rest, view)
            };
        }
        if let Some(rest) = expr.strip_prefix("element!=") {
            let excluded = if is_expression(rest) {
                self.evaluate(rest, view)?
            } else {
                self.identifier_items(rest, view)?
            };
            return Ok(all_elements().filter(|e| !excluded.contains(e)).collect());
        }
        if let Some(rest) = expr.strip_prefix("relationship==") {
            let rest = if rest == "*" { "*->*" } else { rest };
            return if is_expression(rest) {
                self.evaluate(rest, view)
            } else {
                self.identifier_items(rest, view)
            };
        }
        if expr == "->" {
            return fail("Unexpected identifier \"->\"");
        }
        if expr.starts_with("->") || expr.ends_with("->") {
            let mut identifier = expr;
            let afferent = identifier.starts_with("->");
            if afferent {
                identifier = &identifier[2..];
            }
            let efferent = identifier.ends_with("->");
            if efferent {
                identifier = &identifier[..identifier.len() - 2];
            }
            let identifier = identifier.trim();
            let found: Vec<ElementRef> = if is_expression(identifier) {
                self.expression(identifier, view)?
                    .into_iter()
                    .filter_map(|i| match i {
                        Item::E(e) => Some(e),
                        Item::R(_) => None,
                    })
                    .collect()
            } else {
                self.elements_named(identifier, view)
            };
            if found.is_empty() {
                return fail(format!("The element \"{identifier}\" does not exist"));
            }
            use ElementType as T;
            let types: &[ElementType] = if view_kind == Some(ViewKind::Deployment) {
                &[
                    T::CustomElement,
                    T::DeploymentNode,
                    T::InfrastructureNode,
                    T::SoftwareSystemInstance,
                    T::ContainerInstance,
                ]
            } else {
                &[
                    T::CustomElement,
                    T::Person,
                    T::SoftwareSystem,
                    T::Container,
                    T::Component,
                ]
            };
            let mut out: Vec<Item> = Vec::new();
            for &element in &found {
                out.push(Item::E(element));
                if afferent {
                    for t in types {
                        for &r in &model.relationships {
                            let rel = model.relationship(r);
                            if rel.destination == element
                                && model.element(rel.source).element_type == *t
                            {
                                out.push(Item::E(rel.source));
                            }
                        }
                    }
                }
                if efferent {
                    for t in types {
                        for &r in &model.relationships {
                            let rel = model.relationship(r);
                            if rel.source == element
                                && model.element(rel.destination).element_type == *t
                            {
                                out.push(Item::E(rel.destination));
                            }
                        }
                    }
                }
            }
            return Ok(distinct(out));
        }
        if expr.contains("->") {
            let mut parts = expr.split("->").map(str::trim);
            let (source, destination) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
            if source == "*" && destination == "*" {
                return Ok(model.relationships.iter().map(|&r| Item::R(r)).collect());
            }
            if destination == "*" {
                return self.expression(&format!("relationship.source=={source}"), view);
            }
            if source == "*" {
                return self.expression(&format!("relationship.destination=={destination}"), view);
            }
            return self.expression(
                &format!(
                    "relationship.source=={source} && relationship.destination=={destination}"
                ),
                view,
            );
        }
        if lower.starts_with("element.parent==") {
            let id = after("element.parent==");
            let Some(parent) = self.element(&id) else {
                return fail(format!("The parent element \"{id}\" does not exist"));
            };
            return Ok(all_elements()
                .filter(|i| matches!(i, Item::E(e) if model.element(*e).parent == Some(parent)))
                .collect());
        }
        if lower.starts_with("element.type==") {
            let name = after("element.type==").to_lowercase();
            use ElementType as T;
            let element_type = match name.as_str() {
                "custom" => Some(T::CustomElement),
                "person" => Some(T::Person),
                "softwaresystem" => Some(T::SoftwareSystem),
                "container" => Some(T::Container),
                "component" => Some(T::Component),
                "deploymentnode" => Some(T::DeploymentNode),
                "infrastructurenode" => Some(T::InfrastructureNode),
                "softwaresysteminstance" => Some(T::SoftwareSystemInstance),
                "containerinstance" => Some(T::ContainerInstance),
                _ => None,
            };
            let allowed: &[&str] = match view_kind {
                None => &[
                    "custom",
                    "person",
                    "softwaresystem",
                    "container",
                    "component",
                    "deploymentnode",
                    "infrastructurenode",
                    "softwaresysteminstance",
                    "containerinstance",
                ],
                Some(ViewKind::Deployment) => &[
                    "custom",
                    "deploymentnode",
                    "infrastructurenode",
                    "softwaresystem",
                    "softwaresysteminstance",
                    "container",
                    "containerinstance",
                ],
                Some(ViewKind::Custom) => &["custom"],
                Some(_) => &[
                    "custom",
                    "person",
                    "softwaresystem",
                    "container",
                    "component",
                ],
            };
            if !allowed.contains(&name.as_str()) {
                if view.is_none() {
                    return Ok(Vec::new());
                }
                return fail(format!(
                    "The element type of \"{}\" is not valid for this view",
                    after("element.type==")
                ));
            }
            return Ok(all_elements()
                .filter(|i| matches!(i, Item::E(e) if Some(model.element(*e).element_type) == element_type))
                .collect());
        }
        if lower.starts_with("element.tag==") || lower.starts_with("element.tag!=") {
            let tags = after("element.tag==");
            let tags: Vec<&str> = tags.split(',').collect();
            let equal = lower.starts_with("element.tag==");
            let has = |e: ElementRef| {
                let element = model.element(e);
                tags.iter().all(|tag| {
                    element.has_tag(tag.trim())
                        || (element.is_instance()
                            && element
                                .instance_of
                                .is_some_and(|o| model.element(o).has_tag(tag.trim())))
                })
            };
            return Ok(all_elements()
                .filter(|i| matches!(i, Item::E(e) if has(*e) == equal))
                .collect());
        }
        if lower.starts_with("element.technology==") || lower.starts_with("element.technology!=") {
            let technology = after("element.technology==");
            let equal = lower.starts_with("element.technology==");
            use ElementType as T;
            return Ok(all_elements()
                .filter(|i| {
                    let Item::E(e) = i else { return false };
                    let element = model.element(*e);
                    let tech = if element.element_type == T::ContainerInstance {
                        element
                            .instance_of
                            .map_or("", |o| model.element(o).technology.as_str())
                    } else {
                        element.technology.as_str()
                    };
                    matches!(
                        element.element_type,
                        T::Container
                            | T::Component
                            | T::DeploymentNode
                            | T::InfrastructureNode
                            | T::ContainerInstance
                    ) && (tech == technology) == equal
                })
                .collect());
        }
        let property_of = |expr: &str| -> (String, String) {
            let open = expr.find('[').map_or(0, |i| i + 1);
            let close = expr.find(']').unwrap_or(open).max(open);
            let value = expr.find("==").map_or("", |i| &expr[i + 2..]);
            (expr[open..close].to_owned(), value.to_owned())
        };
        if is_properties_expression(&lower, "element.properties[") {
            let (name, value) = property_of(expr);
            return Ok(all_elements()
                .filter(|i| {
                    let Item::E(e) = i else { return false };
                    let element = model.element(*e);
                    element.details.property(&name) == Some(value.as_str())
                        || (element.is_instance()
                            && element.instance_of.is_some_and(|o| {
                                model.element(o).details.property(&name) == Some(value.as_str())
                            }))
                })
                .collect());
        }
        if lower.starts_with("element.group==") {
            let group = expr.find("==").map_or("", |i| &expr[i + 2..]).to_owned();
            return Ok(all_elements()
                .filter(|i| matches!(i, Item::E(e) if model.element(*e).group == group))
                .collect());
        }
        let linked = |r: RelationshipRef| {
            model
                .relationship(r)
                .linked_relationship_id
                .as_deref()
                .and_then(|id| model.relationship_with_id(id))
        };
        if expr.starts_with("relationship.tag==") || expr.starts_with("relationship.tag!=") {
            let tags = after("relationship.tag==");
            let tags: Vec<&str> = tags.split(',').collect();
            let equal = expr.starts_with("relationship.tag==");
            let has = |r: RelationshipRef| {
                tags.iter().all(|tag| {
                    model.relationship(r).has_tag(tag.trim())
                        || linked(r).is_some_and(|l| model.relationship(l).has_tag(tag.trim()))
                })
            };
            return Ok(model
                .relationships
                .iter()
                .copied()
                .filter(|&r| has(r) == equal)
                .map(Item::R)
                .collect());
        }
        if is_properties_expression(&lower, "relationship.properties[") {
            let (name, value) = property_of(expr);
            return Ok(model
                .relationships
                .iter()
                .copied()
                .filter(|&r| {
                    model.relationship(r).details.property(&name) == Some(value.as_str())
                        || linked(r).is_some_and(|l| {
                            model.relationship(l).details.property(&name) == Some(value.as_str())
                        })
                })
                .map(Item::R)
                .collect());
        }
        if expr.starts_with("relationship.source==")
            || expr.starts_with("relationship.destination==")
        {
            let source = expr.starts_with("relationship.source==");
            let identifier = if source {
                after("relationship.source==")
            } else {
                after("relationship.destination==")
            };
            let mut ends: Vec<ElementRef> = Vec::new();
            if is_expression(&identifier) {
                for item in self.expression(&identifier, view)? {
                    if let Item::E(e) = item
                        && !ends.contains(&e)
                    {
                        ends.push(e);
                    }
                }
            } else {
                match self.lookup(&identifier) {
                    Some(Named::Element(found)) => {
                        ends.push(found);
                        if model.element(found).is_static()
                            && let Some(Ctx::Environment { environment, .. }) = self.stack.last()
                        {
                            let name = &self.environments[*environment];
                            for i in self.instances_of_in(found, name) {
                                if !ends.contains(&i) {
                                    ends.push(i);
                                }
                            }
                        }
                    }
                    Some(Named::Group(g)) => {
                        for &e in &self.groups[g].elements {
                            if !ends.contains(&e) {
                                ends.push(e);
                            }
                        }
                    }
                    _ => return fail(format!("The element \"{identifier}\" does not exist")),
                }
            }
            return Ok(model
                .relationships
                .iter()
                .copied()
                .filter(|&r| {
                    let rel = model.relationship(r);
                    ends.contains(if source {
                        &rel.source
                    } else {
                        &rel.destination
                    })
                })
                .map(Item::R)
                .collect());
        }
        Ok(self
            .elements_named(expr, view)
            .into_iter()
            .map(Item::E)
            .collect())
    }

    pub(super) fn find_elements(&self, t: &Tokens) -> R<Vec<ElementRef>> {
        if t.has(2) {
            return fail("Too many tokens, expected: !elements <expression>");
        }
        let expression = t.get(1);
        let elements: Vec<ElementRef> = self
            .expression(&expression, None)?
            .into_iter()
            .filter_map(|i| match i {
                Item::E(e) => Some(e),
                Item::R(_) => None,
            })
            .collect();
        if elements.is_empty() {
            return fail(format!("No elements found for expression \"{expression}\""));
        }
        Ok(elements)
    }

    pub(super) fn find_relationships(&self, t: &Tokens) -> R<Vec<RelationshipRef>> {
        if t.has(2) {
            return fail("Too many tokens, expected: !relationships <expression>");
        }
        let expression = t.get(1);
        let relationships: Vec<RelationshipRef> = self
            .expression(&expression, None)?
            .into_iter()
            .filter_map(|i| match i {
                Item::R(r) => Some(r),
                Item::E(_) => None,
            })
            .collect();
        if relationships.is_empty() {
            return fail(format!(
                "No relationships found for expression \"{expression}\""
            ));
        }
        Ok(relationships)
    }
}
