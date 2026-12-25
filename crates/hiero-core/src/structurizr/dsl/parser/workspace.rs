//! The workspace: extending another, constants, includes, and implied relationships.

use super::{
    Ctx, DSL_IDENTIFIER_PROPERTY, Detailed, DslFile, ElementRef, ElementType, Fail, HashMap,
    ImpliedRelationships, Model, Named, Parser, R, Tokens, fail, is_web, read_workspace_json,
    resolve, to_base64,
};

impl<'f> Parser<'f> {
    pub(super) fn workspace_line(&mut self, t: &Tokens, path: &str) -> R<()> {
        if self.parsed.contains(&"workspace") {
            return fail("Multiple workspaces are not permitted in a DSL definition");
        }
        if t.size() > 3 {
            return fail(
                "Too many tokens, expected: workspace [name] [description] or workspace extends <file|url>",
            );
        }
        if t.has(1) && t.get(1) == "extends" {
            if !t.has(2) {
                return fail("Expected: workspace extends <file|url>");
            }
            self.extend(&t.get(2), path)?;
        } else if t.has(1) {
            self.workspace.name = t.get(1);
            if t.has(2) {
                self.workspace.description = t.get(2);
            }
        }
        self.model.implied_relationships = ImpliedRelationships::UnlessAnyExists;
        self.parsed.push("workspace");
        self.have_workspace = true;
        self.stack.push(Ctx::Workspace);
        Ok(())
    }

    /// Starts from the workspace `source` names: a DSL file or a JSON one, from `files`.
    pub(super) fn extend(&mut self, source: &str, path: &str) -> R<()> {
        if is_web(source) {
            return fail(format!("Access to {source} is not permitted"));
        }
        let file = self.file(source, path)?;
        if source.to_lowercase().ends_with(".json") {
            self.extend_json(&file)?;
        } else {
            let mut base = Parser::new(self.files, &self.main_path);
            base.parse(&file, &resolve(path, source), false)?;
            self.copy_from(base);
        }
        self.extending = self.model.element_count() > 0;
        Ok(())
    }

    pub(super) fn copy_from(&mut self, base: Parser<'f>) {
        self.model = base.model;
        self.workspace = base.workspace;
        self.views = base.views;
        self.view_properties = base.view_properties;
        self.element_styles = base.element_styles;
        self.relationship_styles = base.relationship_styles;
        self.themes = base.themes;
        self.terminology = base.terminology;
        self.metadata_symbols = base.metadata_symbols;
        self.default_view = base.default_view;
        self.hierarchical = base.hierarchical;
        for (lower, key, value) in base.named {
            self.named_set(lower, key, value);
        }
        self.groups = base.groups;
        self.environments = base.environments;
        self.deployment_groups = base.deployment_groups;
        self.archetypes = base.archetypes;
        self.constants = base.constants;
        self.warnings.extend(base.warnings);
    }

