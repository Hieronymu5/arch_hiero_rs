//! Reads a Structurizr DSL workspace into the workspace its JSON form holds, as Structurizr's
//! own Java parser does, `StructurizrDslParser`, whose rules it follows line by line, by way of
//! the prototype's `dsl-parser.ts`. Files it refers to, by `!include`, `workspace extends`, or an
//! image or icon, come from `files`, by their paths relative to the DSL's folder; nothing is
//! fetched from the web. Scripts, plugins, and the component finder, which run code, aren't
//! run: a workspace using them is refused. Documentation and decision records aren't read,
//! which `warnings` says.

use std::collections::{BTreeMap, HashMap};

use serde_json::{Map, Value, json};

use super::colors::color_named;
use super::model::{
    Detailed, ElementRef, ElementType, ImpliedRelationships, Model, RelationshipRef,
};
use super::text::{
    deflate_raw_stored, dsl_lines, is_comment, plant_uml_base64, substitute, to_base64, tokenize,
    unescape, zlib,
};
use super::views::{FilteredViewBuilder, ImageViewBuilder, ModelViewBuilder, ViewError, ViewKind};
use crate::structurizr::json::read_workspace_json;
use crate::structurizr::workspace::{
    ColorScheme, DSL_IDENTIFIER_PROPERTY, ElementStyle, IconPosition, LineStyle, Perspective,
    RelationshipStyle, Routing, Shape, Workspace,
};

/// A file a workspace refers to: text, or bytes as Base64, such as an image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DslFile {
    Text(String),
    Base64(String),
}

/// Why a DSL couldn't be read, and where: the line, and the file when it isn't the main one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DslError {
    pub problem: String,
    pub line: Option<usize>,
    pub path: Option<String>,
}

impl std::fmt::Display for DslError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.problem)?;
        if let Some(line) = self.line {
            write!(f, " at line {line}")?;
            if let Some(path) = &self.path {
                write!(f, " of {path}")?;
            }
        }
        Ok(())
    }
}

impl std::error::Error for DslError {}

/// A workspace read from DSL, with what was left out of it.
#[derive(Debug, Clone, PartialEq)]
pub struct DslParseResult {
    pub workspace: Workspace,
    /// What was left out, such as documentation, a sentence each.
    pub warnings: Vec<String>,
}

/// Reads `dsl`, the text of a `workspace.dsl` at `path` (by default "workspace.dsl"), with
/// the files it refers to, by their paths from the same folder.
pub fn parse_dsl(
    dsl: &str,
    path: Option<&str>,
    files: &BTreeMap<String, DslFile>,
) -> Result<DslParseResult, DslError> {
    let path = path.unwrap_or("workspace.dsl");
    let mut parser = Parser::new(files, path);
    parser.parse(dsl, path, false)?;
    let json = parser.to_json();
    let workspace: Workspace = serde_json::from_value(json).map_err(|e| DslError {
        problem: format!("The workspace couldn’t be made: {e}"),
        line: None,
        path: None,
    })?;
    let mut warnings: Vec<String> = Vec::new();
    for w in parser.warnings {
        if !warnings.contains(&w) {
            warnings.push(w);
        }
    }
    Ok(DslParseResult {
        workspace,
        warnings,
    })
}

// What the parser keeps track of.

/// Why a line couldn't be read: a message, an element a view can't hold, or an error from
/// another file, with its own line.
enum Fail {
    Message(String),
    NotPermitted(String),
    Dsl(DslError),
}

impl From<String> for Fail {
    fn from(message: String) -> Self {
        Self::Message(message)
    }
}

impl From<&str> for Fail {
    fn from(message: &str) -> Self {
        Self::Message(message.to_owned())
    }
}

impl From<ViewError> for Fail {
    fn from(error: ViewError) -> Self {
        match error {
            ViewError::NotPermitted(m) => Self::NotPermitted(m),
            ViewError::Model(m) => Self::Message(m),
        }
    }
}

impl From<DslError> for Fail {
    fn from(error: DslError) -> Self {
        Self::Dsl(error)
    }
}

type R<T> = Result<T, Fail>;

fn fail<T>(message: impl Into<String>) -> R<T> {
    Err(Fail::Message(message.into()))
}

/// Something a DSL can name: an element, relationship, group, environment, or deployment
/// group, each by its index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Named {
    Element(ElementRef),
    Relationship(RelationshipRef),
    Group(usize),
    Environment(usize),
    DeploymentGroup(usize),
}

#[derive(Debug, Clone)]
struct Group {
    name: String,
    parent: Option<ElementRef>,
    outer: Option<usize>,
    /// In the order added, each once.
    elements: Vec<ElementRef>,
}

#[derive(Debug, Clone)]
struct Archetype {
    name: String,
    #[allow(dead_code, reason = "kept as the prototype keeps it, for messages")]
    kind: &'static str,
    metadata: String,
    description: String,
    technology: String,
    tags: Vec<String>,
    details: Detailed,
}

impl Archetype {
    fn new(name: &str, kind: &'static str) -> Self {
        Self {
            name: name.to_owned(),
            kind,
            metadata: String::new(),
            description: String::new(),
            technology: String::new(),
            tags: Vec::new(),
            details: Detailed::default(),
        }
    }

    fn add_tags<'a>(&mut self, tags: impl IntoIterator<Item = &'a str>) {
        for tag in tags {
            let tag = tag.trim();
            if !self.tags.iter().any(|t| t == tag) {
                self.tags.push(tag.to_owned());
            }
        }
    }
}

/// What holds properties or perspectives a `properties` or `perspectives` block adds to.
#[derive(Debug, Clone, PartialEq)]
enum Holder {
    Element(ElementRef),
    Relationship(RelationshipRef),
    Model,
    Archetype(&'static str, String),
    Workspace,
    ViewSet,
    View(usize),
    ElementStyle(usize),
    RelationshipStyle(usize),
    Step(usize, usize),
}

#[derive(Debug, Clone)]
enum Ctx {
    Workspace,
    Model {
        group: Option<usize>,
    },
    Archetypes,
    Archetype(&'static str, String),
    Element {
        element: ElementRef,
        group: Option<usize>,
    },
    Environment {
        environment: usize,
        group: Option<usize>,
        removed: Option<RelationshipRef>,
    },
    Relationship(RelationshipRef),
    Elements {
        elements: Vec<ElementRef>,
        parent: Box<Ctx>,
    },
    Relationships {
        relationships: Vec<RelationshipRef>,
    },
    Properties(Vec<Holder>),
    Perspectives(Vec<Holder>),
    Perspective(Vec<Holder>, Perspective),
    Views,
    View(usize),
    Filtered(usize),
    Image(usize, Option<ColorScheme>),
    Animation(usize),
    Parallel {
        view: usize,
        has_relationships: bool,
    },
    Step(usize, usize),
    Styles(Option<ColorScheme>),
    ElementStyle(usize),
    RelationshipStyle(usize),
    Terminology,
    Configuration,
    Users,
    Comment,
    Skipped,
}

impl Ctx {
    fn group(&self) -> Option<usize> {
        match self {
            Self::Model { group }
            | Self::Element { group, .. }
            | Self::Environment { group, .. } => *group,
            _ => None,
        }
    }

    fn has_group_field(&self) -> bool {
        matches!(
            self,
            Self::Model { .. } | Self::Element { .. } | Self::Environment { .. }
        )
    }

    fn with_group(&self, group: usize) -> Self {
        let mut ctx = self.clone();
        match &mut ctx {
            Self::Model { group: g }
            | Self::Element { group: g, .. }
            | Self::Environment { group: g, .. } => {
                *g = Some(group);
            }
            _ => {}
        }
        ctx
    }
}

/// A view of any kind.
#[derive(Debug, Clone)]
enum AnyView {
    Model(ModelViewBuilder),
    Filtered(FilteredViewBuilder),
    Image(ImageViewBuilder),
}

impl AnyView {
    fn key(&self) -> &str {
        match self {
            Self::Model(v) => &v.key,
            Self::Filtered(v) => &v.key,
            Self::Image(v) => &v.key,
        }
    }

