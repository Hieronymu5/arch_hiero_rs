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
}

/// Sets `name` to `value` in `pairs`, where it is, or at the end.
fn set_pair(pairs: &mut Vec<(String, String)>, name: &str, value: &str) {
    match pairs.iter_mut().find(|(n, _)| n == name) {
        Some(p) => p.1 = value.to_owned(),
        None => pairs.push((name.to_owned(), value.to_owned())),
    }
}

mod deployment;
mod dispatch;
mod elements;
mod expressions;
mod identifiers;
mod lines;
mod relationships;
mod result;
mod styles;
mod views;
mod workspace;
