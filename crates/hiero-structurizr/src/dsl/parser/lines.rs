//! Reading lines: substituting constants, splitting them into tokens, and entering and leaving contexts.

use super::{
    AnyView, Ctx, DslError, ElementRef, Fail, HashMap, Parser, Perspective, R, Tokens, dsl_lines,
    fail, is_comment, substitute, tokenize, unescape,
};

impl Parser<'_> {
    pub(super) fn parse(
        &mut self,
        source: &str,
        path: &str,
        fragment: bool,
    ) -> Result<(), DslError> {
        // Each file's text blocks are its own, substituted only in its own lines.
        let mut text_blocks = HashMap::new();
        let lines = dsl_lines(source, &mut text_blocks);
        for line in lines {
            let text = line.text.strip_prefix('\u{feff}').unwrap_or(&line.text);
            match self.parse_line(text, path, &text_blocks) {
                Ok(()) => {}
                Err(Fail::Dsl(e)) => return Err(e),
                Err(Fail::Message(m) | Fail::NotPermitted(m)) => {
                    return Err(DslError {
                        problem: m,
                        line: Some(line.line),
                        path: (path != self.main_path).then(|| path.to_owned()),
                    });
                }
            }
        }
        if !fragment && !self.stack.is_empty() {
            return Err(DslError {
                problem:
                    "Unexpected end of DSL content - are one or more closing curly braces missing?"
                        .into(),
                line: None,
                path: None,
            });
        }
        Ok(())
    }

    pub(super) fn substitute(&self, token: &str, text_blocks: &HashMap<String, String>) -> String {
        substitute(token, &mut |name| {
            if let Some(block) = text_blocks.get(name) {
                return Some(self.substitute(block, text_blocks));
            }
            self.constants.get(name).map(|(v, _)| v.clone())
        })
    }

    pub(super) fn parse_line(
        &mut self,
        line: &str,
        path: &str,
        text_blocks: &HashMap<String, String>,
    ) -> R<()> {
        if line.trim().is_empty() || is_comment(line) {
            return Ok(());
        }
        let raw: Vec<String> = tokenize(line)
            .iter()
            .map(|t| self.substitute(t, text_blocks))
            .collect();
        let mut tokens = raw;
        let mut identifier: Option<String> = None;
        if tokens.len() >= 3 && tokens[1] == "=" {
            let id = unescape(&tokens[0]);
            if id.starts_with('-') {
                return fail("Identifiers cannot start with a - character");
            }
            let mut chars = id.chars();
            let first_ok = chars
                .next()
                .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
            if !first_ok || !chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
                return fail("Identifiers can only contain the following characters: a-zA-Z0-9_-");
            }
            identifier = Some(id);
            tokens = tokens[2..].to_vec();
        }
        let t = Tokens(tokens);
        let first = t.get(0);
        let lower = first.to_lowercase();
        let trimmed = line.trim();

        if trimmed.starts_with("/*") && trimmed.ends_with("*/") {
            return Ok(());
        }
        if first.starts_with("/*") {
            self.stack.push(Ctx::Comment);
            return Ok(());
        }
        if matches!(self.stack.last(), Some(Ctx::Comment)) {
            if trimmed.ends_with("*/") {
                self.stack.pop();
            }
            return Ok(());
        }
        if first == "}" {
            return self.end_context();
        }
        if matches!(self.stack.last(), Some(Ctx::Skipped)) {
            return Ok(());
        }
        if lower == "!include" {
            return self.include(&t, line, path);
        }
        if matches!(lower.as_str(), "!plugin" | "!script" | "!components") {
            return fail(format!("{first} runs code, which isn't supported"));
        }
        match self.stack.last().cloned() {
            Some(Ctx::Properties(holders)) => return self.property(&t, &holders),
            Some(Ctx::Users) => return self.user(&t),
            Some(Ctx::Perspectives(holders)) => {
                if lower == "perspective" && t.starts_context() && t.size() == 3 {
                    self.stack.push(Ctx::Perspective(
                        holders,
                        Perspective {
                            name: t.get(1),
                            ..Perspective::default()
                        },
                    ));
                    return Ok(());
                }
                return self.perspective_line(&t, &holders);
            }
            Some(Ctx::Perspective(..)) => return self.perspective_field(&t, &lower),
            _ => {}
        }
        self.dispatch(&t, &lower, identifier.as_deref(), path)
    }

    // Contexts.

    /// The element in context, when the context is an element's, for "this" and scoping.
    pub(super) fn context_element(context: Option<&Ctx>) -> Option<ElementRef> {
        match context {
            Some(Ctx::Element { element, .. }) => Some(*element),
            Some(Ctx::Elements { parent, .. }) => match parent.as_ref() {
                Ctx::Element { element, .. } => Some(*element),
                _ => None,
            },
            _ => None,
        }
    }

    pub(super) fn end_context(&mut self) -> R<()> {
        let Some(context) = self.stack.pop() else {
            return fail("Unexpected end of context");
        };
        match context {
            Ctx::Parallel {
                view,
                has_relationships,
            } => {
                if let AnyView::Model(v) = &mut self.views[view] {
                    v.end_parallel_sequence(!has_relationships);
                }
            }
            Ctx::Perspective(holders, perspective) => {
                for holder in &holders {
                    self.add_perspective(holder, perspective.clone())?;
                }
            }
            Ctx::Image(view, None) => {
                if let AnyView::Image(v) = &self.views[view]
                    && v.content.is_none()
                    && v.content_light.is_none()
                    && v.content_dark.is_none()
                {
                    return fail(format!("The image view \"{}\" has no content", v.key));
                }
            }
            _ => {}
        }
        Ok(())
    }
}
