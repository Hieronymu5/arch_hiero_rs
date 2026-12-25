//! Identifiers, archetypes, and the properties and perspectives of what's parsed.

use super::{
    AnyView, Archetype, BTreeMap, Ctx, DSL_IDENTIFIER_PROPERTY, ElementRef, ElementType, Holder,
    Named, Parser, Perspective, R, RelationshipRef, archetype_type, fail, is_uuid, set_pair,
};

impl Parser<'_> {
    pub(super) fn find(&self, identifier: &str) -> Option<Named> {
        self.named_at
            .get(&identifier.to_lowercase())
            .map(|&i| self.named[i].2)
    }

    pub(super) fn identifier_of(&self, value: Named) -> Option<String> {
        self.named
            .iter()
            .find(|(_, _, v)| *v == value)
            .map(|(_, k, _)| k.clone())
    }

    pub(super) fn named_set(&mut self, lower: String, key: String, value: Named) {
        match self.named_at.get(&lower) {
            Some(&i) => self.named[i] = (lower, key, value),
            None => {
                self.named_at.insert(lower.clone(), self.named.len());
                self.named.push((lower, key, value));
            }
        }
    }

    pub(super) fn name_of(&self, value: Named) -> String {
        match value {
            Named::Element(e) => self.model.canonical_name(e),
            Named::Relationship(r) => self.model.relationship_canonical_name(r),
            Named::Group(g) => self.groups[g].name.clone(),
            Named::Environment(e) => self.environments[e].clone(),
            Named::DeploymentGroup(d) => self.deployment_groups[d].0.clone(),
        }
    }

    pub(super) fn register(&mut self, identifier: Option<&str>, value: Named) -> R<()> {
        let mut id = identifier
            .filter(|i| !i.is_empty())
            .map_or_else(|| uuid::Uuid::new_v4().to_string(), str::to_owned);
        if self.hierarchical
            && !matches!(value, Named::Relationship(_))
            && let Some(parent) = self.parent_of(value)
        {
            let parent_id = self
                .identifier_of(parent)
                .unwrap_or_else(|| "undefined".into());
            id = format!("{parent_id}.{id}");
        }
        let lower = id.to_lowercase();
        for (_, key, v) in &self.named {
            if *v == value && key.to_lowercase() != lower {
                if is_uuid(key) {
                    return fail(format!(
                        "Please assign an identifier to \"{}\" before using it",
                        self.name_of(*v)
                    ));
                }
                return fail(format!(
                    "The {} is already registered with an identifier of \"{key}\"",
                    if matches!(v, Named::Relationship(_)) {
                        "relationship"
                    } else {
                        "element"
                    }
                ));
            }
        }
        if self.named_at.contains_key(&lower) {
            return fail(format!("The identifier \"{lower}\" is already in use"));
        }
        self.named_set(lower, id, value);
        match value {
            Named::Element(e) => {
                let key = self.identifier_of(value).unwrap_or_default();
                self.model
                    .element_mut(e)
                    .details
                    .set_property(DSL_IDENTIFIER_PROPERTY, &key);
            }
            Named::Relationship(r) if identifier.is_some_and(|i| !i.is_empty()) => {
                let key = self.identifier_of(value).unwrap_or_default();
                self.model
                    .relationship_mut(r)
                    .details
                    .set_property(DSL_IDENTIFIER_PROPERTY, &key);
            }
            _ => {}
        }
        Ok(())
    }

    pub(super) fn parent_of(&mut self, value: Named) -> Option<Named> {
        match value {
            Named::Element(e) => {
                let element = self.model.element(e);
                if let Some(p) = element.parent {
                    return Some(Named::Element(p));
                }
                if element.element_type == ElementType::DeploymentNode {
                    let environment = element.environment.clone();
                    return Some(Named::Environment(self.environment(&environment)));
                }
                None
            }
            Named::Group(g) => self.groups[g].parent.map(Named::Element),
            Named::DeploymentGroup(d) => Some(Named::Environment(self.deployment_groups[d].1)),
            Named::Relationship(_) | Named::Environment(_) => None,
        }
    }

    pub(super) fn environment(&mut self, name: &str) -> usize {
        if let Some(i) = self.environments.iter().position(|e| e == name) {
            return i;
        }
        self.environments.push(name.to_owned());
        self.environments.len() - 1
    }

    /// What `identifier` names, from the context in, as Structurizr's `DslContext.getElement`.
    pub(super) fn lookup_in(
        &self,
        identifier: &str,
        context: Option<&Ctx>,
        accept: &dyn Fn(Named) -> bool,
    ) -> Option<Named> {
        let id = identifier.to_lowercase();
        let ok = |found: Option<Named>| {
            found.filter(|f| !matches!(f, Named::Relationship(_)) && accept(*f))
        };
        if self.hierarchical {
            if let Some(element) = Self::context_element(context) {
                let mut parent = Some(element);
                while let Some(p) = parent {
                    let prefix = self
                        .identifier_of(Named::Element(p))
                        .unwrap_or_else(|| "undefined".into());
                    if let Some(found) = ok(self.find(&format!("{prefix}.{id}"))) {
                        return Some(found);
                    }
                    parent = self.model.element(p).parent;
                }
            } else if let Some(Ctx::Environment { environment, .. }) = context {
                let prefix = self
                    .identifier_of(Named::Environment(*environment))
                    .unwrap_or_else(|| "undefined".into());
                if let Some(found) = ok(self.find(&format!("{prefix}.{id}"))) {
                    return Some(found);
                }
            }
        }
        ok(self.find(&id))
    }

    pub(super) fn lookup(&self, identifier: &str) -> Option<Named> {
        self.lookup_in(identifier, self.stack.last(), &|_| true)
    }

    pub(super) fn element(&self, identifier: &str) -> Option<ElementRef> {
        match self.lookup(identifier) {
            Some(Named::Element(e)) => Some(e),
            _ => None,
        }
    }

    pub(super) fn relationship(&self, identifier: &str) -> Option<RelationshipRef> {
        match self.find(identifier) {
            Some(Named::Relationship(r)) => Some(r),
            _ => None,
        }
    }

    // Archetypes.

    pub(super) fn has_archetype(&self, kind: &str, name: &str) -> bool {
        self.archetypes
            .get(kind)
            .is_some_and(|list| list.iter().any(|a| a.name == name))
    }

    pub(super) fn is_keyword_or_archetype(&self, token: &str, keyword: &str) -> bool {
        token.to_lowercase() == keyword.to_lowercase()
            || self.has_archetype(&keyword.to_lowercase(), &token.to_lowercase())
    }

    pub(super) fn is_relationship_keyword(&self, token: &str) -> bool {
        if token == "->" {
            return true;
        }
        if token.starts_with("--") && token.ends_with("->") && token.len() >= 4 {
            return self.has_archetype("->", &token[2..token.len() - 2].to_lowercase());
        }
        false
    }

    pub(super) fn archetype(&self, kind: &str, token: &str) -> Archetype {
        let mut name = token.to_owned();
        if kind == "->" && name.starts_with("--") && name.ends_with("->") && name.len() >= 4 {
            name = name[2..name.len() - 2].to_owned();
        }
        let lower = name.to_lowercase();
        self.archetypes
            .get(kind)
            .and_then(|list| list.iter().find(|a| a.name == lower))
            .cloned()
            .unwrap_or_else(|| Archetype::new(&lower, archetype_type(kind)))
    }

    pub(super) fn archetype_mut(&mut self, kind: &str, name: &str) -> Option<&mut Archetype> {
        self.archetypes
            .get_mut(kind)
            .and_then(|list| list.iter_mut().find(|a| a.name == name))
    }

    // Properties and perspectives.

    pub(super) fn add_property(&mut self, holder: &Holder, name: &str, value: &str) -> R<()> {
        match holder {
            Holder::Element(e) => self
                .model
                .element_mut(*e)
                .details
                .add_property(name, value)?,
            Holder::Relationship(r) => self
                .model
                .relationship_mut(*r)
                .details
                .add_property(name, value)?,
            Holder::Model => self.model.details.add_property(name, value)?,
            Holder::Archetype(kind, archetype) => {
                if let Some(a) = self.archetype_mut(kind, archetype) {
                    a.details.add_property(name, value)?;
                }
            }
            Holder::Workspace => set_pair(&mut self.workspace.properties, name, value),
            Holder::ViewSet => set_pair(&mut self.view_properties, name, value),
            Holder::View(v) => match &mut self.views[*v] {
                AnyView::Model(view) => set_pair(&mut view.properties, name, value),
                AnyView::Filtered(view) => set_pair(&mut view.properties, name, value),
                AnyView::Image(view) => set_pair(&mut view.properties, name, value),
            },
            Holder::ElementStyle(i) => {
                self.element_styles[*i]
                    .properties
                    .get_or_insert_with(BTreeMap::new)
                    .insert(name.to_owned(), value.to_owned());
            }
            Holder::RelationshipStyle(i) => {
                self.relationship_styles[*i]
                    .properties
                    .get_or_insert_with(BTreeMap::new)
                    .insert(name.to_owned(), value.to_owned());
            }
            Holder::Step(v, s) => {
                if let AnyView::Model(view) = &mut self.views[*v] {
                    set_pair(&mut view.steps[*s].properties, name, value);
                }
            }
        }
        Ok(())
    }

    pub(super) fn add_perspective(&mut self, holder: &Holder, perspective: Perspective) -> R<()> {
        match holder {
            Holder::Element(e) => self
                .model
                .element_mut(*e)
                .details
                .add_perspective(perspective)?,
            Holder::Relationship(r) => self
                .model
                .relationship_mut(*r)
                .details
                .add_perspective(perspective)?,
            Holder::Archetype(kind, name) => {
                if let Some(a) = self.archetype_mut(kind, name) {
                    a.details.add_perspective(perspective)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Gives `element` an archetype's properties and perspectives.
    pub(super) fn apply_archetype_details(
        &mut self,
        element: Holder,
        archetype: &Archetype,
    ) -> R<()> {
        for (k, v) in &archetype.details.properties {
            self.add_property(&element, k, v)?;
        }
        for p in &archetype.details.perspectives {
            self.add_perspective(&element, p.clone())?;
        }
        Ok(())
    }
}
