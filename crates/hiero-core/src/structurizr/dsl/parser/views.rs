//! Views: their kinds, what they include and exclude, animation steps, layout, and images.

use super::{
    AnyView, ColorScheme, Ctx, ElementRef, ElementType, Fail, FilteredViewBuilder,
    ImageViewBuilder, Item, ModelViewBuilder, Named, Parser, R, RelationshipRef, Tokens, ViewKind,
    deflate_raw_stored, fail, image_type, is_expression, is_integer, is_web, json,
    plant_uml_base64, resolve, to_base64, zlib,
};

impl Parser<'_> {
    pub(super) fn next_order(&self) -> i64 {
        self.views.iter().map(AnyView::order).fold(0, i64::max) + 1
    }

    pub(super) fn new_key(&self, key: &str, prefix: &str) -> R<String> {
        if !key.is_empty() {
            if !key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            {
                return fail("View keys can only contain the following characters: a-zA-Z0-9_-");
            }
            if self.views.iter().any(|v| v.key() == key) {
                return fail(format!("A view with the key {key} already exists."));
            }
            return Ok(key.to_owned());
        }
        let mut n = 1;
        loop {
            let generated = format!("{prefix}-{n:03}");
            if !self.views.iter().any(|v| v.key() == generated) {
                return Ok(generated);
            }
            n += 1;
        }
    }

    pub(super) fn scoped(
        &self,
        tokens: &Tokens,
        index: usize,
        types: &[ElementType],
        what: &str,
        not_what: &str,
    ) -> R<ElementRef> {
        let id = tokens.get(index);
        let Some(element) = self.element(&id) else {
            return fail(format!("The {what} \"{id}\" does not exist"));
        };
        if !types.contains(&self.model.element(element).element_type) {
            return fail(format!("The element \"{id}\" is not {not_what}"));
        }
        Ok(element)
    }

    pub(super) fn make_view(
        &mut self,
        kind: ViewKind,
        prefix: &str,
        key: &str,
        description: &str,
        scope: Option<ElementRef>,
    ) -> R<usize> {
        let new_key = self.new_key(key, prefix)?;
        let order = self.next_order();
        let mut view = ModelViewBuilder::new(
            kind,
            &self.model,
            new_key,
            order,
            description.to_owned(),
            scope,
        )?;
        view.generated_key = key.is_empty();
        self.views.push(AnyView::Model(view));
        let index = self.views.len() - 1;
        self.stack.push(Ctx::View(index));
        Ok(index)
    }

    /// Starts a view for `views`' line `t`, or says it isn't one.
    pub(super) fn view(&mut self, t: &Tokens, lower: &str) -> R<bool> {
        let tokens = t.without_context_start();
        let optional = |i: usize| {
            if tokens.has(i) {
                tokens.get(i)
            } else {
                String::new()
            }
        };
        match lower {
            "systemlandscape" => {
                if tokens.has(3) {
                    return fail(
                        "Too many tokens, expected: systemLandscape [key] [description] {",
                    );
                }
                self.make_view(
                    ViewKind::SystemLandscape,
                    "SystemLandscape",
                    &optional(1),
                    &optional(2),
                    None,
                )?;
                Ok(true)
            }
            "systemcontext" | "container" | "component" => {
                let grammar = match lower {
                    "systemcontext" => "systemContext <software system identifier>",
                    "container" => "container <software system identifier>",
                    _ => "component <container identifier>",
                };
                if tokens.has(4) {
                    return fail(format!(
                        "Too many tokens, expected: {grammar} [key] [description] {{"
                    ));
                }
                if !tokens.has(1) {
                    return fail(format!("Expected: {grammar} [key] [description] {{"));
                }
                let scope = if lower == "component" {
                    self.scoped(
                        &tokens,
                        1,
                        &[ElementType::Container],
                        "container",
                        "a container",
                    )?
                } else {
                    self.scoped(
                        &tokens,
                        1,
                        &[ElementType::SoftwareSystem],
                        "software system",
                        "a software system",
                    )?
                };
                let (kind, prefix) = match lower {
                    "systemcontext" => (ViewKind::SystemContext, "SystemContext"),
                    "container" => (ViewKind::Container, "Container"),
                    _ => (ViewKind::Component, "Component"),
                };
                self.make_view(kind, prefix, &optional(2), &optional(3), Some(scope))?;
                Ok(true)
            }
            "dynamic" => {
                if tokens.has(4) {
                    return fail(
                        "Too many tokens, expected: dynamic <*|software system identifier|container identifier> [key] [description] {",
                    );
                }
                if !tokens.has(1) {
                    return fail(
                        "Expected: dynamic <*|software system identifier|container identifier> [key] [description] {",
                    );
                }
                let scope = if tokens.get(1) == "*" {
                    None
                } else {
                    Some(self.scoped(
                        &tokens,
                        1,
                        &[ElementType::SoftwareSystem, ElementType::Container],
                        "software system or container",
                        "a software system or container",
                    )?)
                };
                self.make_view(
                    ViewKind::Dynamic,
                    "Dynamic",
                    &optional(2),
                    &optional(3),
                    scope,
                )?;
                Ok(true)
            }
            "deployment" => {
                if tokens.has(5) {
                    return fail(
                        "Too many tokens, expected: deployment <*|software system identifier> <environment> [key] [description] {",
                    );
                }
                if !tokens.has(2) {
                    return fail(
                        "Expected: deployment <*|software system identifier> <environment> [key] [description] {",
                    );
                }
                let mut environment = tokens.get(2);
                if let Some(Named::Environment(e)) = self.lookup(&environment) {
                    environment = self.environments[e].clone();
                }
                if !self
                    .model
                    .top_level(ElementType::DeploymentNode)
                    .iter()
                    .any(|&n| self.model.element(n).environment == environment)
                {
                    return fail(format!("The environment \"{environment}\" does not exist"));
                }
                let scope = if tokens.get(1) == "*" {
                    None
                } else {
                    Some(self.scoped(
                        &tokens,
                        1,
                        &[ElementType::SoftwareSystem],
                        "software system",
                        "a software system",
                    )?)
                };
                let v = self.make_view(
                    ViewKind::Deployment,
                    "Deployment",
                    &optional(3),
                    &optional(4),
                    scope,
                )?;
                self.model_view(v).environment = environment;
                Ok(true)
            }
            "custom" => {
                if tokens.has(4) {
                    return fail("Too many tokens, expected: custom [key] [title] [description] {");
                }
                let v =
                    self.make_view(ViewKind::Custom, "Custom", &optional(1), &optional(3), None)?;
                self.model_view(v).title = optional(2);
                Ok(true)
            }
            "filtered" => {
                self.filtered_view(t)?;
                Ok(true)
            }
            "image" => {
                if tokens.has(3) {
                    return fail("Too many tokens, expected: image <*|element identifier> [key] {");
                }
                if !tokens.has(1) {
                    return fail("Expected: image <*|element identifier> [key] {");
                }
                let key = self.new_key(&optional(2), "Image")?;
                let mut element = None;
                if tokens.get(1) != "*" {
                    element = self.element(&tokens.get(1));
                    if element.is_none() {
                        return fail(format!("The element \"{}\" does not exist", tokens.get(1)));
                    }
                }
                let view = ImageViewBuilder {
                    key,
                    generated_key: optional(2).is_empty(),
                    order: self.next_order(),
                    element,
                    ..ImageViewBuilder::default()
                };
                self.views.push(AnyView::Image(view));
                self.stack.push(Ctx::Image(self.views.len() - 1, None));
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    pub(super) fn filtered_view(&mut self, t: &Tokens) -> R<()> {
        let tokens = t.without_context_start();
        let grammar = "filtered <baseKey> <include|exclude> <tags> [key] [description]";
        if tokens.has(6) {
            return fail(format!("Too many tokens, expected: {grammar}"));
        }
        if !tokens.has(3) {
            return fail(format!("Expected: {grammar}"));
        }
        let mode = tokens.get(2).to_lowercase();
        if mode != "include" && mode != "exclude" {
            return fail("Filter mode should be include or exclude");
        }
        let base_key = tokens.get(1);
        let Some(base) = self.views.iter().find(|v| v.key() == base_key) else {
            return fail(format!("The view \"{base_key}\" does not exist"));
        };
        let AnyView::Model(base) = base else {
            return fail(format!(
                "The view \"{base_key}\" must be a System Landscape, System Context, Container, Component, or Deployment view"
            ));
        };
        if matches!(base.kind, ViewKind::Dynamic | ViewKind::Custom) {
            return fail(format!(
                "The view \"{base_key}\" must be a System Landscape, System Context, Container, Component, or Deployment view"
            ));
        }
        if base.automatic_layout.is_some() {
            return fail(format!(
                "The view \"{base_key}\" has automatic layout enabled - this is not supported for filtered views"
            ));
        }
        let base_name = base.name(&self.model);
        let base_view_key = base.key.clone();
        let mut tags: Vec<String> = Vec::new();
        for tag in tokens.get(3).split(',').filter(|t| !t.is_empty()) {
            let tag = tag.trim().to_owned();
            if !tags.contains(&tag) {
                tags.push(tag);
            }
        }
        let key = self.new_key(
            &if tokens.has(4) {
                tokens.get(4)
            } else {
                String::new()
            },
            "Filtered",
        )?;
        let view = FilteredViewBuilder {
            key,
            order: self.next_order(),
            title: String::new(),
            description: if tokens.has(5) {
                tokens.get(5)
            } else {
                String::new()
            },
            properties: Vec::new(),
            base_name,
            base_view_key,
            mode: if mode == "include" {
                "Include"
            } else {
                "Exclude"
            },
            tags,
        };
        self.views.push(AnyView::Filtered(view));
        if t.starts_context() {
            self.stack.push(Ctx::Filtered(self.views.len() - 1));
        }
        Ok(())
    }

    /// `include`, `exclude`, `animation`, and `animationStep` in a static, deployment, or
    /// custom view.
    pub(super) fn view_content(&mut self, v: usize, t: &Tokens, lower: &str) -> R<bool> {
        match lower {
            "include" => {
                self.include_in_view(v, t)?;
                Ok(true)
            }
            "exclude" => {
                if !t.has(1) {
                    return fail(
                        "Expected: exclude <identifier|expression> [identifier|expression...]",
                    );
                }
                for i in 1..t.size() {
                    let token = t.get(i);
                    let items = if is_expression(&token) {
                        self.expression(&token, Some(v))?
                    } else {
                        self.identifier_items(&token, Some(v))?
                    };
                    for item in items {
                        self.remove_from_view(v, item)?;
                    }
                }
                Ok(true)
            }
            "animationstep" => {
                if !t.has(1) {
                    return fail(
                        "Expected: animationStep <identifier|element expression> [identifier|element expression...]",
                    );
                }
                self.animation_step(v, t, 1)?;
                Ok(true)
            }
            "animation" => {
                self.stack.push(Ctx::Animation(v));
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    pub(super) fn view_kind(&self, v: usize) -> Option<ViewKind> {
        match &self.views[v] {
            AnyView::Model(m) => Some(m.kind),
            _ => None,
        }
    }

    pub(super) fn include_in_view(&mut self, v: usize, t: &Tokens) -> R<()> {
        if !t.has(1) {
            return fail(
                "Expected: include <*|identifier|expression> [*|identifier|expression...]",
            );
        }
        for i in 1..t.size() {
            let token = t.get(i);
            let kind = self.view_kind(v);
            if token == "*" || token == "element==*" {
                let (model, view) = self.model_and_view(v);
                view.add_default_elements(model, true)?;
            } else if token == "*?"
                && matches!(
                    kind,
                    Some(ViewKind::SystemContext | ViewKind::Container | ViewKind::Component)
                )
            {
                let (model, view) = self.model_and_view(v);
                view.add_default_elements(model, false)?;
            } else if is_expression(&token) {
                for item in self.expression(&token, Some(v))? {
                    self.add_to_view(v, item, None)?;
                }
            } else {
                for item in self.identifier_items(&token, Some(v))? {
                    self.add_to_view(v, item, Some(&token))?;
                }
            }
        }
        Ok(())
    }

    pub(super) fn allowed_in(kind: ViewKind) -> &'static [ElementType] {
        use ElementType as T;
        match kind {
            ViewKind::Custom => &[T::CustomElement],
            ViewKind::Container => &[T::CustomElement, T::Person, T::SoftwareSystem, T::Container],
            ViewKind::Component => &[
                T::CustomElement,
                T::Person,
                T::SoftwareSystem,
                T::Container,
                T::Component,
            ],
            _ => &[T::CustomElement, T::Person, T::SoftwareSystem],
        }
    }

    pub(super) fn instances_of_in(&self, of: ElementRef, environment: &str) -> Vec<ElementRef> {
        (0..self.model.element_count())
            .filter(|&e| {
                let el = self.model.element(e);
                el.is_instance() && el.instance_of == Some(of) && el.environment == environment
            })
            .collect()
    }

    pub(super) fn add_to_view(&mut self, v: usize, item: Item, identifier: Option<&str>) -> R<()> {
        let kind = self.view_kind(v).unwrap_or(ViewKind::SystemLandscape);
        let e = match item {
            Item::R(r) => {
                let (model, view) = self.model_and_view(v);
                let rel = model.relationship(r);
                if view.has(rel.source) && view.has(rel.destination) {
                    view.add_relationship(model, r);
                } else if kind == ViewKind::Deployment {
                    let is_static_pair = [rel.source, rel.destination].iter().all(|&x| {
                        matches!(
                            model.element(x).element_type,
                            ElementType::SoftwareSystem | ElementType::Container
                        )
                    });
                    if is_static_pair {
                        let id = rel.id.clone();
                        for &other in &model.relationships {
                            let o = model.relationship(other);
                            if o.linked_relationship_id.as_deref() == Some(id.as_str())
                                && view.has(o.source)
                                && view.has(o.destination)
                            {
                                view.add_relationship(model, other);
                            }
                        }
                    }
                }
                return Ok(());
            }
            Item::E(e) => e,
        };
        let result: R<()> = (|| {
            let element_type = self.model.element(e).element_type;
            if kind == ViewKind::Deployment {
                let environment = self.model_view(v).environment.clone();
                if element_type == ElementType::CustomElement {
                    let (model, view) = self.model_and_view(v);
                    view.add_element(model, e, true)?;
                } else if element_type == ElementType::DeploymentNode {
                    let (model, view) = self.model_and_view(v);
                    view.add_deployment_node(model, e, true)?;
                } else if element_type == ElementType::InfrastructureNode
                    || element_type.is_instance()
                {
                    let (model, view) = self.model_and_view(v);
                    view.add_deployed(model, e)?;
                } else if matches!(
                    element_type,
                    ElementType::SoftwareSystem | ElementType::Container
                ) {
                    for instance in self.instances_of_in(e, &environment) {
                        let (model, view) = self.model_and_view(v);
                        view.add_deployed(model, instance)?;
                    }
                } else if let Some(identifier) = identifier {
                    return fail(format!(
                        "The element \"{identifier}\" can not be added to this type of view"
                    ));
                }
                return Ok(());
            }
            if Self::allowed_in(kind).contains(&element_type) {
                let (model, view) = self.model_and_view(v);
                view.add_element(model, e, true)?;
            } else if let Some(identifier) = identifier {
                return fail(format!(
                    "The element \"{identifier}\" can not be added to this type of view"
                ));
            }
            Ok(())
        })();
        match result {
            Err(Fail::NotPermitted(_)) => Ok(()),
            other => other,
        }
    }

    pub(super) fn remove_from_view(&mut self, v: usize, item: Item) -> R<()> {
        let kind = self.view_kind(v).unwrap_or(ViewKind::SystemLandscape);
        let e = match item {
            Item::R(r) => {
                let (model, view) = self.model_and_view(v);
                view.remove_relationship(r);
                if kind == ViewKind::Deployment {
                    let id = model.relationship(r).id.clone();
                    let linked: Vec<RelationshipRef> = view
                        .relationships
                        .iter()
                        .map(|x| x.relationship)
                        .filter(|&x| {
                            model.relationship(x).linked_relationship_id.as_deref()
                                == Some(id.as_str())
                        })
                        .collect();
                    for x in linked {
                        view.remove_relationship(x);
                    }
                }
                return Ok(());
            }
            Item::E(e) => e,
        };
        let element_type = self.model.element(e).element_type;
        if kind == ViewKind::Deployment {
            if element_type == ElementType::DeploymentNode {
                let (model, view) = self.model_and_view(v);
                view.remove_deployment_node(model, e)?;
            } else if matches!(
                element_type,
                ElementType::SoftwareSystem | ElementType::Container
            ) {
                let environment = self.model_view(v).environment.clone();
                for instance in self.instances_of_in(e, &environment) {
                    let (model, view) = self.model_and_view(v);
                    view.remove_element(model, instance)?;
                }
            } else {
                let (model, view) = self.model_and_view(v);
                view.remove_element(model, e)?;
            }
            return Ok(());
        }
        if Self::allowed_in(kind).contains(&element_type) {
            let (model, view) = self.model_and_view(v);
            view.remove_element(model, e)?;
        }
        Ok(())
    }

    pub(super) fn animation_step(&mut self, v: usize, t: &Tokens, start: usize) -> R<()> {
        let kind = self.view_kind(v).unwrap_or(ViewKind::SystemLandscape);
        let mut elements: Vec<ElementRef> = Vec::new();
        for i in start..t.size() {
            let token = t.get(i);
            let expression = is_expression(&token);
            let items = if expression {
                self.expression(&token, Some(v))?
            } else {
                self.identifier_items(&token, Some(v))?
            };
            if !expression && items.is_empty() {
                return fail(format!("The element \"{token}\" does not exist"));
            }
            for item in items {
                let Item::E(e) = item else { continue };
                let element = self.model.element(e);
                let fits = match kind {
                    ViewKind::Deployment => {
                        element.is_instance()
                            || element.element_type == ElementType::InfrastructureNode
                    }
                    ViewKind::Custom => element.element_type == ElementType::CustomElement,
                    _ => element.is_static() && element.element_type != ElementType::CustomElement,
                };
                if fits {
                    elements.push(e);
                }
            }
        }
        if elements.is_empty() {
            return fail(if kind == ViewKind::Deployment {
                "No software system instances, container instances, or infrastructure nodes were found"
            } else {
                "No elements were found"
            });
        }
        let (model, view) = self.model_and_view(v);
        view.add_animation(model, &elements)?;
        Ok(())
    }

    pub(super) fn auto_layout(&mut self, v: usize, t: &Tokens) -> R<()> {
        if t.has(6) {
            return fail(
                "Too many tokens, expected: autoLayout [rankDirection] [rankSeparation] [nodeSeparation] [edgeSeparation] [vertices]",
            );
        }
        let mut rank_direction = "LeftRight";
        if t.has(1) {
            rank_direction = match t.get(1).as_str() {
                "tb" => "TopBottom",
                "bt" => "BottomTop",
                "lr" => "LeftRight",
                "rl" => "RightLeft",
                _ => return fail("Valid rank directions are: tb|bt|lr|rl"),
            };
        }
        let number = |i: usize, fallback: i64, what: &str| -> R<i64> {
            if !t.has(i) {
                return Ok(fallback);
            }
            let text = t.get(i);
            if !is_integer(&text) {
                return fail(format!("{what} must be positive integer in pixels"));
            }
            text.parse::<i64>()
                .map_err(|_| Fail::Message(format!("{what} must be positive integer in pixels")))
        };
        let rank_separation = number(2, 100, "Rank separation")?;
        let node_separation = number(3, 50, "Node separation")?;
        let edge_separation = number(4, 50, "Edge separation")?;
        let mut vertices = true;
        if t.has(5) {
            vertices = match t.get(5).to_lowercase().as_str() {
                "true" => true,
                "false" => false,
                _ => return fail("Vertices must be true or false"),
            };
        }
        self.model_view(v).automatic_layout = Some(json!({
            "rankDirection": rank_direction,
            "rankSeparation": rank_separation,
            "nodeSeparation": node_separation,
            "edgeSeparation": edge_separation,
            "vertices": vertices,
        }));
        Ok(())
    }

    pub(super) fn dynamic_step(&mut self, v: usize, t: &Tokens) -> R<usize> {
        let mut tokens = t.clone();
        let mut order: Option<String> = None;
        if tokens.size() > 0 && tokens.get(0).ends_with(':') {
            let first = tokens.get(0);
            order = Some(first[..first.len() - 1].to_owned());
            tokens = tokens.from(1);
        }
        let step = if tokens.size() > 1 && tokens.get(1) == "->" {
            let grammar = "[order:] <identifier> -> <identifier> [description] [technology]";
            if tokens.has(5) {
                return fail(format!("Too many tokens, expected: {grammar}"));
            }
            if !tokens.has(2) {
                return fail(format!("Expected: {grammar}"));
            }
            let end = |this: &Self, id: &str, which: &str| -> R<ElementRef> {
                let Some(element) = this.element(id) else {
                    return fail(format!("The {which} element \"{id}\" does not exist"));
                };
                if !this.model.element(element).is_static() {
                    return fail(format!(
                        "The {which} element \"{id}\" should be a static structure or custom element"
                    ));
                }
                Ok(element)
            };
            let source = end(self, &tokens.get(0), "source")?;
            let destination = end(self, &tokens.get(2), "destination")?;
            let description = if tokens.has(3) {
                tokens.get(3)
            } else {
                String::new()
            };
            let technology = if tokens.has(4) {
                tokens.get(4)
            } else {
                String::new()
            };
            let (model, view) = self.model_and_view(v);
            view.add_step(model, source, &description, &technology, destination)?
        } else {
            let relationship = self.relationship(&tokens.get(0));
            if tokens.has(2) {
                return fail("Too many tokens, expected: [order:] <identifier> [description]");
            }
            let Some(relationship) = relationship else {
                return fail(format!(
                    "The relationship \"{}\" does not exist",
                    tokens.get(0)
                ));
            };
            let description = if tokens.has(1) {
                tokens.get(1)
            } else {
                String::new()
            };
            let (model, view) = self.model_and_view(v);
            view.add_relationship_step(model, relationship, &description)?
        };
        if let Some(order) = order.filter(|o| !o.is_empty()) {
            self.model_view(v).steps[step].order = Some(order);
        }
        Ok(step)
    }

    pub(super) fn image_content(
        &mut self,
        v: usize,
        scheme: Option<ColorScheme>,
        t: &Tokens,
        lower: &str,
        path: &str,
    ) -> R<()> {
        let property = |this: &Self, name: &str| -> Option<String> {
            let own = match &this.views[v] {
                AnyView::Image(i) => i
                    .properties
                    .iter()
                    .find(|(n, _)| n == name)
                    .map(|(_, x)| x.clone()),
                _ => None,
            };
            own.or_else(|| {
                this.view_properties
                    .iter()
                    .find(|(n, _)| n == name)
                    .map(|(_, x)| x.clone())
            })
        };
        let set = |this: &mut Self, content: String, content_type: &str| {
            if let AnyView::Image(view) = &mut this.views[v] {
                match scheme {
                    Some(ColorScheme::Light) => view.content_light = Some(content),
                    Some(ColorScheme::Dark) => view.content_dark = Some(content),
                    None => view.content = Some(content),
                }
                view.content_type = Some(content_type.to_owned());
            }
        };
        let set_title = |this: &mut Self, title: String, only_if_empty: bool| {
            if let AnyView::Image(view) = &mut this.views[v]
                && (!only_if_empty || view.title.is_empty())
            {
                view.title = title;
            }
        };
        let grammar = match lower {
            "plantuml" => "plantuml <source|file|url|viewKey>",
            "mermaid" => "mermaid <source|file|url|viewKey>",
            "kroki" => "kroki <format> <source|file|url>",
            _ => "image <file|url>",
        };
        let source_index = if lower == "kroki" { 2 } else { 1 };
        if t.has(source_index + 1) {
            return fail(format!("Too many tokens, expected: {grammar}"));
        }
        if !t.has(source_index) {
            return fail(format!("Expected: {grammar}"));
        }
        let source = t.get(source_index);
        if lower == "image" {
            if is_web(&source) || source.starts_with("data:image/") {
                let content_type = if source.to_lowercase().ends_with(".svg") {
                    "image/svg+xml"
                } else {
                    "image/png"
                };
                set(self, source, content_type);
                return Ok(());
            }
            let target = resolve(path, &source);
            let Some(base64) = self.base64(&target) else {
                return fail(format!("The file at {target} does not exist"));
            };
            let content_type = image_type(&target);
            set(
                self,
                format!("data:{content_type};base64,{base64}"),
                content_type,
            );
            let name = target.rsplit('/').next().unwrap_or(&target).to_owned();
            set_title(self, name, true);
            return Ok(());
        }
        let mut text = source.clone();
        if !source.contains('\n') {
            if is_web(&source) {
                return fail(format!("Access to {source} is not permitted"));
            }
            let target = resolve(path, &source);
            if !self.files.contains_key(&target) {
                if self.views.iter().any(|view| view.key() == source) {
                    return fail(format!(
                        "Exporting the view \"{source}\" as {lower} isn't supported"
                    ));
                }
                return fail(format!("The file at {target} does not exist"));
            }
            text = self.text(&target)?;
            let name = target.rsplit('/').next().unwrap_or(&target).to_owned();
            set_title(self, name, false);
        }
        let Some(server) = property(self, &format!("{lower}.url")).filter(|s| !s.is_empty()) else {
            let tool = match lower {
                "plantuml" => "PlantUML",
                "mermaid" => "Mermaid",
                _ => "Kroki",
            };
            return fail(format!(
                "Please define a view/viewset property named {lower}.url to specify your {tool} server"
            ));
        };
        let bytes = text.as_bytes();
        let deflated = deflate_raw_stored(bytes);
        let url_base64 = |data: &[u8]| to_base64(data).replace('+', "-").replace('/', "_");
        let format_of = |this: &Self, default: &str| {
            property(this, &format!("{lower}.format"))
                .filter(|f| !f.is_empty())
                .unwrap_or_else(|| default.to_owned())
        };
        let image_type_of = |format: &str| {
            if format == "png" {
                "image/png"
            } else {
                "image/svg+xml"
            }
        };
        match lower {
            "plantuml" => {
                let format = format_of(self, "svg");
                set(
                    self,
                    format!("{server}/{format}/{}", plant_uml_base64(&deflated)),
                    image_type_of(&format),
                );
                for line in text.split('\n') {
                    if let Some(title) = line.strip_prefix("title ") {
                        set_title(self, title.to_owned(), false);
                    }
                }
            }
            "mermaid" => {
                let format = format_of(self, "svg");
                let code = text.replace('\n', "\\n").replace('"', "\\\"");
                let json =
                    format!("{{ \"code\":\"{code}\", \"mermaid\":{{\"theme\":\"default\"}}}}");
                let json_bytes = json.as_bytes();
                let encoded = format!(
                    "pako:{}",
                    url_base64(&zlib(&deflate_raw_stored(json_bytes), json_bytes))
                );
                let content = if format == "png" {
                    format!("{server}/img/{encoded}?type=png")
                } else {
                    format!("{server}/svg/{encoded}")
                };
                set(self, content, image_type_of(&format));
            }
            _ => {
                let format = format_of(self, "png");
                set(
                    self,
                    format!(
                        "{server}/{}/{format}/{}",
                        t.get(1),
                        url_base64(&zlib(&deflated, bytes))
                    ),
                    image_type_of(&format),
                );
            }
        }
        Ok(())
    }
}
