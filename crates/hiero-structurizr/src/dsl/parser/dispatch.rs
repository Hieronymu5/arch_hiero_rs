//! The main dispatch: what each line means in its context, in the Java parser's order.

use super::{AnyView, Ctx, ElementType, Holder, Model, ModelViewBuilder, Parser, R, Tokens, fail};

mod model;
mod views;

/// Where a line is, as each stage asks of it.
#[derive(Clone, Copy)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each is a question the stages ask"
)]
struct At<'a> {
    kind: Option<&'a Ctx>,
    in_element: bool,
    in_model_item: bool,
    is_model: bool,
    is_environment: bool,
    is_group_context: bool,
    element_type: Option<ElementType>,
    /// The element or relationship whose block it's in.
    model_item_holder: Option<&'a Holder>,
}

/// A stage's answer once it has read the line.
const fn done((): ()) -> bool {
    true
}

impl Parser<'_> {
    /// Reads a line by the first stage it means something to. Their order matters, as do the
    /// checks' in each: a keyword can mean something else further on.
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
        let holder = match kind {
            Some(Ctx::Element { element, .. }) => Some(Holder::Element(*element)),
            Some(Ctx::Relationship(r)) => Some(Holder::Relationship(*r)),
            _ => None,
        };
        let at = At {
            kind,
            in_element,
            in_model_item: in_element || matches!(kind, Some(Ctx::Relationship(_))),
            is_model: matches!(kind, Some(Ctx::Model { .. })),
            is_environment: matches!(kind, Some(Ctx::Environment { .. })),
            is_group_context: kind.is_some_and(|c| c.has_group_field() && c.group().is_some()),
            element_type: match kind {
                Some(Ctx::Element { element, .. }) => {
                    Some(self.model.element(*element).element_type)
                }
                _ => None,
            },
            model_item_holder: holder.as_ref(),
        };
        let read = self.relationship_lines(&at, t, identifier)?
            || self.finding(&at, t, lower, identifier)?
            || self.element_lines(&at, t, lower, identifier)?
            || self.item_details(&at, t, lower)?
            || self.workspace_lines(&at, t, lower, identifier, path)?
            || self.style_lines(&at, t, lower, path)?
            || self.deployment_lines(&at, t, lower, identifier)?
            || self.view_lines(&at, t, lower, path)?
            || self.configuration_lines(&at, t, lower)?
            || self.directives(&at, t, lower)?;
        if read {
            return Ok(());
        }
        if self.stack.is_empty() && !self.have_workspace {
            return fail("Unexpected tokens (expected: workspace)");
        }
        fail("Unexpected tokens")
    }

    /// The workspace, its model, and archetypes.
    fn workspace_lines(
        &mut self,
        at: &At<'_>,
        t: &Tokens,
        lower: &str,
        identifier: Option<&str>,
        path: &str,
    ) -> R<bool> {
        let &At { kind, is_model, .. } = at;
        if lower == "workspace" && self.stack.is_empty() {
            return self
                .workspace_line(&t.without_context_start(), path)
                .map(done);
        }
        if lower == "!impliedrelationships" || lower == "impliedrelationships" {
            return self.implied_relationships(t).map(done);
        }
        if lower == "name" && matches!(kind, Some(Ctx::Workspace)) {
            self.workspace.name = t.one("name <name>")?;
            return Ok(true);
        }
        if lower == "description" && matches!(kind, Some(Ctx::Workspace)) {
            self.workspace.description = t.one("description <description>")?;
            return Ok(true);
        }
        if lower == "model" && matches!(kind, Some(Ctx::Workspace)) {
            if self.parsed.contains(&"model") {
                return fail("Multiple models are not permitted in a DSL definition");
            }
            self.parsed.push("model");
            self.stack.push(Ctx::Model { group: None });
            return Ok(true);
        }
        if lower == "archetypes" && is_model {
            self.stack.push(Ctx::Archetypes);
            return Ok(true);
        }
        if matches!(kind, Some(Ctx::Archetypes)) {
            return self.define_archetype(t, lower, identifier).map(done);
        }
        if let Some(Ctx::Archetype(k, n)) = kind {
            return self.archetype_field(k, n, t, lower).map(done);
        }
        Ok(false)
    }

    /// The workspace's configuration, and its documentation, which isn't read.
    fn configuration_lines(&mut self, at: &At<'_>, t: &Tokens, lower: &str) -> R<bool> {
        let &At {
            kind,
            in_element,
            element_type,
            ..
        } = at;
        if lower == "configuration" && matches!(kind, Some(Ctx::Workspace)) {
            self.stack.push(Ctx::Configuration);
            return Ok(true);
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
            return Ok(true);
        }
        if lower == "visibility" && matches!(kind, Some(Ctx::Configuration)) {
            let visibility = t.one("visibility <private|public>")?.to_lowercase();
            self.workspace.visibility = match visibility.as_str() {
                "private" => Some("Private"),
                "public" => Some("Public"),
                _ => return fail(format!("The visibility \"{visibility}\" is not valid")),
            };
            return Ok(true);
        }
        if lower == "users" && matches!(kind, Some(Ctx::Configuration)) {
            self.stack.push(Ctx::Users);
            return Ok(true);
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
            return Ok(true);
        }
        Ok(false)
    }

    /// Constants and variables, and identifiers.
    fn directives(&mut self, at: &At<'_>, t: &Tokens, lower: &str) -> R<bool> {
        let &At { kind, .. } = at;
        if lower == "!constant" {
            return fail(
                "!constant was previously deprecated, and has now been removed - please use !const or !var instead",
            );
        }
        if lower == "!const" || lower == "!var" {
            return self.constant(t, lower == "!const").map(done);
        }
        if lower == "!identifiers" && matches!(kind, Some(Ctx::Workspace | Ctx::Model { .. })) {
            let mode = t.one("!identifiers <flat|hierarchical>")?.to_lowercase();
            if mode != "flat" && mode != "hierarchical" {
                return fail("Expected: !identifiers <flat|hierarchical>");
            }
            self.hierarchical = mode == "hierarchical";
            return Ok(true);
        }
        Ok(false)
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
