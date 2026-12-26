//! Lines of the views and their styles.

use super::super::{AnyView, ColorScheme, Ctx, Holder, Parser, R, Tokens, ViewKind, fail};
use super::{At, done};

impl Parser<'_> {
    /// The set of views, and its styles.
    pub(super) fn style_lines(
        &mut self,
        at: &At<'_>,
        t: &Tokens,
        lower: &str,
        path: &str,
    ) -> R<bool> {
        let &At { kind, .. } = at;
        if lower == "views" && matches!(kind, Some(Ctx::Workspace)) {
            if self.parsed.contains(&"views") {
                return fail("Multiple view sets are not permitted in a DSL definition");
            }
            self.parsed.push("views");
            self.stack.push(Ctx::Views);
            return Ok(true);
        }
        if lower == "styles" && matches!(kind, Some(Ctx::Views)) {
            self.stack.push(Ctx::Styles(None));
            return Ok(true);
        }
        if matches!(lower, "light" | "dark") && matches!(kind, Some(Ctx::Styles(_))) {
            self.stack.push(Ctx::Styles(Some(if lower == "light" {
                ColorScheme::Light
            } else {
                ColorScheme::Dark
            })));
            return Ok(true);
        }
        if lower == "element"
            && let Some(Ctx::Styles(scheme)) = kind
        {
            let index = self.element_style(t, *scheme)?;
            self.stack.push(Ctx::ElementStyle(index));
            return Ok(true);
        }
        if let Some(Ctx::ElementStyle(index)) = kind {
            return self.element_style_field(*index, t, lower, path).map(done);
        }
        if lower == "relationship"
            && let Some(Ctx::Styles(scheme)) = kind
        {
            let index = self.relationship_style(t, *scheme)?;
            self.stack.push(Ctx::RelationshipStyle(index));
            return Ok(true);
        }
        if let Some(Ctx::RelationshipStyle(index)) = kind {
            return self.relationship_style_field(*index, t, lower).map(done);
        }
        Ok(false)
    }

    /// The views themselves.
    pub(super) fn view_lines(
        &mut self,
        at: &At<'_>,
        t: &Tokens,
        lower: &str,
        path: &str,
    ) -> R<bool> {
        let &At { kind, .. } = at;
        if matches!(kind, Some(Ctx::Views)) && self.view(t, lower)? {
            return Ok(true);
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
            return Ok(true);
        }
        if lower == "{"
            && let Some(Ctx::Parallel { view, .. }) = kind
        {
            self.model_view(*view).start_parallel_sequence();
            self.stack.push(Ctx::Parallel {
                view: *view,
                has_relationships: false,
            });
            return Ok(true);
        }
        if let Some(Ctx::View(v)) = kind
            && model_view(&self.views, *v) != Some(ViewKind::Dynamic)
            && self.view_content(*v, t, lower)?
        {
            return Ok(true);
        }
        if let Some(Ctx::Animation(v)) = kind {
            return self.animation_step(*v, t, 0).map(done);
        }
        if lower == "autolayout"
            && let Some(Ctx::View(v)) = kind
        {
            return self.auto_layout(*v, t).map(done);
        }
        let any_view = match kind {
            Some(Ctx::View(v) | Ctx::Filtered(v) | Ctx::Image(v, _)) => Some(*v),
            _ => None,
        };
        if lower == "default"
            && let Some(v) = any_view
        {
            self.default_view = Some(self.views[v].key().to_owned());
            return Ok(true);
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
            return Ok(true);
        }
        if let Some(Ctx::Image(v, scheme)) = kind {
            if matches!(lower, "plantuml" | "mermaid" | "kroki" | "image") {
                return self.image_content(*v, *scheme, t, lower, path).map(done);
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
                return Ok(true);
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
            return Ok(true);
        }
        if let Some(Ctx::Step(v, s)) = kind {
            if lower == "url" {
                let url = t.one("url <url>")?;
                self.model_view(*v).steps[*s].url = Some(url);
                return Ok(true);
            }
            if lower == "properties" {
                self.stack.push(Ctx::Properties(vec![Holder::Step(*v, *s)]));
                return Ok(true);
            }
        }
        if matches!(lower, "theme" | "themes") && matches!(kind, Some(Ctx::Views | Ctx::Styles(_)))
        {
            return self.theme(t, lower, path).map(done);
        }
        if lower == "terminology" && matches!(kind, Some(Ctx::Views)) {
            self.stack.push(Ctx::Terminology);
            return Ok(true);
        }
        if matches!(kind, Some(Ctx::Terminology)) {
            return self.terminology_line(t, lower).map(done);
        }
        Ok(false)
    }
}
