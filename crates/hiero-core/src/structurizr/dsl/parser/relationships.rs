//! Relationships, explicit, implicit, and in bulk, and the archetypes they and elements are defined from.

use super::{
    Archetype, Ctx, ElementRef, ElementType, Holder, Named, Parser, R, RelationshipRef, Tokens,
    archetype_type, fail,
};

impl Parser<'_> {
    pub(super) fn after_relationships(
        &mut self,
        created: Vec<RelationshipRef>,
        identifier: Option<&str>,
        t: &Tokens,
    ) -> R<()> {
        if created.len() == 1 {
            self.register(identifier, Named::Relationship(created[0]))?;
            if t.starts_context() {
                self.stack.push(Ctx::Relationship(created[0]));
            }
        } else if t.starts_context() {
            self.stack.push(Ctx::Relationships {
                relationships: created,
            });
        }
        Ok(())
    }

    pub(super) fn split_tags(text: &str) -> Vec<String> {
        text.split(',').map(str::to_owned).collect()
    }

    pub(super) fn explicit_relationship(
        &mut self,
        t: &Tokens,
        archetype: &Archetype,
    ) -> R<Vec<RelationshipRef>> {
        let grammar = "<identifier> -> <identifier> [description] [technology] [tags]";
        if t.has(6) {
            return fail(format!("Too many tokens, expected: {grammar}"));
        }
        if !t.has(2) {
            return fail(format!("Expected: {grammar}"));
        }
        let context = self.stack.last().cloned();
        let find = |this: &Self, id: &str| {
            this.element(id).or_else(|| {
                (id.to_lowercase() == "this")
                    .then(|| Self::context_element(this.stack.last()))
                    .flatten()
            })
        };
        let Some(source) = find(self, &t.get(0)) else {
            return fail(format!(
                "The source element \"{}\" does not exist",
                t.get(0)
            ));
        };
        let Some(destination) = find(self, &t.get(2)) else {
            return fail(format!(
                "The destination element \"{}\" does not exist",
                t.get(2)
            ));
        };
        let removed = match &context {
            Some(Ctx::Environment { removed, .. }) => *removed,
            _ => None,
        };
        let description = if t.has(3) {
            t.get(3)
        } else if let Some(r) = removed {
            self.model.relationship(r).description.clone()
        } else {
            archetype.description.clone()
        };
        let technology = if t.has(4) {
            t.get(4)
        } else if let Some(r) = removed {
            self.model.relationship(r).technology.clone()
        } else {
            archetype.technology.clone()
        };
        let mut tags = archetype.tags.clone();
        if t.has(5) {
            tags.extend(Self::split_tags(&t.get(5)));
        }
        let environment = match &context {
            Some(Ctx::Environment { environment, .. }) => {
                Some(self.environments[*environment].clone())
            }
            Some(Ctx::Element { element, .. })
                if self.model.element(*element).element_type == ElementType::DeploymentNode =>
            {
                Some(self.model.element(*element).environment.clone())
            }
            _ => None,
        };
        let sources = environment
            .as_ref()
            .map_or_else(|| vec![source], |env| self.instances_or_self(source, env));
        let destinations = environment.as_ref().map_or_else(
            || vec![destination],
            |env| self.instances_or_self(destination, env),
        );
        let mut created = Vec::new();
        for &s in &sources {
            for &d in &destinations {
                created.push(self.create_relationship(
                    s,
                    d,
                    &description,
                    &technology,
                    &tags,
                    archetype,
                )?);
            }
        }
        Ok(created)
    }

    pub(super) fn implicit_relationship(
        &mut self,
        t: &Tokens,
        archetype: &Archetype,
    ) -> R<Vec<RelationshipRef>> {
        let grammar = "-> <identifier> [description] [technology] [tags]";
        if t.has(5) {
            return fail(format!("Too many tokens, expected: {grammar}"));
        }
        if !t.has(1) {
            return fail(format!("Expected: {grammar}"));
        }
        let Some(source) = Self::context_element(self.stack.last()) else {
            return fail("Unexpected tokens");
        };
        let Some(destination) = self.element(&t.get(1)) else {
            return fail(format!(
                "The destination element \"{}\" does not exist",
                t.get(1)
            ));
        };
        let description = if t.has(2) {
            t.get(2)
        } else {
            archetype.description.clone()
        };
        let technology = if t.has(3) {
            t.get(3)
        } else {
            archetype.technology.clone()
        };
        let mut tags = archetype.tags.clone();
        if t.has(4) {
            tags.extend(Self::split_tags(&t.get(4)));
        }
        let destinations =
            if self.model.element(source).element_type == ElementType::InfrastructureNode {
                let environment = self.model.element(source).environment.clone();
                self.instances_or_self(destination, &environment)
            } else {
                vec![destination]
            };
        destinations
            .into_iter()
            .map(|d| {
                self.create_relationship(source, d, &description, &technology, &tags, archetype)
            })
            .collect()
    }

    pub(super) fn bulk_explicit_relationship(
        &mut self,
        t: &Tokens,
        archetype: &Archetype,
        elements: &[ElementRef],
    ) -> R<Vec<RelationshipRef>> {
        let grammar = "<identifier> -> <identifier> [description] [technology] [tags]";
        if t.has(6) {
            return fail(format!("Too many tokens, expected: {grammar}"));
        }
        if !t.has(2) {
            return fail(format!("Expected: {grammar}"));
        }
        let find = |this: &Self, id: &str| -> Vec<ElementRef> {
            match this.element(id) {
                Some(e) => vec![e],
                None if id.to_lowercase() == "this" => elements.to_vec(),
                None => Vec::new(),
            }
        };
        let sources = find(self, &t.get(0));
        if sources.is_empty() {
            return fail(format!(
                "The source element \"{}\" does not exist",
                t.get(0)
            ));
        }
        let destinations = find(self, &t.get(2));
        if destinations.is_empty() {
            return fail(format!(
                "The destination element \"{}\" does not exist",
                t.get(2)
            ));
        }
        let description = if t.has(3) {
            t.get(3)
        } else {
            archetype.description.clone()
        };
        let technology = if t.has(4) {
            t.get(4)
        } else {
            archetype.technology.clone()
        };
        let tags = if t.has(5) {
            Self::split_tags(&t.get(5))
        } else {
            archetype.tags.clone()
        };
        let mut created = Vec::new();
        for &s in &sources {
            for &d in &destinations {
                created.push(self.create_relationship(
                    s,
                    d,
                    &description,
                    &technology,
                    &tags,
                    archetype,
                )?);
            }
        }
        Ok(created)
    }

    pub(super) fn bulk_implicit_relationship(
        &mut self,
        t: &Tokens,
        archetype: &Archetype,
        elements: &[ElementRef],
    ) -> R<Vec<RelationshipRef>> {
        let grammar = "-> <identifier> [description] [technology] [tags]";
        if t.has(5) {
            return fail(format!("Too many tokens, expected: {grammar}"));
        }
        if !t.has(1) {
            return fail(format!("Expected: {grammar}"));
        }
        let Some(destination) = self.element(&t.get(1)) else {
            return fail(format!(
                "The destination element \"{}\" does not exist",
                t.get(1)
            ));
        };
        let description = if t.has(2) {
            t.get(2)
        } else {
            archetype.description.clone()
        };
        let technology = if t.has(3) {
            t.get(3)
        } else {
            archetype.technology.clone()
        };
        let tags = if t.has(4) {
            Self::split_tags(&t.get(4))
        } else {
            archetype.tags.clone()
        };
        elements
            .iter()
            .map(|&s| {
                self.create_relationship(
                    s,
                    destination,
                    &description,
                    &technology,
                    &tags,
                    archetype,
                )
            })
            .collect()
    }

    pub(super) fn instances_or_self(
        &self,
        element: ElementRef,
        environment: &str,
    ) -> Vec<ElementRef> {
        if matches!(
            self.model.element(element).element_type,
            ElementType::SoftwareSystem | ElementType::Container
        ) {
            return (0..self.model.element_count())
                .filter(|&e| {
                    let el = self.model.element(e);
                    el.is_instance()
                        && el.instance_of == Some(element)
                        && el.environment == environment
                })
                .collect();
        }
        vec![element]
    }

    pub(super) fn create_relationship(
        &mut self,
        source: ElementRef,
        destination: ElementRef,
        description: &str,
        technology: &str,
        tags: &[String],
        archetype: &Archetype,
    ) -> R<RelationshipRef> {
        let (s, d) = (self.model.element(source), self.model.element(destination));
        use ElementType as T;
        let permitted = s.element_type == T::CustomElement
            || d.element_type == T::CustomElement
            || (s.is_static() && d.is_static())
            || (s.element_type == T::DeploymentNode
                && matches!(d.element_type, T::DeploymentNode | T::InfrastructureNode))
            || (s.element_type == T::InfrastructureNode
                && matches!(
                    d.element_type,
                    T::DeploymentNode
                        | T::InfrastructureNode
                        | T::SoftwareSystemInstance
                        | T::ContainerInstance
                ))
            || (s.is_instance() && d.element_type == T::InfrastructureNode);
        if !permitted {
            return fail(format!(
                "A relationship between \"{}\" and \"{}\" is not permitted",
                self.model.canonical_name(source),
                self.model.canonical_name(destination)
            ));
        }
        let Some(r) = self.model.add_relationship(
            source,
            destination,
            description,
            technology,
            tags,
            true,
        )?
        else {
            return fail(format!(
                "A relationship between \"{}\" and \"{}\" already exists",
                self.model.canonical_name(source),
                self.model.canonical_name(destination)
            ));
        };
        self.apply_archetype_details(Holder::Relationship(r), archetype)?;
        Ok(r)
    }

    /// `source -/> destination {`: the instance relationships between them, gone.
    pub(super) fn no_relationship(&mut self, t: &Tokens) -> R<()> {
        let Some(Ctx::Environment { environment, .. }) = self.stack.last().cloned() else {
            return fail("Unexpected tokens");
        };
        if t.size() > 4 {
            return fail("Too many tokens, expected: <identifier> -/> <identifier> [description]");
        }
        let env_name = self.environments[environment].clone();
        let ends = |this: &Self, id: &str, end: &str| -> R<Vec<ElementRef>> {
            let Some(element) = this.element(id) else {
                return fail(format!("The {end} element \"{id}\" does not exist"));
            };
            let el = this.model.element(element);
            if matches!(
                el.element_type,
                ElementType::SoftwareSystem | ElementType::Container
            ) {
                return Ok(this.instances_or_self(element, &env_name));
            }
            if el.is_instance() {
                return Ok(vec![element]);
            }
            fail(format!(
                "The {end} element \"{id}\" is not valid - expecting a software system, software system instance, container, or container instance"
            ))
        };
        let sources = ends(self, &t.get(0), "source")?;
        let destinations = ends(self, &t.get(2), "destination")?;
        let description = t.has(3).then(|| t.get(3));
        let mut removed = Vec::new();
        for &s in &sources {
            for &d in &destinations {
                while let Some(r) = self.model.efferent(s, d, description.as_deref()) {
                    if self.model.relationship(r).linked_relationship_id.is_none() {
                        break;
                    }
                    self.model.remove_relationship(r);
                    removed.push(r);
                }
            }
        }
        let Some(&first) = removed.first() else {
            return fail(match &description {
                Some(d) => format!(
                    "A relationship between \"{}\" and \"{}\" with description \"{d}\" does not exist",
                    t.get(0),
                    t.get(2)
                ),
                None => format!(
                    "A relationship between \"{}\" and \"{}\" does not exist",
                    t.get(0),
                    t.get(2)
                ),
            });
        };
        let linked = self
            .model
            .relationship(first)
            .linked_relationship_id
            .clone()
            .and_then(|id| self.model.relationship_with_id(&id));
        self.stack.push(Ctx::Environment {
            environment,
            group: None,
            removed: linked,
        });
        Ok(())
    }

    // Archetypes.

    pub(super) fn define_archetype(
        &mut self,
        t: &Tokens,
        lower: &str,
        identifier: Option<&str>,
    ) -> R<()> {
        let types: [(&str, &str); 8] = [
            ("group", "group"),
            ("element", "element"),
            ("person", "person"),
            ("softwareSystem", "softwaresystem"),
            ("container", "container"),
            ("component", "component"),
            ("deploymentNode", "deploymentnode"),
            ("infrastructureNode", "infrastructurenode"),
        ];
        let kind = if self.is_relationship_keyword(&t.get(0)) {
            "->"
        } else {
            match types
                .iter()
                .find(|(keyword, _)| self.is_keyword_or_archetype(lower, keyword))
            {
                Some((_, k)) => archetype_type(k),
                None => return fail("Unexpected tokens"),
            }
        };
        let name = identifier.unwrap_or(kind).to_lowercase();
        let parent = self.archetype(kind, &t.get(0));
        let mut archetype = Archetype::new(&name, kind);
        archetype.metadata = parent.metadata;
        archetype.description = parent.description;
        archetype.technology = parent.technology;
        archetype.add_tags(parent.tags.iter().map(String::as_str));
        let list = self.archetypes.entry(kind).or_default();
        match list.iter_mut().find(|a| a.name == name) {
            Some(existing) => *existing = archetype,
            None => list.push(archetype),
        }
        if kind != "group" && t.starts_context() {
            self.stack.push(Ctx::Archetype(kind, name));
        }
        Ok(())
    }

    pub(super) fn archetype_field(
        &mut self,
        kind: &'static str,
        name: &str,
        t: &Tokens,
        lower: &str,
    ) -> R<()> {
        let holder = Holder::Archetype(kind, name.to_owned());
        match lower {
            "metadata" if kind == "element" => {
                let value = t.one("metadata <metadata>")?;
                if let Some(a) = self.archetype_mut(kind, name) {
                    a.metadata = value;
                }
            }
            "description" => {
                let value = t.one("description <description>")?;
                if let Some(a) = self.archetype_mut(kind, name) {
                    a.description = value;
                }
            }
            "technology"
                if matches!(
                    kind,
                    "container" | "component" | "deploymentnode" | "infrastructurenode" | "->"
                ) =>
            {
                let value = t.one("technology <technology>")?;
                if let Some(a) = self.archetype_mut(kind, name) {
                    a.technology = value;
                }
            }
            "tag" => {
                let value = t.one("tag <tag>")?;
                if let Some(a) = self.archetype_mut(kind, name) {
                    a.add_tags([value.as_str()]);
                }
            }
            "tags" => {
                if !t.has(1) {
                    return fail("Expected: tags <tags> [tags]");
                }
                for i in 1..t.size() {
                    let token = t.get(i);
                    if let Some(a) = self.archetype_mut(kind, name) {
                        a.add_tags(token.split(','));
                    }
                }
            }
            "properties" => self.stack.push(Ctx::Properties(vec![holder])),
            "perspectives" => self.stack.push(Ctx::Perspectives(vec![holder])),
            _ => return fail("Unexpected tokens"),
        }
        Ok(())
    }
}
