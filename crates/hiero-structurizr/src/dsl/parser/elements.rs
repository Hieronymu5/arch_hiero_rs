//! Elements: people, systems, containers, components, groups, and their tags and properties.

use super::{
    Archetype, Ctx, ElementType, Group, Holder, Named, Parser, Perspective, R, Tokens, fail,
};

impl Parser<'_> {
    pub(super) fn add_element(
        &mut self,
        element_type: ElementType,
        t: &Tokens,
        identifier: Option<&str>,
        archetype: &Archetype,
    ) -> R<()> {
        let context = self.stack.last().cloned();
        let tokens = t.without_context_start();
        let grammar = match element_type {
            ElementType::CustomElement => "element <name> [metadata] [description] [tags]",
            ElementType::Person => "person <name> [description] [tags]",
            ElementType::SoftwareSystem => "softwareSystem <name> [description] [tags]",
            ElementType::Container => "container <name> [description] [technology] [tags]",
            _ => "component <name> [description] [technology] [tags]",
        };
        let last = if matches!(
            element_type,
            ElementType::Person | ElementType::SoftwareSystem
        ) {
            3
        } else {
            4
        };
        if tokens.has(last + 1) {
            return fail(format!("Too many tokens, expected: {grammar}"));
        }
        if !tokens.has(1) {
            return fail(format!("Expected: {grammar}"));
        }
        let name = tokens.get(1);
        let group = context.as_ref().and_then(Ctx::group);
        let element = match element_type {
            ElementType::Container | ElementType::Component => {
                let Some(Ctx::Element {
                    element: parent, ..
                }) = context
                else {
                    return fail("Unexpected tokens");
                };
                let mut found = None;
                if self.extending {
                    found = self
                        .model
                        .element(parent)
                        .children
                        .iter()
                        .copied()
                        .find(|&c| self.model.element(c).name == name);
                }
                let e = match found {
                    Some(e) => e,
                    None if element_type == ElementType::Container => {
                        self.model.add_container(parent, &name)?
                    }
                    None => self.model.add_component(parent, &name)?,
                };
                let el = self.model.element_mut(e);
                el.description = if tokens.has(2) {
                    tokens.get(2)
                } else {
                    archetype.description.clone()
                };
                el.technology = if tokens.has(3) {
                    tokens.get(3)
                } else {
                    archetype.technology.clone()
                };
                e
            }
            ElementType::CustomElement => {
                let e = self.model.add_top_level(element_type, &name)?;
                let el = self.model.element_mut(e);
                el.metadata = if tokens.has(2) {
                    tokens.get(2)
                } else {
                    archetype.metadata.clone()
                };
                el.description = if tokens.has(3) {
                    tokens.get(3)
                } else {
                    archetype.description.clone()
                };
                e
            }
            _ => {
                let mut found = None;
                if self.extending {
                    found = self
                        .model
                        .top_level(element_type)
                        .into_iter()
                        .find(|&e| self.model.element(e).name == name);
                }
                let e = match found {
                    Some(e) => e,
                    None => self.model.add_top_level(element_type, &name)?,
                };
                self.model.element_mut(e).description = if tokens.has(2) {
                    tokens.get(2)
                } else {
                    archetype.description.clone()
                };
                e
            }
        };
        let own: Vec<String> = if tokens.has(last) {
            tokens.get(last).split(',').map(str::to_owned).collect()
        } else {
            Vec::new()
        };
        self.model
            .element_mut(element)
            .add_tags(archetype.tags.iter().chain(&own).map(String::as_str));
        if element_type != ElementType::CustomElement {
            self.apply_archetype_details(Holder::Element(element), archetype)?;
        }
        if let Some(group) = group {
            self.model.element_mut(element).group = self.groups[group].name.clone();
            let mut g = Some(group);
            while let Some(at) = g {
                if !self.groups[at].elements.contains(&element) {
                    self.groups[at].elements.push(element);
                }
                g = self.groups[at].outer;
            }
        }
        if t.starts_context() {
            self.stack.push(Ctx::Element {
                element,
                group: None,
            });
        }
        self.register(identifier, Named::Element(element))
    }

    pub(super) fn group(&mut self, t: &Tokens, identifier: Option<&str>) -> R<()> {
        let Some(context) = self.stack.last().cloned() else {
            return fail("Unexpected tokens");
        };
        if t.size() > 3 {
            return fail("Too many tokens, expected: group <name> {");
        }
        if !t.has(2) || t.get(2) != "{" {
            return fail("Expected: group <name> {");
        }
        let mut name = t.get(1);
        let parent_group = context.group();
        if let Some(parent) = parent_group {
            let separator = self
                .model
                .details
                .property("structurizr.groupSeparator")
                .unwrap_or_default()
                .to_owned();
            if separator.is_empty() {
                return fail(
                    "To use nested groups, please define a model property named structurizr.groupSeparator",
                );
            }
            name = format!("{}{separator}{name}", self.groups[parent].name);
        }
        let parent = match &context {
            Ctx::Element { element, .. }
                if self.model.element(*element).element_type != ElementType::DeploymentNode =>
            {
                Some(*element)
            }
            _ => None,
        };
        self.groups.push(Group {
            name,
            parent,
            outer: parent_group,
            elements: Vec::new(),
        });
        let group = self.groups.len() - 1;
        self.stack.push(context.with_group(group));
        self.register(identifier, Named::Group(group))
    }

    pub(super) fn component_group(&mut self, context: Option<&Ctx>, t: &Tokens) -> R<()> {
        let Some(Ctx::Element { element, .. }) = context else {
            return Ok(());
        };
        if t.has(2) {
            return fail("Too many tokens, expected: group <name>");
        }
        let mut group = t.one("group <name>")?;
        let current = self.model.element(*element).group.clone();
        if !current.is_empty() {
            let separator = self
                .model
                .details
                .property("structurizr.groupSeparator")
                .unwrap_or_default()
                .to_owned();
            if separator.is_empty() {
                return fail(
                    "To use nested groups, please define a model property named structurizr.groupSeparator",
                );
            }
            group = format!("{current}{separator}{group}");
        }
        self.model.element_mut(*element).group = group;
        Ok(())
    }

    pub(super) fn tags(&mut self, item: Option<&Holder>, t: &Tokens) -> R<()> {
        if !t.has(1) {
            return fail("Expected: tags <tags> [tags]");
        }
        for i in 1..t.size() {
            let token = t.get(i);
            let tags: Vec<&str> = token.split(',').collect();
            match item {
                Some(Holder::Element(e)) => self.model.element_mut(*e).add_tags(tags),
                Some(Holder::Relationship(r)) => self.model.relationship_mut(*r).add_tags(tags),
                _ => {}
            }
        }
        Ok(())
    }

    pub(super) fn property_holders(
        &self,
        context: Option<&Ctx>,
        is_group_context: bool,
    ) -> Option<Vec<Holder>> {
        Some(match context? {
            Ctx::Workspace | Ctx::Configuration => vec![Holder::Workspace],
            Ctx::Model { group } => {
                if group.is_some() {
                    return None;
                }
                vec![Holder::Model]
            }
            Ctx::Element { element, .. } => {
                if is_group_context {
                    return None;
                }
                vec![Holder::Element(*element)]
            }
            Ctx::Relationship(r) => vec![Holder::Relationship(*r)],
            Ctx::Elements { elements, .. } => {
                elements.iter().map(|&e| Holder::Element(e)).collect()
            }
            Ctx::Relationships { relationships } => relationships
                .iter()
                .map(|&r| Holder::Relationship(r))
                .collect(),
            Ctx::Views => vec![Holder::ViewSet],
            Ctx::View(v) | Ctx::Filtered(v) | Ctx::Image(v, _) => vec![Holder::View(*v)],
            Ctx::ElementStyle(i) => vec![Holder::ElementStyle(*i)],
            Ctx::RelationshipStyle(i) => vec![Holder::RelationshipStyle(*i)],
            Ctx::Archetype(k, n) => vec![Holder::Archetype(k, n.clone())],
            _ => return None,
        })
    }

    pub(super) fn property(&mut self, t: &Tokens, holders: &[Holder]) -> R<()> {
        if t.size() > 2 {
            return fail("Too many tokens, expected: <name> <value>");
        }
        if t.size() != 2 {
            return fail("Expected: <name> <value>");
        }
        for holder in holders {
            self.add_property(holder, &t.get(0), &t.get(1))?;
        }
        Ok(())
    }

    pub(super) fn perspective_line(&mut self, t: &Tokens, holders: &[Holder]) -> R<()> {
        if t.size() > 3 {
            return fail("Too many tokens, expected: <name> <description> [value]");
        }
        if !t.has(1) {
            return fail("Expected: <name> <description> [value]");
        }
        for holder in holders {
            let value = t.get(2);
            self.add_perspective(
                holder,
                Perspective {
                    name: t.get(0),
                    description: Some(t.get(1)),
                    value: (t.has(2) && !value.is_empty()).then_some(value),
                    ..Perspective::default()
                },
            )?;
        }
        Ok(())
    }

    pub(super) fn perspective_field(&mut self, t: &Tokens, lower: &str) -> R<()> {
        if !matches!(lower, "value" | "description" | "url") {
            return fail("Unexpected tokens (expected: value, description, url)");
        }
        let value = t.one(&format!("{lower} <{lower}>"))?;
        if let Some(Ctx::Perspective(_, perspective)) = self.stack.last_mut() {
            match lower {
                "value" => perspective.value = Some(value),
                "description" => perspective.description = Some(value),
                _ => perspective.url = Some(value),
            }
        }
        Ok(())
    }

    pub(super) fn user(&mut self, t: &Tokens) -> R<()> {
        if t.size() != 2 {
            return fail("Expected: <username> <read|write>");
        }
        let role = match t.get(1).to_lowercase().as_str() {
            "read" => "ReadOnly",
            "write" => "ReadWrite",
            _ => return fail("Expected: <username> <read|write>"),
        };
        self.workspace.users.push((t.get(0), role));
        Ok(())
    }

    pub(super) fn find_one(&mut self, t: &Tokens, lower: &str, identifier: Option<&str>) -> R<()> {
        if lower == "!ref" || lower == "!extend" {
            return fail(format!(
                "{lower} was previously deprecated, and has now been removed - please use !element or !relationship instead"
            ));
        }
        let tokens = t.without_context_start();
        if tokens.size() > 2 {
            return fail(format!(
                "Too many tokens, expected: {lower} <identifier|canonical name>"
            ));
        }
        let s = tokens.one(&format!("{lower} <identifier|canonical name>"))?;
        if lower == "!element" {
            let found = if s.contains("://") {
                (0..self.model.element_count())
                    .find(|&e| self.model.canonical_name(e) == s)
                    .map(Named::Element)
            } else {
                self.lookup(&s)
            };
            if let Some(Named::Environment(environment)) = found {
                if t.starts_context() {
                    self.stack.push(Ctx::Environment {
                        environment,
                        group: None,
                        removed: None,
                    });
                }
                return Ok(());
            }
            let Some(Named::Element(element)) = found else {
                return fail(format!(
                    "An element identified by \"{s}\" could not be found"
                ));
            };
            if let Some(group) = self.stack.last().and_then(Ctx::group)
                && self.model.element(element).is_static()
            {
                self.model.element_mut(element).group = self.groups[group].name.clone();
            }
            if t.starts_context() {
                self.stack.push(Ctx::Element {
                    element,
                    group: None,
                });
            }
            if let Some(identifier) = identifier {
                self.register(Some(identifier), Named::Element(element))?;
            }
        } else {
            let relationship = if s.starts_with("Relationship://") {
                self.model
                    .relationships
                    .iter()
                    .copied()
                    .find(|&r| self.model.relationship_canonical_name(r) == s)
            } else {
                self.relationship(&s)
            };
            let Some(relationship) = relationship else {
                return fail(format!(
                    "A relationship identified by \"{s}\" could not be found"
                ));
            };
            if t.starts_context() {
                self.stack.push(Ctx::Relationship(relationship));
            }
            if let Some(identifier) = identifier {
                self.register(Some(identifier), Named::Relationship(relationship))?;
            }
        }
        Ok(())
    }
}