    fn order(&self) -> i64 {
        match self {
            Self::Model(v) => v.order,
            Self::Filtered(v) => v.order,
            Self::Image(v) => v.order,
        }
    }
}

/// The themes Structurizr has installed, which a workspace names rather than inlines.
const INSTALLED_THEMES: &[&str] = &[
    "amazon-web-services-2020.04",
    "amazon-web-services-2022.04",
    "amazon-web-services-2023.01",
    "amazon-web-services-2025.07",
    "google-cloud-platform-2025.09",
    "google-cloud-platform-v1.5",
    "kubernetes",
    "microsoft-azure-2019.09",
    "microsoft-azure-2020.07",
    "microsoft-azure-2021.01",
    "microsoft-azure-2023.01",
    "microsoft-azure-2024.07",
    "microsoft-azure-2025.11",
    "oracle-cloud-infrastructure-2020.04",
    "oracle-cloud-infrastructure-2021.04",
    "oracle-cloud-infrastructure-2023.04",
];

/// Element keywords, and the archetypes of each.
const ARCHETYPE_TYPES: [&str; 9] = [
    "group",
    "element",
    "person",
    "softwaresystem",
    "container",
    "component",
    "deploymentnode",
    "infrastructurenode",
    "->",
];

fn archetype_type(kind: &str) -> &'static str {
    ARCHETYPE_TYPES
        .iter()
        .find(|t| **t == kind)
        .copied()
        .unwrap_or("element")
}

#[derive(Debug, Clone)]
struct WorkspaceInfo {
    name: String,
    description: String,
    properties: Vec<(String, String)>,
    scope: Option<&'static str>,
    visibility: Option<&'static str>,
    users: Vec<(String, &'static str)>,
}

/// A line's tokens, as Structurizr's `Tokens`, each unescaped when it's read.
#[derive(Debug, Clone)]
struct Tokens(Vec<String>);

impl Tokens {
    fn get(&self, index: usize) -> String {
        self.0.get(index).map(|t| unescape(t)).unwrap_or_default()
    }

    fn size(&self) -> usize {
        self.0.len()
    }

    fn has(&self, index: usize) -> bool {
        self.0.len() > index
    }

    fn from(&self, index: usize) -> Self {
        Self(
            self.0
                .get(index..)
                .map(<[String]>::to_vec)
                .unwrap_or_default(),
        )
    }

    fn starts_context(&self) -> bool {
        self.0.last().is_some_and(|t| t == "{")
    }

    fn without_context_start(&self) -> Self {
        if self.starts_context() {
            Self(self.0[..self.0.len() - 1].to_vec())
        } else {
            self.clone()
        }
    }

    /// The one value after the keyword, as `<keyword> <value>`.
    fn one(&self, grammar: &str) -> R<String> {
        if self.has(2) {
            return fail(format!("Too many tokens, expected: {grammar}"));
        }
        if !self.has(1) {
            return fail(format!("Expected: {grammar}"));
        }
        Ok(self.get(1))
    }

    /// The value of a `<keyword> <value>` line that must have both.
    fn exactly(&self, size: usize, grammar: &str) -> R<String> {
        if self.has(size) {
            return fail(format!("Too many tokens, expected: {grammar}"));
        }
        if self.size() != size {
            return fail(format!("Expected: {grammar}"));
        }
        Ok(self.get(1))
    }
}

/// Something an expression selects: an element or a relationship.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Item {
    E(ElementRef),
    R(RelationshipRef),
}

/// `items` without repeats, each where it first is.
fn distinct(items: Vec<Item>) -> Vec<Item> {
    let mut out: Vec<Item> = Vec::with_capacity(items.len());
    for item in items {
        if !out.contains(&item) {
            out.push(item);
        }
    }
    out
}

struct Parser<'f> {
    warnings: Vec<String>,
    model: Model,
    workspace: WorkspaceInfo,
    views: Vec<AnyView>,
    view_properties: Vec<(String, String)>,
    element_styles: Vec<ElementStyle>,
    relationship_styles: Vec<RelationshipStyle>,
    themes: Vec<String>,
    terminology: Vec<(&'static str, String)>,
    metadata_symbols: Option<&'static str>,
    default_view: Option<String>,

    hierarchical: bool,
    /// Every name given, in the order first given, by its lower case: the name as given, and
    /// what it names.
    named: Vec<(String, String, Named)>,
    named_at: HashMap<String, usize>,
    groups: Vec<Group>,
    environments: Vec<String>,
    deployment_groups: Vec<(String, usize)>,
    archetypes: HashMap<&'static str, Vec<Archetype>>,
    constants: HashMap<String, (String, bool)>,
    stack: Vec<Ctx>,
    parsed: Vec<&'static str>,
    extending: bool,
    have_workspace: bool,

    files: &'f BTreeMap<String, DslFile>,
    main_path: String,
}

/// Whether `token` is an expression rather than an identifier.
fn is_expression(token: &str) -> bool {
    let t = token.to_lowercase();
    [
        "element==",
        "element!=",
        "element.type==",
        "element.tag==",
        "element.tag!=",
        "element.technology==",
        "element.technology!=",
        "element.group==",
        "element.parent==",
        "relationship.tag==",
        "relationship.tag!=",
        "relationship.source==",
        "relationship.destination==",
        "relationship==",
    ]
    .iter()
    .any(|p| t.starts_with(p))
        || is_properties_expression(&t, "element.properties[")
        || is_properties_expression(&t, "relationship.properties[")
        || t.contains("->")
}

/// Whether `lower` is `<prefix>...]==...`.
fn is_properties_expression(lower: &str, prefix: &str) -> bool {
    lower
        .strip_prefix(prefix)
        .is_some_and(|rest| rest.find("]==").is_some())
}

/// `relative`, a path from `from`'s folder, as a path from the root, without `.` or `..`.
fn resolve(from: &str, relative: &str) -> String {
    let mut parts: Vec<&str> = from.split('/').collect();
    parts.pop();
    for part in relative.split('/') {
        if part == ".." {
            parts.pop();
        } else if !part.is_empty() && part != "." {
            parts.push(part);
        }
    }
    parts.join("/")
}

fn image_type(path: &str) -> &'static str {
    match path
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_lowercase()
        .as_str()
    {
        "svg" => "image/svg+xml",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        _ => "image/png",
    }
}

fn is_web(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

fn color(value: &str) -> R<String> {
    if value.len() == 7
        && value.starts_with('#')
        && value[1..].chars().all(|c| c.is_ascii_hexdigit())
    {
        return Ok(value.to_lowercase());
    }
    color_named(value).map(str::to_owned).ok_or_else(|| {
        Fail::Message(format!(
            "{value} is not a valid hex color code or HTML color name."
        ))
    })
}

fn is_integer(value: &str) -> bool {
    let digits = value.strip_prefix('-').unwrap_or(value);
    !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit())
}

fn integer(value: &str, message: &str) -> R<i64> {
    if !is_integer(value) {
        return fail(message);
    }
    value
        .parse::<i64>()
        .map_err(|_| Fail::Message(message.to_owned()))
}

fn boolean(value: &str, message: &str) -> R<bool> {
    match value.to_lowercase().as_str() {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => fail(message),
    }
}

/// `text` as JavaScript's `Number` reads it: blank is 0, and what isn't a number is `None`.
fn js_number(text: &str) -> Option<f64> {
    let t = text.trim();
    if t.is_empty() {
        return Some(0.0);
    }
    t.parse::<f64>().ok()
}

fn is_uuid(text: &str) -> bool {
    let parts: Vec<&str> = text.split('-').collect();
    parts.len() == 5
        && parts
            .iter()
            .zip([8, 4, 4, 4, 12])
            .all(|(p, n)| p.len() == n && p.chars().all(|c| matches!(c, 'a'..='f' | '0'..='9')))
}

impl<'f> Parser<'f> {
    fn new(files: &'f BTreeMap<String, DslFile>, main_path: &str) -> Self {
        Self {
            warnings: Vec::new(),
            model: Model::default(),
            workspace: WorkspaceInfo {
                name: "Name".into(),
                description: "Description".into(),
                properties: Vec::new(),
                scope: None,
                visibility: None,
                users: Vec::new(),
            },
            views: Vec::new(),
            view_properties: Vec::new(),
            element_styles: Vec::new(),
            relationship_styles: Vec::new(),
            themes: Vec::new(),
            terminology: Vec::new(),
            metadata_symbols: None,
            default_view: None,
            hierarchical: false,
            named: Vec::new(),
            named_at: HashMap::new(),
            groups: Vec::new(),
            environments: Vec::new(),
            deployment_groups: Vec::new(),
            archetypes: ARCHETYPE_TYPES.iter().map(|t| (*t, Vec::new())).collect(),
            constants: HashMap::new(),
            stack: Vec::new(),
            parsed: Vec::new(),
            extending: false,
            have_workspace: false,
            files,
            main_path: main_path.to_owned(),
        }
    }

