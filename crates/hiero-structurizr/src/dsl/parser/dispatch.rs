//! The main dispatch: what each line means in its context, in the Java parser's order.

use super::{
    AnyView, ColorScheme, Ctx, ElementType, Holder, Model, ModelViewBuilder, Named, Parser, R,
    Tokens, ViewKind, fail,
};

impl Parser<'_> {
    #[allow(clippy::too_many_lines)]
    pub(super) fn dispatch(
        &mut self,
        t: &Tokens,
        lower: &str,
        identifier: Option<&str>,
        path: &str,
    ) -> R<()> {
        let context = self.stack.last().cloned();
        let kind = context.as_ref();
        let in_element = matches!(kind, Some(Ctx::Element { .. }));
        let in_relationship = matches!(kind, Some(Ctx::Relationship(_)));
        let in_model_item = in_element || in_relationship;
        let is_model = matches!(kind, Some(Ctx::Model { .. }));
        let is_environment = matches!(kind, Some(Ctx::Environment { .. }));
        let is_group_context = kind.is_some_and(|c| c.has_group_field() && c.group().is_some());
        let element_type = match kind {
            Some(Ctx::Element { element, .. }) => Some(self.model.element(*element).element_type),
            _ => None,
        };
        let model_item_holder = match kind {
            Some(Ctx::Element { element, .. }) => Some(Holder::Element(*element)),
            Some(Ctx::Relationship(r)) => Some(Holder::Relationship(*r)),
            _ => None,
        };

        // Relationships.
        if t.size() >= 4 && t.get(1) == "-/>" && t.starts_context() && is_environment {
            return self.no_relationship(&t.without_context_start());
        }
        if t.size() > 2
            && self.is_relationship_keyword(&t.get(1))
            && (is_model || is_environment || in_element)
        {
            let archetype = self.archetype("->", &t.get(1));
            let created = self.explicit_relationship(&t.without_context_start(), &archetype)?;
            return self.after_relationships(created, identifier, t);
        }
        if t.size() >= 2 && self.is_relationship_keyword(&t.get(0)) && in_element {
            let archetype = self.archetype("->", &t.get(0));
            let created = self.implicit_relationship(&t.without_context_start(), &archetype)?;
            return self.after_relationships(created, identifier, t);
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
                return Ok(());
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
                return Ok(());
            }
        }

        // Finding.
        if matches!(lower, "!element" | "!relationship" | "!ref" | "!extend")
            && (in_model_item || is_model)
        {
            return self.find_one(t, lower, identifier);
        }
        if lower == "!elements" && (is_model || is_environment || in_element) {
            let elements = self.find_elements(&t.without_context_start())?;
            if t.starts_context() {
                self.stack.push(Ctx::Elements {
                    elements,
                    parent: Box::new(context.clone().unwrap_or(Ctx::Workspace)),
                });
            }
            return Ok(());
        }
        if lower == "!relationships" && (is_model || is_environment || in_element) {
            let relationships = self.find_relationships(&t.without_context_start())?;
            if t.starts_context() {
                self.stack.push(Ctx::Relationships { relationships });
            }
            return Ok(());
        }

        // Elements.
        if is_model && self.is_keyword_or_archetype(lower, "element") {
            let archetype = self.archetype("element", lower);
            return self.add_element(ElementType::CustomElement, t, identifier, &archetype);
        }
        if is_model && self.is_keyword_or_archetype(lower, "person") {
            let archetype = self.archetype("person", lower);
            return self.add_element(ElementType::Person, t, identifier, &archetype);
        }
        if is_model && self.is_keyword_or_archetype(lower, "softwareSystem") {
            let archetype = self.archetype("softwaresystem", lower);
            return self.add_element(ElementType::SoftwareSystem, t, identifier, &archetype);
        }
        if element_type == Some(ElementType::SoftwareSystem)
            && self.is_keyword_or_archetype(lower, "container")
        {
            let archetype = self.archetype("container", lower);
            return self.add_element(ElementType::Container, t, identifier, &archetype);
        }
        if element_type == Some(ElementType::Container)
            && self.is_keyword_or_archetype(lower, "component")
        {
            let archetype = self.archetype("component", lower);
            return self.add_element(ElementType::Component, t, identifier, &archetype);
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
            return self.group(t, identifier);
        }

        // Element properties.
        if matches!(lower, "tags" | "tag") && in_model_item && !is_group_context {
            return self.tags(model_item_holder.as_ref(), t);
        }
        if matches!(lower, "tags" | "tag") {
            match kind {
                Some(Ctx::Elements { elements, .. }) => {
                    for &e in elements {
                        self.tags(Some(&Holder::Element(e)), t)?;
                    }
                    return Ok(());
                }
                Some(Ctx::Relationships { relationships }) => {
                    for &r in relationships {
                        self.tags(Some(&Holder::Relationship(r)), t)?;
                    }
                    return Ok(());
                }
                _ => {}
            }
        }
        if lower == "description" && in_element && !is_group_context {
            let description = t.one("description <description>")?;
            if let Some(Ctx::Element { element, .. }) = kind {
                self.model.element_mut(*element).description = description;
            }
            return Ok(());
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
            return Ok(());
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
            return Ok(());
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
            return Ok(());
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
            return Ok(());
        }
        if lower == "instances" && element_type == Some(ElementType::DeploymentNode) {
            let instances = Self::instances(&t.one("instances <number|range>")?)?;
            if let Some(Ctx::Element { element, .. }) = kind {
                self.model.element_mut(*element).instances = instances;
            }
            return Ok(());
        }
        if lower == "url" && in_model_item && !is_group_context {
            let url = t.one("url <url>")?;
            match kind {
                Some(Ctx::Element { element, .. }) => self.model.element_mut(*element).url = url,
                Some(Ctx::Relationship(r)) => self.model.relationship_mut(*r).url = url,
                _ => {}
            }
            return Ok(());
        }
        if lower == "url" {
            match kind {
                Some(Ctx::Elements { elements, .. }) => {
                    let url = t.one("url <url>")?;
                    for &e in elements {
                        self.model.element_mut(e).url.clone_from(&url);
                    }
                    return Ok(());
                }
                Some(Ctx::Relationships { relationships }) => {
                    let url = t.one("url <url>")?;
                    for &r in relationships {
                        self.model.relationship_mut(r).url.clone_from(&url);
                    }
                    return Ok(());
                }
                _ => {}
            }
        }
        if lower == "properties"
            && let Some(holders) = self.property_holders(kind, is_group_context)
        {
            self.stack.push(Ctx::Properties(holders));
            return Ok(());
        }
        if lower == "perspectives" {
            let holders = if in_model_item && !is_group_context {
                model_item_holder.clone().map(|h| vec![h])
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
                return Ok(());
            }
        }
        if lower == "group" && element_type == Some(ElementType::Component) {
            return self.component_group(kind, t);
        }

        // The workspace.
        if lower == "workspace" && self.stack.is_empty() {
            return self.workspace_line(&t.without_context_start(), path);
        }
        if lower == "!impliedrelationships" || lower == "impliedrelationships" {
            return self.implied_relationships(t);
        }
        if lower == "name" && matches!(kind, Some(Ctx::Workspace)) {
            self.workspace.name = t.one("name <name>")?;
            return Ok(());
        }
        if lower == "description" && matches!(kind, Some(Ctx::Workspace)) {
            self.workspace.description = t.one("description <description>")?;
            return Ok(());
        }
        if lower == "model" && matches!(kind, Some(Ctx::Workspace)) {
            if self.parsed.contains(&"model") {
                return fail("Multiple models are not permitted in a DSL definition");
            }
            self.parsed.push("model");
            self.stack.push(Ctx::Model { group: None });
            return Ok(());
        }
        if lower == "archetypes" && is_model {
            self.stack.push(Ctx::Archetypes);
            return Ok(());
        }
        if matches!(kind, Some(Ctx::Archetypes)) {
            return self.define_archetype(t, lower, identifier);
        }
        if let Some(Ctx::Archetype(k, n)) = kind {
            return self.archetype_field(k, n, t, lower);
        }

        // Views.
        if lower == "views" && matches!(kind, Some(Ctx::Workspace)) {
            if self.parsed.contains(&"views") {
                return fail("Multiple view sets are not permitted in a DSL definition");
            }
            self.parsed.push("views");
            self.stack.push(Ctx::Views);
            return Ok(());
        }
        if lower == "styles" && matches!(kind, Some(Ctx::Views)) {
            self.stack.push(Ctx::Styles(None));
            return Ok(());
        }
        if matches!(lower, "light" | "dark") && matches!(kind, Some(Ctx::Styles(_))) {
            self.stack.push(Ctx::Styles(Some(if lower == "light" {
                ColorScheme::Light
            } else {
                ColorScheme::Dark
            })));
            return Ok(());
        }
        if lower == "element"
            && let Some(Ctx::Styles(scheme)) = kind
        {
            let index = self.element_style(t, *scheme)?;
            self.stack.push(Ctx::ElementStyle(index));
            return Ok(());
        }
        if let Some(Ctx::ElementStyle(index)) = kind {
            return self.element_style_field(*index, t, lower, path);
        }
        if lower == "relationship"
            && let Some(Ctx::Styles(scheme)) = kind
        {
            let index = self.relationship_style(t, *scheme)?;
            self.stack.push(Ctx::RelationshipStyle(index));
            return Ok(());
        }
        if let Some(Ctx::RelationshipStyle(index)) = kind {
            return self.relationship_style_field(*index, t, lower);
        }

        // Deployment.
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
            return self.register_or_reuse(identifier, environment);
        }
        if lower == "deploymentgroup"
            && let Some(Ctx::Environment { environment, .. }) = kind
        {
            let name = t
                .without_context_start()
                .exactly(2, "deploymentGroup <name>")?;
            self.deployment_groups.push((name, *environment));
            let index = self.deployment_groups.len() - 1;
            return self.register(identifier, Named::DeploymentGroup(index));
        }
        if lower == "deploymentgroup" && element_type == Some(ElementType::DeploymentNode) {
            let Some(Ctx::Element { element: node, .. }) = kind else {
                return Ok(());
            };
            let names = t
                .without_context_start()
                .exactly(2, "deploymentGroup <deploymentGroups>")?;
            for g in self.deployment_groups_named(&names, *node) {
                self.model.element_mut(*node).deployment_groups.insert(g);
            }
            return Ok(());
        }
        if self.is_keyword_or_archetype(lower, "deploymentNode")
            && (is_environment || element_type == Some(ElementType::DeploymentNode))
        {
            let archetype = self.archetype("deploymentnode", lower);
            return self.add_deployment_node(t, identifier, &archetype);
        }
        if self.is_keyword_or_archetype(lower, "infrastructureNode")
            && element_type == Some(ElementType::DeploymentNode)
        {
            let archetype = self.archetype("infrastructurenode", lower);
            return self.add_infrastructure_node(t, identifier, &archetype);
        }
        if matches!(
            lower,
            "instanceof" | "softwaresysteminstance" | "containerinstance"
        ) && element_type == Some(ElementType::DeploymentNode)
        {
            return self.add_instance(t, identifier, lower);
        }
        if lower == "healthcheck"
            && let Some(Ctx::Element { element, .. }) = kind
            && self.model.element(*element).is_instance()
        {
            return self.health_check(*element, &t.without_context_start());
        }

        // The views themselves.
        if matches!(kind, Some(Ctx::Views)) && self.view(t, lower)? {
            return Ok(());
        }
        let model_view = |views: &[AnyView], v: usize| match &views[v] {
            AnyView::Model(m) => Some(m.kind),
            _ => None,
        };
        if lower == "{"
            && let Some(Ctx::View(v)) = kind
            && model_view(&self.views, *v) == Some(ViewKind::Dynamic)
        {
            self.model_view(*v).start_parallel_sequence();
            self.stack.push(Ctx::Parallel {
                view: *v,
                has_relationships: false,
            });
            return Ok(());
        }
        if lower == "{"
            && let Some(Ctx::Parallel { view, .. }) = kind
        {
            self.model_view(*view).start_parallel_sequence();
            self.stack.push(Ctx::Parallel {
                view: *view,
                has_relationships: false,
            });
            return Ok(());
        }
        if let Some(Ctx::View(v)) = kind
            && model_view(&self.views, *v) != Some(ViewKind::Dynamic)
            && self.view_content(*v, t, lower)?
        {
            return Ok(());
        }
        if let Some(Ctx::Animation(v)) = kind {
            return self.animation_step(*v, t, 0);
        }
        if lower == "autolayout"
            && let Some(Ctx::View(v)) = kind
        {
            return self.auto_layout(*v, t);
        }
        let any_view = match kind {
            Some(Ctx::View(v) | Ctx::Filtered(v) | Ctx::Image(v, _)) => Some(*v),
            _ => None,
        };
        if lower == "default"
            && let Some(v) = any_view
        {
            self.default_view = Some(self.views[v].key().to_owned());
            return Ok(());
        }
        if matches!(lower, "title" | "description")
            && let Some(v) = any_view
        {
            let value = t.one(&format!("{lower} <{lower}>"))?;
            let (title, description) = match &mut self.views[v] {
                AnyView::Model(m) => (&mut m.title, &mut m.description),
                AnyView::Filtered(f) => (&mut f.title, &mut f.description),
                AnyView::Image(i) => (&mut i.title, &mut i.description),
            };
            if lower == "title" {
                *title = value;
            } else {
                *description = value;
            }
            return Ok(());
        }
        if let Some(Ctx::Image(v, scheme)) = kind {
            if matches!(lower, "plantuml" | "mermaid" | "kroki" | "image") {
                return self.image_content(*v, *scheme, t, lower, path);
            }
            if matches!(lower, "light" | "dark") && t.starts_context() {
                self.stack.push(Ctx::Image(
                    *v,
                    Some(if lower == "light" {
                        ColorScheme::Light
                    } else {
                        ColorScheme::Dark
                    }),
                ));
                return Ok(());
            }
        }
        let dynamic_view = match kind {
            Some(Ctx::View(v)) if model_view(&self.views, *v) == Some(ViewKind::Dynamic) => {
                Some(*v)
            }
            Some(Ctx::Parallel { view, .. }) => Some(*view),
            _ => None,
        };
        if let Some(v) = dynamic_view {
            let step = self.dynamic_step(v, t)?;
            if let Some(Ctx::Parallel {
                has_relationships, ..
            }) = self.stack.last_mut()
            {
                *has_relationships = true;
            }
            if t.starts_context() {
                self.stack.push(Ctx::Step(v, step));
            }
            return Ok(());
        }
        if let Some(Ctx::Step(v, s)) = kind {
            if lower == "url" {
                let url = t.one("url <url>")?;
                self.model_view(*v).steps[*s].url = Some(url);
                return Ok(());
            }
            if lower == "properties" {
                self.stack.push(Ctx::Properties(vec![Holder::Step(*v, *s)]));
                return Ok(());
            }
        }
        if matches!(lower, "theme" | "themes") && matches!(kind, Some(Ctx::Views | Ctx::Styles(_)))
        {
            return self.theme(t, lower, path);
        }
        if lower == "terminology" && matches!(kind, Some(Ctx::Views)) {
            self.stack.push(Ctx::Terminology);
            return Ok(());
        }
        if matches!(kind, Some(Ctx::Terminology)) {
            return self.terminology_line(t, lower);
        }

        // Configuration.
        if lower == "configuration" && matches!(kind, Some(Ctx::Workspace)) {
            self.stack.push(Ctx::Configuration);
            return Ok(());
        }
        if lower == "scope" && matches!(kind, Some(Ctx::Configuration)) {
            let scope = t
                .one("scope <landscape|softwaresystem|none>")?
                .to_lowercase();
            self.workspace.scope = match scope.as_str() {
                "landscape" => Some("Landscape"),
                "softwaresystem" => Some("SoftwareSystem"),
                "none" => None,
                _ => return fail(format!("The scope \"{scope}\" is not valid")),
            };
            return Ok(());
        }
        if lower == "visibility" && matches!(kind, Some(Ctx::Configuration)) {
            let visibility = t.one("visibility <private|public>")?.to_lowercase();
            self.workspace.visibility = match visibility.as_str() {
                "private" => Some("Private"),
                "public" => Some("Public"),
                _ => return fail(format!("The visibility \"{visibility}\" is not valid")),
            };
            return Ok(());
        }
        if lower == "users" && matches!(kind, Some(Ctx::Configuration)) {
            self.stack.push(Ctx::Users);
            return Ok(());
        }

        // Documentation and decisions: not read.
        if matches!(lower, "!docs" | "!adrs" | "!decisions")
            && (matches!(kind, Some(Ctx::Workspace))
                || (in_element
                    && matches!(
                        element_type,
                        Some(
                            ElementType::SoftwareSystem
                                | ElementType::Container
                                | ElementType::Component
                        )
                    )))
        {
            self.warnings
                .push("Documentation and decision records aren’t imported.".into());
            if t.starts_context() {
                self.stack.push(Ctx::Skipped);
            }
            return Ok(());
        }

        // Constants and variables, and identifiers.
        if lower == "!constant" {
            return fail(
                "!constant was previously deprecated, and has now been removed - please use !const or !var instead",
            );
        }
        if lower == "!const" || lower == "!var" {
            return self.constant(t, lower == "!const");
        }
        if lower == "!identifiers" && matches!(kind, Some(Ctx::Workspace | Ctx::Model { .. })) {
            let mode = t.one("!identifiers <flat|hierarchical>")?.to_lowercase();
            if mode != "flat" && mode != "hierarchical" {
                return fail("Expected: !identifiers <flat|hierarchical>");
            }
            self.hierarchical = mode == "hierarchical";
            return Ok(());
        }

        if self.stack.is_empty() && !self.have_workspace {
            return fail("Unexpected tokens (expected: workspace)");
        }
        fail("Unexpected tokens")
    }

    pub(super) fn model_view(&mut self, v: usize) -> &mut ModelViewBuilder {
        match &mut self.views[v] {
            AnyView::Model(m) => m,
            _ => unreachable!("a model view"),
        }
    }

    /// The model, and the model view `v`, to change it by the model's rules.
    pub(super) fn model_and_view(&mut self, v: usize) -> (&Model, &mut ModelViewBuilder) {
        let Self { model, views, .. } = self;
        match &mut views[v] {
            AnyView::Model(m) => (model, m),
            _ => unreachable!("a model view"),
        }
    }
}
