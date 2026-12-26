//! Writing a workspace's views as Structurizr DSL.

use super::{
    ElementType, HashSet, Map, Plan, VIEW_LISTS, Value, ViewKind, Writer, auto_layout, list,
    object, own_properties, quote, text, trimmed,
};

impl Writer<'_> {
    pub(super) fn views(&mut self) {
        let views = self
            .plan
            .workspace
            .get("views")
            .cloned()
            .unwrap_or(Value::Null);
        self.gap();
        self.open("views");
        enum Entry {
            Model(ViewKind, Map<String, Value>),
            Filtered(Map<String, Value>),
        }
        let mut all: Vec<(f64, Entry)> = Vec::new();
        let order_of = |v: &Map<String, Value>| {
            v.get("order")
                .and_then(Value::as_f64)
                .unwrap_or(f64::INFINITY)
        };
        for (kind, name) in VIEW_LISTS {
            for view in list(&views, name) {
                let view = object(view);
                all.push((order_of(&view), Entry::Model(kind, view)));
            }
        }
        for view in list(&views, "filteredViews") {
            let view = object(view);
            all.push((order_of(&view), Entry::Filtered(view)));
        }
        // Structurizr only reads an image view's picture from a file, or a server it's been
        // told it may fetch from, so image views are left to the workspace's JSON.
        if !list(&views, "imageViews").is_empty() {
            self.plan
                .warn("Image views aren’t written to the DSL; the workspace’s JSON keeps them.");
        }
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, entry) in all {
            match entry {
                Entry::Model(kind, view) => self.model_view(kind, &view),
                Entry::Filtered(view) => {
                    let base = self.plan.view_key(text(&view, "baseViewKey"));
                    let key = self.plan.view_key(text(&view, "key"));
                    let tags: Vec<String> = view
                        .get("tags")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect();
                    let head = format!(
                        "filtered {base} {} {} {key}{}",
                        text(&view, "mode").to_lowercase(),
                        quote(&tags.join(",")),
                        trimmed(&[text(&view, "description").to_owned()])
                    );
                    if self.has_view_body(&view, true) {
                        self.open(&head);
                        self.view_body(&view, true);
                        self.close();
                    } else {
                        self.line(&head);
                    }
                }
            }
        }
        self.styles();
        let configuration = views.get("configuration").cloned().unwrap_or(Value::Null);
        let themes: Vec<String> = list(&configuration, "themes")
            .iter()
            .filter_map(Value::as_str)
            .map(quote)
            .collect();
        if !themes.is_empty() {
            self.line(&format!("themes {}", themes.join(" ")));
        }
        self.terminology();
        self.properties(configuration.get("properties"));
        self.close();
    }

    pub(super) fn has_view_body(&self, view: &Map<String, Value>, with_title: bool) -> bool {
        (with_title && !text(view, "title").is_empty())
            || self.is_default(view)
            || own_properties(view.get("properties"))
    }

    pub(super) fn is_default(&self, view: &Map<String, Value>) -> bool {
        self.plan
            .workspace
            .get("views")
            .and_then(|v| v.get("configuration"))
            .and_then(|c| c.get("defaultView"))
            .and_then(Value::as_str)
            == Some(text(view, "key"))
    }

    /// A view's title, default, and properties.
    pub(super) fn view_body(&mut self, view: &Map<String, Value>, with_title: bool) {
        if with_title && !text(view, "title").is_empty() {
            self.line(&format!("title {}", quote(text(view, "title"))));
        }
        if self.is_default(view) {
            self.line("default");
        }
        if own_properties(view.get("properties")) {
            self.properties(view.get("properties"));
        }
    }

    pub(super) fn model_view(&mut self, kind: ViewKind, view: &Map<String, Value>) {
        let key = self.plan.view_key(text(view, "key"));
        let scope_of = |plan: &Plan, field: &str| -> String {
            view.get(field)
                .and_then(Value::as_str)
                .and_then(|id| plan.item(id))
                .map_or_else(|| "*".to_owned(), |i| i.ident.clone())
        };
        let description = trimmed(&[text(view, "description").to_owned()]);
        let head = match kind {
            ViewKind::SystemLandscape => format!("systemLandscape {key}{description}"),
            ViewKind::SystemContext => format!(
                "systemContext {} {key}{description}",
                scope_of(self.plan, "softwareSystemId")
            ),
            ViewKind::Container => format!(
                "container {} {key}{description}",
                scope_of(self.plan, "softwareSystemId")
            ),
            ViewKind::Component => format!(
                "component {} {key}{description}",
                scope_of(self.plan, "containerId")
            ),
            ViewKind::Dynamic => format!(
                "dynamic {} {key}{description}",
                scope_of(self.plan, "elementId")
            ),
            ViewKind::Deployment => format!(
                "deployment {} {} {key}{description}",
                scope_of(self.plan, "softwareSystemId"),
                quote(
                    view.get("environment")
                        .and_then(Value::as_str)
                        .unwrap_or("Default")
                )
            ),
            ViewKind::Custom => format!("custom {key} {}{description}", quote(text(view, "title"))),
        };
        self.open(&head);
        self.view_body(view, kind != ViewKind::Custom);
        if kind == ViewKind::Dynamic {
            self.steps(view);
        } else {
            self.contents(kind, view);
        }
        for line in self
            .fixes
            .views
            .get(text(view, "key"))
            .cloned()
            .unwrap_or_default()
        {
            self.line(&line);
        }
        if let Some(layout) = view.get("automaticLayout").and_then(Value::as_object) {
            self.line(&auto_layout(layout));
        }
        if kind != ViewKind::Dynamic {
            self.animation(kind, view);
        }
        self.close();
    }

    pub(super) fn contents(&mut self, kind: ViewKind, view: &Map<String, Value>) {
        let items: Vec<usize> = view
            .get("elements")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|e| self.plan.item_at.get(text(&object(e), "id")).copied())
            .collect();
        let included: Vec<usize> = if kind == ViewKind::Deployment {
            // An instance or infrastructure node brings the deployment nodes it's on. A node is
            // only included itself when nothing in the view is on it, as including it includes
            // all that is.
            let in_view: HashSet<&str> = items
                .iter()
                .map(|&i| self.plan.items[i].id.as_str())
                .collect();
            items
                .iter()
                .copied()
                .filter(|&i| {
                    let item = &self.plan.items[i];
                    item.kind != ElementType::DeploymentNode
                        || !item
                            .children
                            .iter()
                            .any(|&c| in_view.contains(self.plan.items[c].id.as_str()))
                })
                .collect()
        } else {
            items
        };
        for chunk in included.chunks(8) {
            let idents: Vec<String> = chunk
                .iter()
                .map(|&i| self.plan.items[i].ident.clone())
                .collect();
            self.line(&format!("include {}", idents.join(" ")));
        }
    }

    pub(super) fn animation(&mut self, kind: ViewKind, view: &Map<String, Value>) {
        let steps: Vec<Vec<String>> = view
            .get("animations")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|step| {
                step.get("elements")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .filter_map(|id| self.plan.item(id))
                    .filter(|item| match kind {
                        ViewKind::Deployment => {
                            item.kind == ElementType::InfrastructureNode || item.kind.is_instance()
                        }
                        ViewKind::Custom => item.kind == ElementType::CustomElement,
                        _ => {
                            item.kind != ElementType::CustomElement && !self.is_deployment(&item.id)
                        }
                    })
                    .map(|item| item.ident.clone())
                    .collect::<Vec<_>>()
            })
            .filter(|step| !step.is_empty())
            .collect();
        if steps.is_empty() {
            return;
        }
        self.open("animation");
        for step in steps {
            self.line(&step.join(" "));
        }
        self.close();
    }

    pub(super) fn steps(&mut self, view: &Map<String, Value>) {
        for step in view
            .get("relationships")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
        {
            let step = object(&step);
            let Some(r) = self
                .plan
                .relationships
                .iter()
                .find(|x| text(x, "id") == text(&step, "id"))
                .cloned()
            else {
                continue;
            };
            let order = if text(&step, "order").is_empty() {
                String::new()
            } else {
                format!("{}: ", text(&step, "order"))
            };
            let description = text(&step, "description").to_owned();
            let written = if step.get("response") == Some(&Value::Bool(true)) {
                let source = self
                    .plan
                    .item(text(&r, "destinationId"))
                    .map(|i| i.ident.clone())
                    .unwrap_or_default();
                let destination = self
                    .plan
                    .item(text(&r, "sourceId"))
                    .map(|i| i.ident.clone())
                    .unwrap_or_default();
                format!(
                    "{order}{source} -> {destination}{}",
                    trimmed(&[description, text(&r, "technology").to_owned()])
                )
            } else {
                format!(
                    "{order}{}{}",
                    self.plan.relationship_ident(text(&r, "id")),
                    trimmed(&[description])
                )
            };
            // Structurizr can't read a step's block after its description, so its link and
            // properties are left out.
            if !text(&step, "url").is_empty() || own_properties(step.get("properties")) {
                self.plan
                    .warn("Links and properties on dynamic views’ steps aren’t written.");
            }
            self.line(&written);
        }
    }
}