    /// Starts from a workspace's JSON: its model, registered by the identifiers it kept.
    pub(super) fn extend_json(&mut self, text: &str) -> R<()> {
        let workspace = read_workspace_json(text)
            .map_err(|e| Fail::Message(e.0))?
            .workspace;
        let mut by_id: HashMap<String, ElementRef> = HashMap::new();
        let mut add = |model: &mut Model,
                       element: &crate::structurizr::workspace::Element,
                       element_type: ElementType,
                       parent: Option<ElementRef>,
                       group: Option<&String>,
                       technology: Option<&String>|
         -> ElementRef {
            let mut e =
                Model::element_with_id(&element.item.id, element_type, &element.name, parent);
            e.description = element.description.clone().unwrap_or_default();
            e.technology = technology.cloned().unwrap_or_default();
            e.group = group.cloned().unwrap_or_default();
            e.url = element.item.url.clone().unwrap_or_default();
            let built_in: Vec<String> = e.tags();
            let tags = element.item.tags.clone().unwrap_or_default();
            e.add_tags(
                tags.split(',')
                    .filter(|tag| !tag.is_empty() && !built_in.iter().any(|b| b == tag)),
            );
            for (k, v) in element.item.properties.iter().flatten() {
                e.details.set_property(k, v);
            }
            let at = model.push(e);
            model.found(&element.item.id);
            by_id.insert(element.item.id.clone(), at);
            at
        };
        let empty = crate::structurizr::workspace::Model::default();
        let json_model = workspace.model.as_ref().unwrap_or(&empty);
        for p in json_model.people.iter().flatten() {
            add(
                &mut self.model,
                &p.element,
                ElementType::Person,
                None,
                p.group.as_ref(),
                None,
            );
        }
        for c in json_model.custom_elements.iter().flatten() {
            let at = add(
                &mut self.model,
                &c.element,
                ElementType::CustomElement,
                None,
                c.group.as_ref(),
                None,
            );
            self.model.element_mut(at).metadata = c.metadata.clone().unwrap_or_default();
        }
        for s in json_model.software_systems.iter().flatten() {
            let system = add(
                &mut self.model,
                &s.element,
                ElementType::SoftwareSystem,
                None,
                s.group.as_ref(),
                None,
            );
            for c in s.containers.iter().flatten() {
                let container = add(
                    &mut self.model,
                    &c.element,
                    ElementType::Container,
                    Some(system),
                    c.group.as_ref(),
                    c.technology.as_ref(),
                );
                for component in c.components.iter().flatten() {
                    add(
                        &mut self.model,
                        &component.element,
                        ElementType::Component,
                        Some(container),
                        component.group.as_ref(),
                        component.technology.as_ref(),
                    );
                }
            }
        }
        let mut all: Vec<&crate::structurizr::workspace::Element> = Vec::new();
        all.extend(json_model.people.iter().flatten().map(|p| &p.element));
        all.extend(
            json_model
                .custom_elements
                .iter()
                .flatten()
                .map(|c| &c.element),
        );
        for s in json_model.software_systems.iter().flatten() {
            all.push(&s.element);
            all.extend(s.containers.iter().flatten().map(|c| &c.element));
            for c in s.containers.iter().flatten() {
                all.extend(c.components.iter().flatten().map(|x| &x.element));
            }
        }
        for json in all {
            for r in json.relationships.iter().flatten() {
                let (Some(&source), Some(&destination)) =
                    (by_id.get(&r.source_id), by_id.get(&r.destination_id))
                else {
                    continue;
                };
                let mut relationship = super::super::model::Relationship {
                    id: r.item.id.clone(),
                    source,
                    destination,
                    description: r.description.clone().unwrap_or_default(),
                    technology: r.technology.clone().unwrap_or_default(),
                    details: Detailed::default(),
                    own_tags: Vec::new(),
                    url: String::new(),
                    linked_relationship_id: r.linked_relationship_id.clone(),
                };
                let tags = r.item.tags.clone().unwrap_or_default();
                relationship.add_tags(
                    tags.split(',')
                        .filter(|tag| !tag.is_empty() && *tag != "Relationship"),
                );
                for (k, v) in r.item.properties.iter().flatten() {
                    relationship.details.set_property(k, v);
                }
                self.model.push_relationship(relationship);
                self.model.found(&r.item.id);
            }
        }
        if let Some(name) = workspace.name.filter(|n| !n.is_empty()) {
            self.workspace.name = name;
        }
        if let Some(description) = workspace.description.filter(|d| !d.is_empty()) {
            self.workspace.description = description;
        }
        for e in 0..self.model.element_count() {
            if let Some(identifier) = self
                .model
                .element(e)
                .details
                .property(DSL_IDENTIFIER_PROPERTY)
            {
                let identifier = identifier.to_owned();
                self.named_set(identifier.to_lowercase(), identifier, Named::Element(e));
            }
        }
        for r in self.model.relationships.clone() {
            if let Some(identifier) = self
                .model
                .relationship(r)
                .details
                .property(DSL_IDENTIFIER_PROPERTY)
            {
                let identifier = identifier.to_owned();
                self.named_set(
                    identifier.to_lowercase(),
                    identifier,
                    Named::Relationship(r),
                );
            }
        }
        Ok(())
    }

