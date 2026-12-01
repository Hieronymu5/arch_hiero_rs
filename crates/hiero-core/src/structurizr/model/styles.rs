//! Changes to a workspace's styles, which Structurizr keeps for the whole workspace by tag: each
//! element, or relationship, takes the styles of its tags, a later tag's over an earlier's. Each
//! gives a new workspace, the same as before when nothing changed. Also the default styles a
//! C4 model can load.

use crate::palette::{BLUE, FillColors, GREEN, GREY, ORANGE, RED, YELLOW};
use crate::structurizr::Workspace;
use crate::structurizr::index::index_model;
use crate::structurizr::workspace::{ColorScheme, ElementStyle, RelationshipStyle, Shape};

/// Which style: its tag, and the colour scheme it's only for, if it's only for one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StyleKey {
    pub tag: String,
    pub color_scheme: Option<ColorScheme>,
}

impl StyleKey {
    pub fn tag(tag: &str) -> Self {
        Self {
            tag: tag.to_owned(),
            color_scheme: None,
        }
    }
}

/// The workspace's element styles, in order.
pub fn element_styles(workspace: &Workspace) -> Vec<ElementStyle> {
    workspace
        .views
        .as_ref()
        .and_then(|v| v.configuration.as_ref())
        .and_then(|c| c.styles.as_ref())
        .and_then(|s| s.elements.clone())
        .unwrap_or_default()
}

/// The workspace's relationship styles, in order.
pub fn relationship_styles(workspace: &Workspace) -> Vec<RelationshipStyle> {
    workspace
        .views
        .as_ref()
        .and_then(|v| v.configuration.as_ref())
        .and_then(|c| c.styles.as_ref())
        .and_then(|s| s.relationships.clone())
        .unwrap_or_default()
}

/// `workspace` with the element style with `key` as `style`, in its place, or added after the
/// rest when there's none yet; or without it when `style` is `None`.
pub fn with_element_style(
    workspace: &Workspace,
    key: &StyleKey,
    style: Option<ElementStyle>,
) -> Workspace {
    let mut styles = element_styles(workspace);
    let at = styles
        .iter()
        .position(|s| s.tag == key.tag && s.color_scheme == key.color_scheme);
    match (at, style) {
        (None, None) => return workspace.clone(),
        (None, Some(style)) => styles.push(style),
        (Some(at), Some(style)) if styles[at] == style => return workspace.clone(),
        (Some(at), Some(style)) => styles[at] = style,
        (Some(at), None) => {
            styles.remove(at);
        }
    }
    let mut next = workspace.clone();
    next.views
        .get_or_insert_with(Default::default)
        .configuration
        .get_or_insert_with(Default::default)
        .styles
        .get_or_insert_with(Default::default)
        .elements = Some(styles);
    next
}

/// `workspace` with the relationship style with `key` as `style`, in its place, or added after
/// the rest when there's none yet; or without it when `style` is `None`.
pub fn with_relationship_style(
    workspace: &Workspace,
    key: &StyleKey,
    style: Option<RelationshipStyle>,
) -> Workspace {
    let mut styles = relationship_styles(workspace);
    let at = styles
        .iter()
        .position(|s| s.tag == key.tag && s.color_scheme == key.color_scheme);
    match (at, style) {
        (None, None) => return workspace.clone(),
        (None, Some(style)) => styles.push(style),
        (Some(at), Some(style)) if styles[at] == style => return workspace.clone(),
        (Some(at), Some(style)) => styles[at] = style,
        (Some(at), None) => {
            styles.remove(at);
        }
    }
    let mut next = workspace.clone();
    next.views
        .get_or_insert_with(Default::default)
        .configuration
        .get_or_insert_with(Default::default)
        .styles
        .get_or_insert_with(Default::default)
        .relationships = Some(styles);
    next
}

/// The tags the model's elements have, or its relationships with `relationships`, each once,
/// in the order first found: the built-in ones, such as "Element" and "Container", too.
pub fn tags_in_use(workspace: &Workspace, relationships: bool) -> Vec<String> {
    let index = index_model(workspace);
    let mut tags: Vec<String> = Vec::new();
    let all: Vec<&Vec<String>> = if relationships {
        index.relationships().iter().map(|r| &r.tags).collect()
    } else {
        index.elements().iter().map(|e| &e.tags).collect()
    };
    for tag in all.into_iter().flatten() {
        if !tags.contains(tag) {
            tags.push(tag.clone());
        }
    }
    tags
}