    // Lines.

    fn parse(&mut self, source: &str, path: &str, fragment: bool) -> Result<(), DslError> {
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

    fn substitute(&self, token: &str, text_blocks: &HashMap<String, String>) -> String {
        substitute(token, &mut |name| {
            if let Some(block) = text_blocks.get(name) {
                return Some(self.substitute(block, text_blocks));
            }
            self.constants.get(name).map(|(v, _)| v.clone())
        })
    }

    fn parse_line(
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
    fn context_element(context: Option<&Ctx>) -> Option<ElementRef> {
        match context {
            Some(Ctx::Element { element, .. }) => Some(*element),
            Some(Ctx::Elements { parent, .. }) => match parent.as_ref() {
                Ctx::Element { element, .. } => Some(*element),
                _ => None,
            },
            _ => None,
        }
    }

    fn end_context(&mut self) -> R<()> {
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

    // Identifiers.

    fn find(&self, identifier: &str) -> Option<Named> {
        self.named_at
            .get(&identifier.to_lowercase())
            .map(|&i| self.named[i].2)
    }

    fn identifier_of(&self, value: Named) -> Option<String> {
        self.named
            .iter()
            .find(|(_, _, v)| *v == value)
            .map(|(_, k, _)| k.clone())
    }

    fn named_set(&mut self, lower: String, key: String, value: Named) {
        match self.named_at.get(&lower) {
            Some(&i) => self.named[i] = (lower, key, value),
            None => {
                self.named_at.insert(lower.clone(), self.named.len());
                self.named.push((lower, key, value));
            }
        }
    }

    fn name_of(&self, value: Named) -> String {
        match value {
            Named::Element(e) => self.model.canonical_name(e),
            Named::Relationship(r) => self.model.relationship_canonical_name(r),
            Named::Group(g) => self.groups[g].name.clone(),
            Named::Environment(e) => self.environments[e].clone(),
            Named::DeploymentGroup(d) => self.deployment_groups[d].0.clone(),
        }
    }

    fn register(&mut self, identifier: Option<&str>, value: Named) -> R<()> {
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

    fn parent_of(&mut self, value: Named) -> Option<Named> {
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

    fn environment(&mut self, name: &str) -> usize {
        if let Some(i) = self.environments.iter().position(|e| e == name) {
            return i;
        }
        self.environments.push(name.to_owned());
        self.environments.len() - 1
    }

    /// What `identifier` names, from the context in, as Structurizr's `DslContext.getElement`.
    fn lookup_in(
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

    fn lookup(&self, identifier: &str) -> Option<Named> {
        self.lookup_in(identifier, self.stack.last(), &|_| true)
    }

    fn element(&self, identifier: &str) -> Option<ElementRef> {
        match self.lookup(identifier) {
            Some(Named::Element(e)) => Some(e),
            _ => None,
        }
    }

    fn relationship(&self, identifier: &str) -> Option<RelationshipRef> {
        match self.find(identifier) {
            Some(Named::Relationship(r)) => Some(r),
            _ => None,
        }
    }

    // Archetypes.

    fn has_archetype(&self, kind: &str, name: &str) -> bool {
        self.archetypes
            .get(kind)
            .is_some_and(|list| list.iter().any(|a| a.name == name))
    }

    fn is_keyword_or_archetype(&self, token: &str, keyword: &str) -> bool {
        token.to_lowercase() == keyword.to_lowercase()
            || self.has_archetype(&keyword.to_lowercase(), &token.to_lowercase())
    }

    fn is_relationship_keyword(&self, token: &str) -> bool {
        if token == "->" {
            return true;
        }
        if token.starts_with("--") && token.ends_with("->") && token.len() >= 4 {
            return self.has_archetype("->", &token[2..token.len() - 2].to_lowercase());
        }
        false
    }

    fn archetype(&self, kind: &str, token: &str) -> Archetype {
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

    fn archetype_mut(&mut self, kind: &str, name: &str) -> Option<&mut Archetype> {
        self.archetypes
            .get_mut(kind)
            .and_then(|list| list.iter_mut().find(|a| a.name == name))
    }

    // Properties and perspectives.

    fn add_property(&mut self, holder: &Holder, name: &str, value: &str) -> R<()> {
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

    fn add_perspective(&mut self, holder: &Holder, perspective: Perspective) -> R<()> {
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
    fn apply_archetype_details(&mut self, element: Holder, archetype: &Archetype) -> R<()> {
        for (k, v) in &archetype.details.properties {
            self.add_property(&element, k, v)?;
        }
        for p in &archetype.details.perspectives {
            self.add_perspective(&element, p.clone())?;
        }
        Ok(())
    }

    // The main dispatch, in the Java parser's order.

    #[allow(clippy::too_many_lines)]
    fn dispatch(&mut self, t: &Tokens, lower: &str, identifier: Option<&str>, path: &str) -> R<()> {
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

    fn model_view(&mut self, v: usize) -> &mut ModelViewBuilder {
        match &mut self.views[v] {
            AnyView::Model(m) => m,
            _ => unreachable!("a model view"),
        }
    }

    /// The model, and the model view `v`, to change it by the model's rules.
    fn model_and_view(&mut self, v: usize) -> (&Model, &mut ModelViewBuilder) {
        let Self { model, views, .. } = self;
        match &mut views[v] {
            AnyView::Model(m) => (model, m),
            _ => unreachable!("a model view"),
        }
    }

    // The workspace.

    fn workspace_line(&mut self, t: &Tokens, path: &str) -> R<()> {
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
    fn extend(&mut self, source: &str, path: &str) -> R<()> {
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

    fn copy_from(&mut self, base: Parser<'f>) {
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
    fn extend_json(&mut self, text: &str) -> R<()> {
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
                let mut relationship = super::model::Relationship {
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

    fn implied_relationships(&mut self, t: &Tokens) -> R<()> {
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

    fn constant(&mut self, t: &Tokens, constant: bool) -> R<()> {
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

    fn include(&mut self, t: &Tokens, line: &str, path: &str) -> R<()> {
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

    fn file(&self, source: &str, path: &str) -> R<String> {
        self.text(&resolve(path, source))
    }

    fn text(&self, path: &str) -> R<String> {
        match self.files.get(path) {
            None => fail(format!("{path} could not be found")),
            Some(DslFile::Base64(_)) => fail(format!("{path} is not a text file")),
            Some(DslFile::Text(text)) => Ok(text.clone()),
        }
    }

    /// A file's bytes as Base64: an image's, or a text file's in UTF-8.
    fn base64(&self, path: &str) -> Option<String> {
        match self.files.get(path)? {
            DslFile::Base64(b) => Some(b.clone()),
            DslFile::Text(t) => Some(to_base64(t.as_bytes())),
        }
    }

    // Elements.

    fn add_element(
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

    fn group(&mut self, t: &Tokens, identifier: Option<&str>) -> R<()> {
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

    fn component_group(&mut self, context: Option<&Ctx>, t: &Tokens) -> R<()> {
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

    fn tags(&mut self, item: Option<&Holder>, t: &Tokens) -> R<()> {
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

    fn property_holders(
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

    fn property(&mut self, t: &Tokens, holders: &[Holder]) -> R<()> {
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

    fn perspective_line(&mut self, t: &Tokens, holders: &[Holder]) -> R<()> {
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

    fn perspective_field(&mut self, t: &Tokens, lower: &str) -> R<()> {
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

    fn user(&mut self, t: &Tokens) -> R<()> {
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

    fn find_one(&mut self, t: &Tokens, lower: &str, identifier: Option<&str>) -> R<()> {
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

    // Relationships.

    fn after_relationships(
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

    fn split_tags(text: &str) -> Vec<String> {
        text.split(',').map(str::to_owned).collect()
    }

    fn explicit_relationship(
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

    fn implicit_relationship(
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

    fn bulk_explicit_relationship(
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

    fn bulk_implicit_relationship(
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

    fn instances_or_self(&self, element: ElementRef, environment: &str) -> Vec<ElementRef> {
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

    fn create_relationship(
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
    fn no_relationship(&mut self, t: &Tokens) -> R<()> {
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

    fn define_archetype(&mut self, t: &Tokens, lower: &str, identifier: Option<&str>) -> R<()> {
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

    fn archetype_field(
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

    // Deployment.

    fn register_or_reuse(&mut self, identifier: Option<&str>, environment: usize) -> R<()> {
        if self
            .identifier_of(Named::Environment(environment))
            .is_none()
            || identifier.is_some()
        {
            self.register(identifier, Named::Environment(environment))?;
        }
        Ok(())
    }

    fn add_deployment_node(
        &mut self,
        t: &Tokens,
        identifier: Option<&str>,
        archetype: &Archetype,
    ) -> R<()> {
        let context = self.stack.last().cloned();
        let tokens = t.without_context_start();
        let grammar = "deploymentNode <name> [description] [technology] [tags] [instances] {";
        if tokens.has(6) {
            return fail(format!("Too many tokens, expected: {grammar}"));
        }
        if !tokens.has(1) {
            return fail(format!("Expected: {grammar}"));
        }
        let (parent, environment, group) = match &context {
            Some(Ctx::Element { element, group }) => (
                Some(*element),
                self.model.element(*element).environment.clone(),
                *group,
            ),
            Some(Ctx::Environment {
                environment, group, ..
            }) => (None, self.environments[*environment].clone(), *group),
            _ => return fail("Unexpected tokens"),
        };
        let node = self
            .model
            .add_deployment_node(&environment, &tokens.get(1), parent)?;
        {
            let n = self.model.element_mut(node);
            n.description = if tokens.has(2) {
                tokens.get(2)
            } else {
                archetype.description.clone()
            };
            n.technology = if tokens.has(3) {
                tokens.get(3)
            } else {
                archetype.technology.clone()
            };
        }
        if let Some(group) = group {
            self.model.element_mut(node).group = self.groups[group].name.clone();
            if !self.groups[group].elements.contains(&node) {
                self.groups[group].elements.push(node);
            }
        }
        let own: Vec<String> = if tokens.has(4) {
            Self::split_tags(&tokens.get(4))
        } else {
            Vec::new()
        };
        self.model
            .element_mut(node)
            .add_tags(archetype.tags.iter().chain(&own).map(String::as_str));
        self.apply_archetype_details(Holder::Element(node), archetype)?;
        if tokens.has(5) {
            self.model.element_mut(node).instances = Self::instances(&tokens.get(5))?;
        }
        if t.starts_context() {
            self.stack.push(Ctx::Element {
                element: node,
                group: None,
            });
        }
        self.register(identifier, Named::Element(node))
    }

    /// A deployment node's instance count, as Structurizr allows: a whole number, or a range.
    fn instances(text: &str) -> R<String> {
        let digits = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
        if digits(text) && text.parse::<f64>().is_ok_and(|n| n >= 1.0) {
            return Ok(text.to_owned());
        }
        if let Some((low, high)) = text.split_once("..")
            && digits(low)
            && digits(high)
            && high.parse::<f64>().unwrap_or(0.0) > low.parse::<f64>().unwrap_or(0.0)
        {
            return Ok(text.to_owned());
        }
        fail("Number of instances must be a positive integer or a range")
    }

    fn add_infrastructure_node(
        &mut self,
        t: &Tokens,
        identifier: Option<&str>,
        archetype: &Archetype,
    ) -> R<()> {
        let Some(Ctx::Element {
            element: parent,
            group,
        }) = self.stack.last().cloned()
        else {
            return fail("Unexpected tokens");
        };
        let tokens = t.without_context_start();
        let grammar = "infrastructureNode <name> [description] [technology] [tags]";
        if tokens.has(5) {
            return fail(format!("Too many tokens, expected: {grammar}"));
        }
        if !tokens.has(1) {
            return fail(format!("Expected: {grammar}"));
        }
        let node = self.model.add_infrastructure_node(parent, &tokens.get(1))?;
        {
            let n = self.model.element_mut(node);
            n.description = if tokens.has(2) {
                tokens.get(2)
            } else {
                archetype.description.clone()
            };
            n.technology = if tokens.has(3) {
                tokens.get(3)
            } else {
                archetype.technology.clone()
            };
        }
        let own: Vec<String> = if tokens.has(4) {
            Self::split_tags(&tokens.get(4))
        } else {
            Vec::new()
        };
        self.model
            .element_mut(node)
            .add_tags(archetype.tags.iter().chain(&own).map(String::as_str));
        self.apply_archetype_details(Holder::Element(node), archetype)?;
        if let Some(group) = group {
            self.model.element_mut(node).group = self.groups[group].name.clone();
            if !self.groups[group].elements.contains(&node) {
                self.groups[group].elements.push(node);
            }
        }
        if t.starts_context() {
            self.stack.push(Ctx::Element {
                element: node,
                group: None,
            });
        }
        self.register(identifier, Named::Element(node))
    }

    fn add_instance(&mut self, t: &Tokens, identifier: Option<&str>, lower: &str) -> R<()> {
        let Some(Ctx::Element {
            element: node,
            group,
        }) = self.stack.last().cloned()
        else {
            return fail("Unexpected tokens");
        };
        let tokens = t.without_context_start();
        let keyword = match lower {
            "instanceof" => "instanceOf",
            "softwaresysteminstance" => "softwareSystemInstance",
            _ => "containerInstance",
        };
        let grammar = format!("{keyword} <identifier> [deploymentGroups] [tags]");
        if tokens.has(4) {
            return fail(format!("Too many tokens, expected: {grammar}"));
        }
        if !tokens.has(1) {
            return fail(format!("Expected: {grammar}"));
        }
        let id = tokens.get(1);
        let wanted = match lower {
            "softwaresysteminstance" => Some(ElementType::SoftwareSystem),
            "containerinstance" => Some(ElementType::Container),
            _ => None,
        };
        let model = &self.model;
        let accept = |n: Named| {
            wanted.is_none_or(
                |w| matches!(n, Named::Element(e) if model.element(e).element_type == w),
            )
        };
        let found = self.lookup_in(&id, self.stack.last(), &accept);
        let element = match found {
            Some(Named::Element(e)) => Some(e),
            _ => None,
        };
        let element = if lower == "instanceof" {
            let Some(e) = element else {
                return fail(format!("The element \"{id}\" does not exist"));
            };
            if !matches!(
                self.model.element(e).element_type,
                ElementType::SoftwareSystem | ElementType::Container
            ) {
                return fail(format!(
                    "The element \"{id}\" must be a software system or a container"
                ));
            }
            e
        } else {
            match element {
                Some(e) if Some(self.model.element(e).element_type) == wanted => e,
                _ => {
                    return fail(format!(
                        "The {} \"{id}\" does not exist",
                        if lower == "softwaresysteminstance" {
                            "software system"
                        } else {
                            "container"
                        }
                    ));
                }
            }
        };
        let groups = if tokens.has(2) {
            self.deployment_groups_named(&tokens.get(2), node)
        } else {
            Vec::new()
        };
        let instance = self.model.add_instance(node, element, &groups)?;
        if tokens.has(3) {
            let tags = tokens.get(3);
            self.model.element_mut(instance).add_tags(tags.split(','));
        }
        if let Some(group) = group {
            self.model.element_mut(instance).group = self.groups[group].name.clone();
            if !self.groups[group].elements.contains(&instance) {
                self.groups[group].elements.push(instance);
            }
        }
        if t.starts_context() {
            self.stack.push(Ctx::Element {
                element: instance,
                group: None,
            });
        }
        self.register(identifier, Named::Element(instance))
    }

    fn deployment_groups_named(&mut self, names: &str, node: ElementRef) -> Vec<String> {
        let mut groups: Vec<String> = Vec::new();
        for name in names.split(',') {
            let mut found = self.lookup(name);
            if !matches!(found, Some(Named::DeploymentGroup(_))) {
                let environment = self.model.element(node).environment.clone();
                let env = self.environment(&environment);
                let prefix = self
                    .identifier_of(Named::Environment(env))
                    .unwrap_or_else(|| "undefined".into());
                found = self.find(&format!("{prefix}.{name}"));
            }
            if let Some(Named::DeploymentGroup(d)) = found {
                let name = self.deployment_groups[d].0.clone();
                if !groups.contains(&name) {
                    groups.push(name);
                }
            }
        }
        groups
    }

    fn health_check(&mut self, instance: ElementRef, t: &Tokens) -> R<()> {
        let grammar = "healthCheck <name> <url> [interval] [timeout]";
        if t.has(5) {
            return fail(format!("Too many tokens, expected: {grammar}"));
        }
        if !t.has(2) {
            return fail(format!("Expected: {grammar}"));
        }
        let whole = |text: &str| js_number(text).filter(|n| n.fract() == 0.0 && n.is_finite());
        let mut interval = 60;
        let mut timeout = 0;
        if t.has(3) {
            let Some(n) = whole(&t.get(3)) else {
                return fail(format!(
                    "The interval of \"{}\" is not valid - it must be a positive integer (number of seconds)",
                    t.get(3)
                ));
            };
            if n < 1.0 {
                return fail("The interval must be a positive integer (number of seconds)");
            }
            interval = n as i64;
        }
        if t.has(4) {
            let Some(n) = whole(&t.get(4)) else {
                return fail(format!(
                    "The timeout of \"{}\" is not valid - it must be zero or a positive integer (number of milliseconds)",
                    t.get(4)
                ));
            };
            if n < 0.0 {
                return fail(
                    "The timeout must be zero or a positive integer (number of milliseconds)",
                );
            }
            timeout = n as i64;
        }
        let (name, url) = (t.get(1), t.get(2));
        let element = self.model.element_mut(instance);
        if !element
            .health_checks
            .iter()
            .any(|c| c.name == name && c.url == url)
        {
            element.health_checks.push(super::model::HealthCheck {
                name,
                url,
                interval,
                timeout,
            });
        }
        Ok(())
    }

    // Views.

    fn next_order(&self) -> i64 {
        self.views.iter().map(AnyView::order).fold(0, i64::max) + 1
    }

    fn new_key(&self, key: &str, prefix: &str) -> R<String> {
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

    fn scoped(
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

    fn make_view(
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
    fn view(&mut self, t: &Tokens, lower: &str) -> R<bool> {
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

    fn filtered_view(&mut self, t: &Tokens) -> R<()> {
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
    fn view_content(&mut self, v: usize, t: &Tokens, lower: &str) -> R<bool> {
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

    fn view_kind(&self, v: usize) -> Option<ViewKind> {
        match &self.views[v] {
            AnyView::Model(m) => Some(m.kind),
            _ => None,
        }
    }

    fn include_in_view(&mut self, v: usize, t: &Tokens) -> R<()> {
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

    fn allowed_in(kind: ViewKind) -> &'static [ElementType] {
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

    fn instances_of_in(&self, of: ElementRef, environment: &str) -> Vec<ElementRef> {
        (0..self.model.element_count())
            .filter(|&e| {
                let el = self.model.element(e);
                el.is_instance() && el.instance_of == Some(of) && el.environment == environment
            })
            .collect()
    }

    fn add_to_view(&mut self, v: usize, item: Item, identifier: Option<&str>) -> R<()> {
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

    fn remove_from_view(&mut self, v: usize, item: Item) -> R<()> {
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

    fn animation_step(&mut self, v: usize, t: &Tokens, start: usize) -> R<()> {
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

    fn auto_layout(&mut self, v: usize, t: &Tokens) -> R<()> {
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

    fn dynamic_step(&mut self, v: usize, t: &Tokens) -> R<usize> {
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

    fn image_content(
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

    // Styles.

    fn style_tag(t: &Tokens, keyword: &str) -> R<String> {
        if t.has(3) {
            return fail(format!("Too many tokens, expected: {keyword} <tag> {{"));
        }
        let tokens = t.without_context_start();
        if !tokens.has(1) {
            return fail(format!("Expected: {keyword} <tag> {{"));
        }
        let tag = tokens.get(1);
        if tag.is_empty() {
            return fail("A tag must be specified");
        }
        Ok(tag)
    }

    fn element_style(&mut self, t: &Tokens, scheme: Option<ColorScheme>) -> R<usize> {
        let tag = Self::style_tag(t, "element")?;
        if let Some(i) = self
            .element_styles
            .iter()
            .position(|s| s.tag == tag && s.color_scheme == scheme)
        {
            return Ok(i);
        }
        self.element_styles.push(ElementStyle {
            tag,
            color_scheme: scheme,
            ..ElementStyle::default()
        });
        Ok(self.element_styles.len() - 1)
    }

    fn relationship_style(&mut self, t: &Tokens, scheme: Option<ColorScheme>) -> R<usize> {
        let tag = Self::style_tag(t, "relationship")?;
        if let Some(i) = self
            .relationship_styles
            .iter()
            .position(|s| s.tag == tag && s.color_scheme == scheme)
        {
            return Ok(i);
        }
        self.relationship_styles.push(RelationshipStyle {
            tag,
            color_scheme: scheme,
            ..RelationshipStyle::default()
        });
        Ok(self.relationship_styles.len() - 1)
    }

    fn element_style_field(&mut self, i: usize, t: &Tokens, lower: &str, path: &str) -> R<()> {
        let value = || t.one(&format!("{lower} <value>"));
        match lower {
            "shape" => {
                let v = value()?;
                let shape = Shape::VALUES
                    .iter()
                    .find(|s| s.to_lowercase() == v.to_lowercase())
                    .and_then(|s| Shape::parse(s));
                let Some(shape) = shape else {
                    return fail(format!("The shape \"{}\" is not valid", v.to_lowercase()));
                };
                self.element_styles[i].shape = Some(shape);
            }
            "background" | "stroke" | "color" | "colour" => {
                let c = color(&value()?)?;
                let style = &mut self.element_styles[i];
                match lower {
                    "background" => style.background = Some(c),
                    "stroke" => style.stroke = Some(c),
                    _ => style.color = Some(c),
                }
            }
            "strokewidth" => {
                let n = integer(
                    &value()?,
                    "Stroke width must be an integer between 1 and 10",
                )?;
                self.element_styles[i].stroke_width = Some(n.clamp(1, 10) as f64);
            }
            "border" => {
                let v = value()?;
                let Some(border) = LineStyle::VALUES
                    .iter()
                    .find(|s| s.to_lowercase() == v.to_lowercase())
                    .and_then(|s| LineStyle::parse(s))
                else {
                    return fail("Expected: border <solid|dashed|dotted>");
                };
                self.element_styles[i].border = Some(border);
            }
            "opacity" => {
                let n = integer(&value()?, "Opacity must be an integer between 0 and 100")?;
                self.element_styles[i].opacity = Some(n.clamp(0, 100) as f64);
            }
            "width" | "height" | "fontsize" => {
                let what = match lower {
                    "fontsize" => "Font size",
                    "width" => "Width",
                    _ => "Height",
                };
                let n = integer(&value()?, &format!("{what} must be a positive integer"))? as f64;
                let style = &mut self.element_styles[i];
                match lower {
                    "width" => style.width = Some(n),
                    "height" => style.height = Some(n),
                    _ => style.font_size = Some(n),
                }
            }
            "metadata" | "description" => {
                let b = boolean(&value()?, &format!("Expected: {lower} <true|false>"))?;
                if lower == "metadata" {
                    self.element_styles[i].metadata = Some(b);
                } else {
                    self.element_styles[i].description = Some(b);
                }
            }
            "icon" => {
                let icon = value()?;
                if icon.starts_with("data:image/") || is_web(&icon) {
                    self.element_styles[i].icon = Some(icon);
                    return Ok(());
                }
                let target = resolve(path, &icon);
                let Some(base64) = self.base64(&target) else {
                    return fail(format!("{icon} does not exist"));
                };
                self.element_styles[i].icon =
                    Some(format!("data:{};base64,{base64}", image_type(&target)));
            }
            "iconposition" => {
                let v = value()?;
                let Some(position) = IconPosition::VALUES
                    .iter()
                    .find(|p| p.to_lowercase() == v.to_lowercase())
                    .and_then(|p| IconPosition::parse(p))
                else {
                    return fail("Expected: iconPosition <Top|Bottom|Left>");
                };
                self.element_styles[i].icon_position = Some(position);
            }
            "properties" => self
                .stack
                .push(Ctx::Properties(vec![Holder::ElementStyle(i)])),
            _ => return fail("Unexpected tokens"),
        }
        Ok(())
    }

    fn relationship_style_field(&mut self, i: usize, t: &Tokens, lower: &str) -> R<()> {
        let value = || t.one(&format!("{lower} <value>"));
        match lower {
            "thickness" => {
                let n = integer(&value()?, "Thickness must be a positive integer")?;
                self.relationship_styles[i].thickness = Some(n as f64);
            }
            "color" | "colour" => {
                let c = color(&value()?)?;
                self.relationship_styles[i].color = Some(c);
            }
            "dashed" => {
                let b = boolean(&value()?, "Expected: dashed <true|false>")?;
                self.relationship_styles[i].dashed = Some(b);
            }
            "opacity" => {
                let n = integer(&value()?, "Opacity must be an integer between 0 and 100")?;
                self.relationship_styles[i].opacity = Some(n.clamp(0, 100) as f64);
            }
            "width" | "fontsize" => {
                let n = integer(&value()?, "Must be a positive integer")? as f64;
                if lower == "width" {
                    self.relationship_styles[i].width = Some(n);
                } else {
                    self.relationship_styles[i].font_size = Some(n);
                }
            }
            "position" => {
                let n = integer(&value()?, "Position must be an integer between 0 and 100")?;
                self.relationship_styles[i].position = Some(n.clamp(0, 100) as f64);
            }
            "style" => {
                let v = value()?;
                let Some(line) = LineStyle::VALUES
                    .iter()
                    .find(|s| s.to_lowercase() == v.to_lowercase())
                    .and_then(|s| LineStyle::parse(s))
                else {
                    return fail("Expected: style <solid|dashed|dotted>");
                };
                self.relationship_styles[i].style = Some(line);
            }
            "routing" => {
                let v = value()?;
                let Some(routing) = Routing::VALUES
                    .iter()
                    .find(|s| s.to_lowercase() == v.to_lowercase())
                    .and_then(|s| Routing::parse(s))
                else {
                    return fail("Expected: routing <direct|orthogonal|curved>");
                };
                self.relationship_styles[i].routing = Some(routing);
            }
            "jump" | "metadata" | "description" => {
                let b = boolean(&value()?, &format!("Expected: {lower} <true|false>"))?;
                let s = &mut self.relationship_styles[i];
                match lower {
                    "jump" => s.jump = Some(b),
                    "metadata" => s.metadata = Some(b),
                    _ => s.description = Some(b),
                }
            }
            "properties" => self
                .stack
                .push(Ctx::Properties(vec![Holder::RelationshipStyle(i)])),
            _ => return fail("Unexpected tokens"),
        }
        Ok(())
    }

    fn theme(&mut self, t: &Tokens, lower: &str, path: &str) -> R<()> {
        if !t.has(1) {
            return fail(if lower == "theme" {
                "Expected: theme <name|url|file>"
            } else {
                "Expected: themes <name|url|file> [name|url|file] ... [name|url|file]"
            });
        }
        if lower == "theme" && t.has(2) {
            return fail("Too many tokens, expected: theme <name|url|file>");
        }
        for i in 1..t.size() {
            let token = t.get(i);
            let theme = if token.to_lowercase() == "default" {
                "https://static.structurizr.com/themes/default/theme.json".to_owned()
            } else {
                token
            };
            if INSTALLED_THEMES.contains(&theme.as_str()) || is_web(&theme) {
                if !self.themes.contains(&theme) {
                    self.themes.push(theme);
                }
            } else {
                let target = resolve(path, &theme);
                let Some(DslFile::Text(text)) = self.files.get(&target) else {
                    return fail(format!("Theme {theme} does not exist at {target}"));
                };
                let json: Value = serde_json::from_str(text)
                    .map_err(|e| Fail::Message(format!("Theme {theme} isn't valid JSON: {e}")))?;
                for style in json
                    .get("elements")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    let style: ElementStyle =
                        serde_json::from_value(style.clone()).map_err(|e| {
                            Fail::Message(format!(
                                "Theme {theme} has a style that can’t be read: {e}"
                            ))
                        })?;
                    self.element_styles.push(style);
                }
                for style in json
                    .get("relationships")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    let style: RelationshipStyle =
                        serde_json::from_value(style.clone()).map_err(|e| {
                            Fail::Message(format!(
                                "Theme {theme} has a style that can’t be read: {e}"
                            ))
                        })?;
                    self.relationship_styles.push(style);
                }
            }
        }
        Ok(())
    }

    fn terminology_line(&mut self, t: &Tokens, lower: &str) -> R<()> {
        if lower == "metadata" {
            let symbol = match t
                .one("metadata <square|round|curly|angle|double-angle|none>")?
                .to_lowercase()
                .as_str()
            {
                "square" => "SquareBrackets",
                "round" => "RoundBrackets",
                "curly" => "CurlyBrackets",
                "angle" => "AngleBrackets",
                "double-angle" => "DoubleAngleBrackets",
                "none" => "None",
                _ => {
                    return fail(format!(
                        "The symbol type \"{}\" is not valid",
                        t.get(1).to_lowercase()
                    ));
                }
            };
            self.metadata_symbols = Some(symbol);
            return Ok(());
        }
        let term = match lower {
            "person" => "person",
            "softwaresystem" => "softwareSystem",
            "container" => "container",
            "component" => "component",
            "deploymentnode" => "deploymentNode",
            "infrastructurenode" => "infrastructureNode",
            "relationship" => "relationship",
            _ => return fail("Unexpected tokens"),
        };
        let value = t.one(&format!("{term} <term>"))?;
        match self.terminology.iter_mut().find(|(k, _)| *k == term) {
            Some(existing) => existing.1 = value,
            None => self.terminology.push((term, value)),
        }
        Ok(())
    }

    // Expressions.

    /// The elements and relationships `identifier` names, a group's elements for a group.
    fn identifier_items(&self, identifier: &str, view: Option<usize>) -> R<Vec<Item>> {
        let mut items: Vec<Item> = self
            .elements_named(identifier, view)
            .into_iter()
            .map(Item::E)
            .collect();
        if let Some(r) = self.relationship(identifier) {
            items.push(Item::R(r));
            let id = self.model.relationship(r).id.clone();
            for &other in &self.model.relationships {
                if self
                    .model
                    .relationship(other)
                    .linked_relationship_id
                    .as_deref()
                    == Some(id.as_str())
                {
                    items.push(Item::R(other));
                }
            }
        }
        if items.is_empty() {
            return fail(format!(
                "The element/relationship \"{identifier}\" does not exist"
            ));
        }
        Ok(items)
    }

    fn elements_named(&self, identifier: &str, view: Option<usize>) -> Vec<ElementRef> {
        let elements = match self.lookup(identifier) {
            Some(Named::Element(e)) => vec![e],
            Some(Named::Group(g)) => self.groups[g].elements.clone(),
            _ => Vec::new(),
        };
        if view.and_then(|v| self.view_kind(v)) != Some(ViewKind::Deployment) {
            return elements;
        }
        elements
            .into_iter()
            .flat_map(|e| {
                if matches!(
                    self.model.element(e).element_type,
                    ElementType::SoftwareSystem | ElementType::Container
                ) {
                    (0..self.model.element_count())
                        .filter(|&i| {
                            let el = self.model.element(i);
                            el.is_instance() && el.instance_of == Some(e)
                        })
                        .collect()
                } else {
                    vec![e]
                }
            })
            .collect()
    }

    /// What `expression` selects, as Structurizr's `ExpressionParser` does.
    fn expression(&self, expression: &str, view: Option<usize>) -> R<Vec<Item>> {
        if expression.contains(" && ") {
            let mut parts = expression.split(" && ");
            let (a, b) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
            let right = self.evaluate(b, view)?;
            return Ok(self
                .evaluate(a, view)?
                .into_iter()
                .filter(|i| right.contains(i))
                .collect());
        }
        if expression.contains(" || ") {
            let mut parts = expression.split(" || ");
            let (a, b) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
            let mut all = self.evaluate(a, view)?;
            all.extend(self.evaluate(b, view)?);
            return Ok(distinct(all));
        }
        self.evaluate(expression, view)
    }

    #[allow(clippy::too_many_lines)]
    fn evaluate(&self, expr: &str, view: Option<usize>) -> R<Vec<Item>> {
        let model = &self.model;
        let all_elements = || (0..model.element_count()).map(Item::E);
        let lower = expr.to_lowercase();
        let after = |prefix: &str| expr.get(prefix.len()..).unwrap_or("").to_owned();
        let view_kind = view.and_then(|v| self.view_kind(v));
        if let Some(rest) = expr.strip_prefix("element==") {
            return if is_expression(rest) {
                self.evaluate(rest, view)
            } else {
                self.identifier_items(rest, view)
            };
        }
        if let Some(rest) = expr.strip_prefix("element!=") {
            let excluded = if is_expression(rest) {
                self.evaluate(rest, view)?
            } else {
                self.identifier_items(rest, view)?
            };
            return Ok(all_elements().filter(|e| !excluded.contains(e)).collect());
        }
        if let Some(rest) = expr.strip_prefix("relationship==") {
            let rest = if rest == "*" { "*->*" } else { rest };
            return if is_expression(rest) {
                self.evaluate(rest, view)
            } else {
                self.identifier_items(rest, view)
            };
        }
        if expr == "->" {
            return fail("Unexpected identifier \"->\"");
        }
        if expr.starts_with("->") || expr.ends_with("->") {
            let mut identifier = expr;
            let afferent = identifier.starts_with("->");
            if afferent {
                identifier = &identifier[2..];
            }
            let efferent = identifier.ends_with("->");
            if efferent {
                identifier = &identifier[..identifier.len() - 2];
            }
            let identifier = identifier.trim();
            let found: Vec<ElementRef> = if is_expression(identifier) {
                self.expression(identifier, view)?
                    .into_iter()
                    .filter_map(|i| match i {
                        Item::E(e) => Some(e),
                        Item::R(_) => None,
                    })
                    .collect()
            } else {
                self.elements_named(identifier, view)
            };
            if found.is_empty() {
                return fail(format!("The element \"{identifier}\" does not exist"));
            }
            use ElementType as T;
            let types: &[ElementType] = if view_kind == Some(ViewKind::Deployment) {
                &[
                    T::CustomElement,
                    T::DeploymentNode,
                    T::InfrastructureNode,
                    T::SoftwareSystemInstance,
                    T::ContainerInstance,
                ]
            } else {
                &[
                    T::CustomElement,
                    T::Person,
                    T::SoftwareSystem,
                    T::Container,
                    T::Component,
                ]
            };
            let mut out: Vec<Item> = Vec::new();
            for &element in &found {
                out.push(Item::E(element));
                if afferent {
                    for t in types {
                        for &r in &model.relationships {
                            let rel = model.relationship(r);
                            if rel.destination == element
                                && model.element(rel.source).element_type == *t
                            {
                                out.push(Item::E(rel.source));
                            }
                        }
                    }
                }
                if efferent {
                    for t in types {
                        for &r in &model.relationships {
                            let rel = model.relationship(r);
                            if rel.source == element
                                && model.element(rel.destination).element_type == *t
                            {
                                out.push(Item::E(rel.destination));
                            }
                        }
                    }
                }
            }
            return Ok(distinct(out));
        }
        if expr.contains("->") {
            let mut parts = expr.split("->").map(str::trim);
            let (source, destination) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
            if source == "*" && destination == "*" {
                return Ok(model.relationships.iter().map(|&r| Item::R(r)).collect());
            }
            if destination == "*" {
                return self.expression(&format!("relationship.source=={source}"), view);
            }
            if source == "*" {
                return self.expression(&format!("relationship.destination=={destination}"), view);
            }
            return self.expression(
                &format!(
                    "relationship.source=={source} && relationship.destination=={destination}"
                ),
                view,
            );
        }
        if lower.starts_with("element.parent==") {
            let id = after("element.parent==");
            let Some(parent) = self.element(&id) else {
                return fail(format!("The parent element \"{id}\" does not exist"));
            };
            return Ok(all_elements()
                .filter(|i| matches!(i, Item::E(e) if model.element(*e).parent == Some(parent)))
                .collect());
        }
        if lower.starts_with("element.type==") {
            let name = after("element.type==").to_lowercase();
            use ElementType as T;
            let element_type = match name.as_str() {
                "custom" => Some(T::CustomElement),
                "person" => Some(T::Person),
                "softwaresystem" => Some(T::SoftwareSystem),
                "container" => Some(T::Container),
                "component" => Some(T::Component),
                "deploymentnode" => Some(T::DeploymentNode),
                "infrastructurenode" => Some(T::InfrastructureNode),
                "softwaresysteminstance" => Some(T::SoftwareSystemInstance),
                "containerinstance" => Some(T::ContainerInstance),
                _ => None,
            };
            let allowed: &[&str] = match view_kind {
                None => &[
                    "custom",
                    "person",
                    "softwaresystem",
                    "container",
                    "component",
                    "deploymentnode",
                    "infrastructurenode",
                    "softwaresysteminstance",
                    "containerinstance",
                ],
                Some(ViewKind::Deployment) => &[
                    "custom",
                    "deploymentnode",
                    "infrastructurenode",
                    "softwaresystem",
                    "softwaresysteminstance",
                    "container",
                    "containerinstance",
                ],
                Some(ViewKind::Custom) => &["custom"],
                Some(_) => &[
                    "custom",
                    "person",
                    "softwaresystem",
                    "container",
                    "component",
                ],
            };
            if !allowed.contains(&name.as_str()) {
                if view.is_none() {
                    return Ok(Vec::new());
                }
                return fail(format!(
                    "The element type of \"{}\" is not valid for this view",
                    after("element.type==")
                ));
            }
            return Ok(all_elements()
                .filter(|i| matches!(i, Item::E(e) if Some(model.element(*e).element_type) == element_type))
                .collect());
        }
        if lower.starts_with("element.tag==") || lower.starts_with("element.tag!=") {
            let tags = after("element.tag==");
            let tags: Vec<&str> = tags.split(',').collect();
            let equal = lower.starts_with("element.tag==");
            let has = |e: ElementRef| {
                let element = model.element(e);
                tags.iter().all(|tag| {
                    element.has_tag(tag.trim())
                        || (element.is_instance()
                            && element
                                .instance_of
                                .is_some_and(|o| model.element(o).has_tag(tag.trim())))
                })
            };
            return Ok(all_elements()
                .filter(|i| matches!(i, Item::E(e) if has(*e) == equal))
                .collect());
        }
        if lower.starts_with("element.technology==") || lower.starts_with("element.technology!=") {
            let technology = after("element.technology==");
            let equal = lower.starts_with("element.technology==");
            use ElementType as T;
            return Ok(all_elements()
                .filter(|i| {
                    let Item::E(e) = i else { return false };
                    let element = model.element(*e);
                    let tech = if element.element_type == T::ContainerInstance {
                        element
                            .instance_of
                            .map_or("", |o| model.element(o).technology.as_str())
                    } else {
                        element.technology.as_str()
                    };
                    matches!(
                        element.element_type,
                        T::Container
                            | T::Component
                            | T::DeploymentNode
                            | T::InfrastructureNode
                            | T::ContainerInstance
                    ) && (tech == technology) == equal
                })
                .collect());
        }
        let property_of = |expr: &str| -> (String, String) {
            let open = expr.find('[').map_or(0, |i| i + 1);
            let close = expr.find(']').unwrap_or(open).max(open);
            let value = expr.find("==").map_or("", |i| &expr[i + 2..]);
            (expr[open..close].to_owned(), value.to_owned())
        };
        if is_properties_expression(&lower, "element.properties[") {
            let (name, value) = property_of(expr);
            return Ok(all_elements()
                .filter(|i| {
                    let Item::E(e) = i else { return false };
                    let element = model.element(*e);
                    element.details.property(&name) == Some(value.as_str())
                        || (element.is_instance()
                            && element.instance_of.is_some_and(|o| {
                                model.element(o).details.property(&name) == Some(value.as_str())
                            }))
                })
                .collect());
        }
        if lower.starts_with("element.group==") {
            let group = expr.find("==").map_or("", |i| &expr[i + 2..]).to_owned();
            return Ok(all_elements()
                .filter(|i| matches!(i, Item::E(e) if model.element(*e).group == group))
                .collect());
        }
        let linked = |r: RelationshipRef| {
            model
                .relationship(r)
                .linked_relationship_id
                .as_deref()
                .and_then(|id| model.relationship_with_id(id))
        };
        if expr.starts_with("relationship.tag==") || expr.starts_with("relationship.tag!=") {
            let tags = after("relationship.tag==");
            let tags: Vec<&str> = tags.split(',').collect();
            let equal = expr.starts_with("relationship.tag==");
            let has = |r: RelationshipRef| {
                tags.iter().all(|tag| {
                    model.relationship(r).has_tag(tag.trim())
                        || linked(r).is_some_and(|l| model.relationship(l).has_tag(tag.trim()))
                })
            };
            return Ok(model
                .relationships
                .iter()
                .copied()
                .filter(|&r| has(r) == equal)
                .map(Item::R)
                .collect());
        }
        if is_properties_expression(&lower, "relationship.properties[") {
            let (name, value) = property_of(expr);
            return Ok(model
                .relationships
                .iter()
                .copied()
                .filter(|&r| {
                    model.relationship(r).details.property(&name) == Some(value.as_str())
                        || linked(r).is_some_and(|l| {
                            model.relationship(l).details.property(&name) == Some(value.as_str())
                        })
                })
                .map(Item::R)
                .collect());
        }
        if expr.starts_with("relationship.source==")
            || expr.starts_with("relationship.destination==")
        {
            let source = expr.starts_with("relationship.source==");
            let identifier = if source {
                after("relationship.source==")
            } else {
                after("relationship.destination==")
            };
            let mut ends: Vec<ElementRef> = Vec::new();
            if is_expression(&identifier) {
                for item in self.expression(&identifier, view)? {
                    if let Item::E(e) = item
                        && !ends.contains(&e)
                    {
                        ends.push(e);
                    }
                }
            } else {
                match self.lookup(&identifier) {
                    Some(Named::Element(found)) => {
                        ends.push(found);
                        if model.element(found).is_static()
                            && let Some(Ctx::Environment { environment, .. }) = self.stack.last()
                        {
                            let name = &self.environments[*environment];
                            for i in self.instances_of_in(found, name) {
                                if !ends.contains(&i) {
                                    ends.push(i);
                                }
                            }
                        }
                    }
                    Some(Named::Group(g)) => {
                        for &e in &self.groups[g].elements {
                            if !ends.contains(&e) {
                                ends.push(e);
                            }
                        }
                    }
                    _ => return fail(format!("The element \"{identifier}\" does not exist")),
                }
            }
            return Ok(model
                .relationships
                .iter()
                .copied()
                .filter(|&r| {
                    let rel = model.relationship(r);
                    ends.contains(if source {
                        &rel.source
                    } else {
                        &rel.destination
                    })
                })
                .map(Item::R)
                .collect());
        }
        Ok(self
            .elements_named(expr, view)
            .into_iter()
            .map(Item::E)
            .collect())
    }

    fn find_elements(&self, t: &Tokens) -> R<Vec<ElementRef>> {
        if t.has(2) {
            return fail("Too many tokens, expected: !elements <expression>");
        }
        let expression = t.get(1);
        let elements: Vec<ElementRef> = self
            .expression(&expression, None)?
            .into_iter()
            .filter_map(|i| match i {
                Item::E(e) => Some(e),
                Item::R(_) => None,
            })
            .collect();
        if elements.is_empty() {
            return fail(format!("No elements found for expression \"{expression}\""));
        }
        Ok(elements)
    }

    fn find_relationships(&self, t: &Tokens) -> R<Vec<RelationshipRef>> {
        if t.has(2) {
            return fail("Too many tokens, expected: !relationships <expression>");
        }
        let expression = t.get(1);
        let relationships: Vec<RelationshipRef> = self
            .expression(&expression, None)?
            .into_iter()
            .filter_map(|i| match i {
                Item::R(r) => Some(r),
                Item::E(_) => None,
            })
            .collect();
        if relationships.is_empty() {
            return fail(format!(
                "No relationships found for expression \"{expression}\""
            ));
        }
        Ok(relationships)
    }

    // The result.

    fn to_json(&self) -> Value {
        let model = &self.model;
        let of = |kind: ViewKind| -> Value {
            Value::Array(
                self.views
                    .iter()
                    .filter_map(|v| match v {
                        AnyView::Model(m) if m.kind == kind => Some(m.to_json(model)),
                        _ => None,
                    })
                    .collect(),
            )
        };
        let filtered: Vec<Value> = self
            .views
            .iter()
            .filter_map(|v| match v {
                AnyView::Filtered(f) => Some(f.to_json()),
                _ => None,
            })
            .collect();
        let images: Vec<Value> = self
            .views
            .iter()
            .filter_map(|v| match v {
                AnyView::Image(i) => Some(i.to_json(model)),
                _ => None,
            })
            .collect();
        let mut workspace = Map::new();
        workspace.insert("name".into(), json!(self.workspace.name));
        workspace.insert("description".into(), json!(self.workspace.description));
        if !self.workspace.properties.is_empty() {
            workspace.insert(
                "properties".into(),
                super::views::properties_json(&self.workspace.properties),
            );
        }
        let info = &self.workspace;
        if info.scope.is_some() || info.visibility.is_some() || !info.users.is_empty() {
            let mut configuration = Map::new();
            if let Some(scope) = info.scope {
                configuration.insert("scope".into(), json!(scope));
            }
            if let Some(visibility) = info.visibility {
                configuration.insert("visibility".into(), json!(visibility));
            }
            if !info.users.is_empty() {
                configuration.insert(
                    "users".into(),
                    Value::Array(
                        info.users
                            .iter()
                            .map(|(u, r)| json!({"username": u, "role": r}))
                            .collect(),
                    ),
                );
            }
            workspace.insert("configuration".into(), Value::Object(configuration));
        }
        workspace.insert("model".into(), model.to_json());
        let mut configuration = Map::new();
        if !self.element_styles.is_empty() || !self.relationship_styles.is_empty() {
            configuration.insert(
                "styles".into(),
                json!({"elements": self.element_styles, "relationships": self.relationship_styles}),
            );
        }
        if !self.themes.is_empty() {
            configuration.insert("themes".into(), json!(self.themes));
        }
        if !self.terminology.is_empty() {
            configuration.insert(
                "terminology".into(),
                Value::Object(
                    self.terminology
                        .iter()
                        .map(|(k, v)| ((*k).to_owned(), json!(v)))
                        .collect(),
                ),
            );
        }
        if let Some(symbols) = self.metadata_symbols {
            configuration.insert("metadataSymbols".into(), json!(symbols));
        }
        if let Some(default) = &self.default_view {
            configuration.insert("defaultView".into(), json!(default));
        }
        if !self.view_properties.is_empty() {
            configuration.insert(
                "properties".into(),
                super::views::properties_json(&self.view_properties),
            );
        }
        workspace.insert(
            "views".into(),
            json!({
                "systemLandscapeViews": of(ViewKind::SystemLandscape),
                "systemContextViews": of(ViewKind::SystemContext),
                "containerViews": of(ViewKind::Container),
                "componentViews": of(ViewKind::Component),
                "dynamicViews": of(ViewKind::Dynamic),
                "deploymentViews": of(ViewKind::Deployment),
                "customViews": of(ViewKind::Custom),
                "filteredViews": filtered,
                "imageViews": images,
                "configuration": Value::Object(configuration),
            }),
        );
        Value::Object(workspace)
    }
}

/// Sets `name` to `value` in `pairs`, where it is, or at the end.
fn set_pair(pairs: &mut Vec<(String, String)>, name: &str, value: &str) {
    match pairs.iter_mut().find(|(n, _)| n == name) {
        Some(p) => p.1 = value.to_owned(),
        None => pairs.push((name.to_owned(), value.to_owned())),
    }
}
