//! Checking a diagram's tags and scenes, and what's in them.

use std::collections::BTreeSet;

use serde_json::Value;

use super::Object;
use super::content::element_prefix;
use super::fields::{first_unknown, required_list, required_text};
use super::messages::{is_empty, left_out, missing, must_be};
use crate::engine::DiagramType;

/// Checks a diagram whose tags hold its arrows, as a sequence diagram's messages: its elements
/// are in none, as they show throughout, and each arrow's tags are the diagram's, each once.
pub(super) fn check_arrow_tags<T: DiagramType>(
    elements: &[Value],
    connections: &[Value],
    tag_ids: &BTreeSet<String>,
) -> Result<(), String> {
    if let Some(element) = elements.iter().find(|e| e.get("tags").is_some()) {
        // Only a sequence diagram's tags hold its arrows.
        return Err(format!(
            "{}: A sequence diagram’s participants aren’t in tags: its messages are.",
            element_prefix(element.as_object())
        ));
    }
    for connection in connections {
        let tags: Vec<&str> = match connection.get("tags").and_then(Value::as_array) {
            Some(tags) => tags.iter().filter_map(Value::as_str).collect(),
            None => continue,
        };
        let id = connection
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or_default();
        tags_known(&tags, tag_ids)
            .map_err(|m| format!("The {} {id}: {m}", T::ID.arrow_noun().one))?;
    }
    Ok(())
}

/// The tags or scenes of a diagram: a list, left out when it's empty.
fn named_list<'a>(diagram: &'a Object, key: &str) -> Result<&'a [Value], String> {
    match diagram.get(key) {
        None => Ok(&[]),
        Some(value) if is_empty(value) => Err(left_out(key)),
        Some(Value::Array(items)) => Ok(items),
        Some(_) => Err(must_be(key, "a list")),
    }
}

/// A tag's or a scene's id and name, as a message names it: "The tag “Name”", or "A tag".
fn id_and_name<'a>(
    item: &'a Value,
    what: &str,
    seen: &mut BTreeSet<&'a str>,
) -> Result<(&'a Object, &'a str, &'a str, String), String> {
    let object = item
        .as_object()
        .ok_or_else(|| format!("A {what} must be an object."))?;
    let where_ = match object.get("name").and_then(Value::as_str) {
        Some(name) => format!("The {what} “{name}”"),
        None => format!("A {what}"),
    };
    let at = |message: String| format!("{where_}: {message}");
    let id = required_text(object, "id").map_err(at)?;
    if !seen.insert(id) {
        return Err(format!("The {what} id {id} is used twice."));
    }
    let name = match object.get("name") {
        None => return Err(at(missing("name"))),
        Some(Value::String(name)) => name.as_str(),
        Some(_) => return Err(at(must_be("name", "text"))),
    };
    Ok((object, id, name, where_))
}

/// Checks a diagram's tags (beyond the prototype's file checks of its time): each with an id
/// used once and a name no other has, ignoring case. Returns their ids.
pub(super) fn check_tags(diagram: &Object) -> Result<BTreeSet<String>, String> {
    let mut ids = BTreeSet::new();
    let mut names = BTreeSet::new();
    for tag in named_list(diagram, "tags")? {
        let (object, _, name, where_) = id_and_name(tag, "tag", &mut ids)?;
        if let Some(problem) = crate::tags::name_problem(name, [], "tag", None) {
            return Err(format!("{where_}: {problem}"));
        }
        if !names.insert(name.trim().to_lowercase()) {
            return Err(format!("There’s already a tag called {}.", name.trim()));
        }
        if let Some(key) = first_unknown(object, |k| matches!(k, "id" | "name")) {
            return Err(format!("{where_}: “{key}” isn’t a field a tag has."));
        }
    }
    Ok(ids.into_iter().map(str::to_owned).collect())
}

/// Checks a diagram's scenes: each with an id used once, a name no other has, ignoring case,
/// and one or more of the diagram's tags, each once.
pub(super) fn check_scenes(diagram: &Object, tag_ids: &BTreeSet<String>) -> Result<(), String> {
    let mut ids = BTreeSet::new();
    let mut named: Vec<(&str, &str)> = Vec::new();
    for scene in named_list(diagram, "scenes")? {
        let (object, id, name, where_) = id_and_name(scene, "scene", &mut ids)?;
        let at = |message: String| format!("{where_}: {message}");
        if let Some(problem) = crate::tags::name_problem(name, named.clone(), "scene", None) {
            return Err(at(problem));
        }
        named.push((id, name));
        let tags = required_list(object, "tags").map_err(at)?;
        if tags.is_empty() {
            return Err(at("A scene must show at least one tag.".into()));
        }
        let tags: Vec<&str> = tags
            .iter()
            .map(Value::as_str)
            .collect::<Option<_>>()
            .ok_or_else(|| at(must_be("tags", "a list of text")))?;
        tags_known(&tags, tag_ids).map_err(at)?;
        if let Some(key) = first_unknown(object, |k| matches!(k, "id" | "name" | "tags")) {
            return Err(at(format!("“{key}” isn’t a field a scene has.")));
        }
    }
    Ok(())
}

/// Checks that `tags` name each tag once, and only the diagram's.
fn tags_known(tags: &[&str], tag_ids: &BTreeSet<String>) -> Result<(), String> {
    if tags.iter().collect::<BTreeSet<_>>().len() != tags.len() {
        return Err("“tags” must name each tag once.".into());
    }
    match tags.iter().find(|t| !tag_ids.contains(**t)) {
        Some(unknown) => Err(format!("The tag {unknown} isn’t one of the diagram’s.")),
        None => Ok(()),
    }
}

/// Checks that each element's tags are the diagram's, each once.
pub(super) fn check_element_tags(
    elements: &[Value],
    tag_ids: &BTreeSet<String>,
) -> Result<(), String> {
    for element in elements {
        let tags: Vec<&str> = match element.get("tags").and_then(Value::as_array) {
            Some(tags) => tags.iter().filter_map(Value::as_str).collect(),
            None => continue,
        };
        tags_known(&tags, tag_ids)
            .map_err(|m| format!("{}: {m}", element_prefix(element.as_object())))?;
    }
    Ok(())
}