/// How many of the model's elements, or its relationships with `relationships`, have `tag`.
pub fn tagged_count(workspace: &Workspace, relationships: bool, tag: &str) -> usize {
    let index = index_model(workspace);
    if relationships {
        index
            .relationships()
            .iter()
            .filter(|r| r.tags.iter().any(|t| t == tag))
            .count()
    } else {
        index
            .elements()
            .iter()
            .filter(|e| e.tags.iter().any(|t| t == tag))
            .count()
    }
}

/// A tag for styling element `id` alone: its name, when nothing in the model has that tag yet,
/// or else its name and id, such as "Web 12".
pub fn own_tag(workspace: &Workspace, id: &str) -> String {
    let index = index_model(workspace);
    let name = index
        .element(id)
        .map_or_else(|| id.to_owned(), |e| e.name.clone());
    let taken = tags_in_use(workspace, false)
        .into_iter()
        .chain(tags_in_use(workspace, true))
        .any(|t| t == name);
    if taken { format!("{name} {id}") } else { name }
}

fn shaped(tag: &str, shape: Shape) -> ElementStyle {
    ElementStyle {
        tag: tag.to_owned(),
        shape: Some(shape),
        ..ElementStyle::default()
    }
}

fn colored(tag: &str, colors: FillColors) -> ElementStyle {
    ElementStyle {
        tag: tag.to_owned(),
        background: Some(colors.fill.to_owned()),
        stroke: Some(colors.border.to_owned()),
        color: Some(C4_LINES.to_owned()),
        ..ElementStyle::default()
    }
}

/// The colour of a C4 diagram's lines and text.
const C4_LINES: &str = "#1e1e1e";

/// Default element styles for the C4 model's elements, typical containers, other shapes, and
/// colours.
pub fn default_element_styles() -> Vec<ElementStyle> {
    vec![
        shaped("Person", Shape::Person),
        shaped("Software System", Shape::RoundedBox),
        shaped("Container", Shape::RoundedBox),
        shaped("Component", Shape::Component),
        shaped("Database", Shape::Cylinder),
        shaped("Store", Shape::Bucket),
        shaped("Storage", Shape::Bucket),
        shaped("Queue", Shape::Pipe),
        shaped("Topic", Shape::Pipe),
        shaped("Web Browser", Shape::WebBrowser),
        shaped("Static Content", Shape::Folder),
        shaped("Backend", Shape::Terminal),
        shaped("Mobile Device", Shape::MobileDevicePortrait),
        shaped("Mobile Device Landscape", Shape::MobileDeviceLandscape),
        shaped("Terminal", Shape::Terminal),
        shaped("Shell", Shape::Shell),
        shaped("Window", Shape::Window),
        shaped("Folder", Shape::Folder),
        shaped("Service", Shape::Hexagon),
        shaped("Bot", Shape::Robot),
        shaped("Decision", Shape::Diamond),
        colored("Blue", BLUE),
        colored("Red", RED),
        colored("Green", GREEN),
        colored("Orange", ORANGE),
        colored("Yellow", YELLOW),
        colored("Grey", GREY),
    ]
}

/// `workspace` with each default element style it hasn't one for the tag of, after its own,
/// which stay as they are.
pub fn with_default_element_styles(workspace: &Workspace) -> Workspace {
    let existing = element_styles(workspace);
    let missing: Vec<ElementStyle> = default_element_styles()
        .into_iter()
        .filter(|d| !existing.iter().any(|s| s.tag == d.tag))
        .collect();
    if missing.is_empty() {
        return workspace.clone();
    }
    let mut next = workspace.clone();
    let mut styles = existing;
    styles.extend(missing);
    next.views
        .get_or_insert_with(Default::default)
        .configuration
        .get_or_insert_with(Default::default)
        .styles
        .get_or_insert_with(Default::default)
        .elements = Some(styles);
    next
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_changes_and_removes_styles_by_tag() {
        let w = Workspace::default();
        let key = StyleKey::tag("Database");
        let with = with_element_style(&w, &key, Some(shaped("Database", Shape::Cylinder)));
        assert_eq!(element_styles(&with).len(), 1);
        assert_eq!(
            with_element_style(&with, &key, Some(shaped("Database", Shape::Cylinder))),
            with
        );
        let without = with_element_style(&with, &key, None);
        assert!(element_styles(&without).is_empty());
        let defaults = with_default_element_styles(&with);
        assert_eq!(
            element_styles(&defaults).len(),
            default_element_styles().len()
        );
        assert_eq!(element_styles(&defaults)[0].tag, "Database");
    }
}