    pub(super) fn implied_relationships(&mut self, t: &Tokens) -> R<()> {
        let option = t.one("!impliedRelationships <true|false|fqcn>")?;
        self.model.implied_relationships = match option.to_lowercase().as_str() {
            "false" | "com.structurizr.model.defaultimpliedrelationshipsstrategy" => {
                ImpliedRelationships::None
            }
            "true"
            | "com.structurizr.model.createimpliedrelationshipsunlessanyrelationshipexistsstrategy" => {
                ImpliedRelationships::UnlessAnyExists
            }
            "com.structurizr.model.createimpliedrelationshipsunlesssamerelationshipexistsstrategy" => {
                ImpliedRelationships::UnlessSameExists
            }
            _ => {
                return fail(format!(
                    "The implied relationships strategy {option} is not available"
                ));
            }
        };
        Ok(())
    }

    pub(super) fn constant(&mut self, t: &Tokens, constant: bool) -> R<()> {
        let keyword = if constant { "!const" } else { "!var" };
        if t.size() > 3 {
            return fail(format!(
                "Too many tokens, expected: {keyword} <name> <value>"
            ));
        }
        if !t.has(2) {
            return fail(format!("Expected: {keyword} <name> <value>"));
        }
        let name = t.get(1);
        if name.is_empty()
            || !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        {
            return fail(
                "Constant/variable names must only contain the following characters: a-zA-Z0-9-_.",
            );
        }
        let existing = self.constants.get(&name);
        if constant && existing.is_some() {
            return fail(format!("A constant/variable \"{name}\" already exists"));
        }
        if !constant && existing.is_some_and(|(_, c)| *c) {
            return fail(format!("A constant \"{name}\" already exists"));
        }
        self.constants.insert(name, (t.get(2), constant));
        Ok(())
    }

    pub(super) fn include(&mut self, t: &Tokens, line: &str, path: &str) -> R<()> {
        if t.size() > 2 {
            return fail("Too many tokens, expected: !include <file|directory|url>");
        }
        let source = t.one("!include <file|directory|url>")?;
        if is_web(&source) {
            return fail(format!("Access to {source} is not permitted"));
        }
        let target = resolve(path, &source);
        let paths: Vec<String> = self
            .files
            .keys()
            .filter(|p| **p == target || p.starts_with(&format!("{target}/")))
            .filter(|p| !p.split('/').any(|part| part.starts_with('.')))
            .cloned()
            .collect();
        if paths.is_empty() {
            return fail(format!("{target} could not be found"));
        }
        let keyword = t.get(0);
        let indent = line.find(&keyword).map_or("", |i| &line[..i]).to_owned();
        for p in paths {
            let text = self.text(&p)?;
            let padded = text
                .split('\n')
                .map(|l| {
                    let l = l.strip_suffix('\r').unwrap_or(l);
                    format!("{indent}{}", l.strip_prefix('\u{feff}').unwrap_or(l))
                })
                .collect::<Vec<_>>()
                .join("\n");
            self.parse(&padded, &p, true)?;
        }
        Ok(())
    }

    pub(super) fn file(&self, source: &str, path: &str) -> R<String> {
        self.text(&resolve(path, source))
    }

    pub(super) fn text(&self, path: &str) -> R<String> {
        match self.files.get(path) {
            None => fail(format!("{path} could not be found")),
            Some(DslFile::Base64(_)) => fail(format!("{path} is not a text file")),
            Some(DslFile::Text(text)) => Ok(text.clone()),
        }
    }

    /// A file's bytes as Base64: an image's, or a text file's in UTF-8.
    pub(super) fn base64(&self, path: &str) -> Option<String> {
        match self.files.get(path)? {
            DslFile::Base64(b) => Some(b.clone()),
            DslFile::Text(t) => Some(to_base64(t.as_bytes())),
        }
    }
}
