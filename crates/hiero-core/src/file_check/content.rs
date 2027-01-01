//! Checking a diagram's elements and arrows.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use serde_json::Value;

use super::Object;
use super::fields::{
    ARROW_ROUTING_FIELDS, description, field, first_unknown, name, required_number, required_text,
    size,
};
use super::messages::{a, capital_a, is_blank, is_empty, left_out, missing, must_be, one_of};
use crate::engine::DiagramType;
use crate::model::KindInfo;

/// A kind as written in files, such as "load-balancer".
fn kind_name<K: Serialize>(kind: &K) -> String {
    serde_json::to_value(kind)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// Where a message points for an element: its name, or else its id.
pub(super) fn element_prefix(object: Option<&Object>) -> String {
    let text = |key: &str| {
        object
            .and_then(|o| o.get(key))
            .and_then(Value::as_str)
            .filter(|s| !is_blank(s))
    };
    match (text("label"), text("id")) {
        (Some(label), _) => format!("“{label}”"),
        (None, Some(id)) => format!("The element {id}"),
        (None, None) => "An element".into(),
    }
}

/// An element that passed its own checks.
struct Checked<'a, K: 'static> {
    object: &'a Object,
    id: &'a str,
    label: &'a str,
    info: &'static KindInfo<K>,
    prefix: String,
}

/// Checks a diagram's elements and arrows (checks 16 to 32), as in a file or on the clipboard.
pub fn check_content<T: DiagramType>(
    elements: &[Value],
    connections: &[Value],
) -> Result<(), String> {
    check_content_of::<T>(elements, connections, None)
}

/// Checks elements and arrows as `check_content` does, of a diagram of `subtype`, which can
/// allow more, such as a dynamic C4 diagram's repeated steps.
pub fn check_content_of<T: DiagramType>(
    elements: &[Value],
    connections: &[Value],
    subtype: Option<&str>,
) -> Result<(), String> {
    // 16 to 23. Each element on its own.
    let kinds: Vec<(String, &'static KindInfo<T::Kind>)> = T::kinds()
        .into_iter()
        .map(|info| (kind_name(&info.kind), info))
        .collect();
    let checked = elements
        .iter()
        .map(|value| check_element::<T>(value, &kinds))
        .collect::<Result<Vec<_>, _>>()?;

    // 24. Unique ids.
    let mut ids = BTreeSet::new();
    for element in &checked {
        if !ids.insert(element.id) {
            return Err(format!("The id {} is used twice.", element.id));
        }
    }

    // 25. Containers.
    let by_id: BTreeMap<&str, &Checked<T::Kind>> = checked.iter().map(|e| (e.id, e)).collect();
    for element in &checked {
        check_parent::<T>(element, &by_id)?;
    }

    // 26 to 32. Each arrow.
    let mut pairs = BTreeSet::new();
    // Each arrow's ends, for one that ends on another.
    let arrows: BTreeMap<&str, (&str, &str)> = connections
        .iter()
        .filter_map(|c| {
            let text = |key: &str| c.get(key).and_then(Value::as_str);
            Some((text("id")?, (text("sourceId")?, text("targetId")?)))
        })
        .collect();
    for value in connections {
        check_arrow::<T>(value, &by_id, &arrows, &mut ids, &mut pairs, subtype)?;
    }
    Ok(())
}

fn check_element<'a, T: DiagramType>(
    value: &'a Value,
    kinds: &[(String, &'static KindInfo<T::Kind>)],
) -> Result<Checked<'a, T::Kind>, String> {
    let prefix = element_prefix(value.as_object());
    let at = |message: String| format!("{prefix}: {message}");
    // 16.
    let object = value
        .as_object()
        .ok_or_else(|| "An element must be an object.".to_owned())?;
    // 17 to 19.
    let id = required_text(object, "id").map_err(at)?;
    let kind_names: Vec<&str> = kinds.iter().map(|(name, _)| name.as_str()).collect();
    let info = match object.get("kind") {
        None => return Err(at(missing("kind"))),
        // Read as loading reads it, so a kind's former name, kept as an alias, counts too.
        Some(kind) => serde_json::from_value::<T::Kind>(kind.clone())
            .ok()
            .and_then(|kind| kinds.iter().find(|(_, info)| info.kind == kind))
            .map(|(_, info)| *info)
            .ok_or_else(|| at(one_of("kind", &kind_names)))?,
    };
    name(object, "label").map_err(at)?;
    let label = object["label"].as_str().unwrap_or_default();
    // 20 and 21.
    required_number(object, "x").map_err(at)?;
    required_number(object, "y").map_err(at)?;
    size(object, "width").map_err(at)?;
    size(object, "height").map_err(at)?;
    if let Some(parent) = object.get("parentId") {
        if is_empty(parent) {
            return Err(at(left_out("parentId")));
        }
        if !parent.is_string() {
            return Err(at(must_be("parentId", "text")));
        }
    }
    // The diagram the element opens (beyond the prototype).
    if let Some(sub) = object.get("subDiagramId") {
        if is_empty(sub) {
            return Err(at(left_out("subDiagramId")));
        }
        if !sub.is_string() {
            return Err(at(must_be("subDiagramId", "text")));
        }
    }
    // Which tags it's in; whether they're the diagram's is checked with the diagram.
    if let Some(tags) = object.get("tags") {
        if is_empty(tags) {
            return Err(at(left_out("tags")));
        }
        let list = tags
            .as_array()
            .ok_or_else(|| at(must_be("tags", "a list")))?;
        if !list.iter().all(Value::is_string) {
            return Err(at(must_be("tags", "a list of text")));
        }
    }
    // 22.
    let fields = T::file_fields(info.kind);
    let more = T::more_file_fields(info.kind, object);
    let allowed = |k: &str| {
        matches!(
            k,
            "id" | "kind"
                | "label"
                | "x"
                | "y"
                | "width"
                | "height"
                | "parentId"
                | "subDiagramId"
                | "tags"
        ) || (info.has_description && k == "description")
            || fields.iter().chain(more).any(|f| f.key == k)
            || T::element_checked_keys(info.kind).contains(&k)
    };
    if let Some(key) = first_unknown(object, allowed) {
        return Err(at(format!("“{key}” isn’t a field {} has.", a(info.label))));
    }
    // The type's own, such as a C4 element's Structurizr details and look.
    T::check_file_element(info.kind, object, &prefix)?;
    for f in more {
        field(object, f).map_err(at)?;
    }
    // 23.
    if info.has_description {
        description(object, T::DESCRIPTION.max, T::DESCRIPTION.max_lines).map_err(at)?;
    }
    for f in fields {
        field(object, f).map_err(at)?;
    }
    Ok(Checked {
        object,
        id,
        label,
        info,
        prefix,
    })
}

fn check_parent<T: DiagramType>(
    element: &Checked<T::Kind>,
    by_id: &BTreeMap<&str, &Checked<T::Kind>>,
) -> Result<(), String> {
    let Some(parent_id) = element.object.get("parentId").and_then(Value::as_str) else {
        return Ok(());
    };
    let at = |message: String| format!("{}: {message}", element.prefix);
    let parent = by_id
        .get(parent_id)
        .ok_or_else(|| at(format!("The parent {parent_id} isn’t in the diagram.")))?;
    // Follow the parents up: reaching this element again means it's inside itself.
    let mut seen = BTreeSet::from([element.id]);
    let mut up = Some(parent_id);
    while let Some(id) = up {
        if !seen.insert(id) {
            return Err(at("It can’t be inside itself.".into()));
        }
        up = by_id
            .get(id)
            .and_then(|e| e.object.get("parentId"))
            .and_then(Value::as_str);
    }
    if !parent.info.can_contain.contains(&element.info.kind) {
        return Err(at(format!(
            "{} can’t hold {}.",
            capital_a(parent.info.label),
            a(element.info.label)
        )));
    }
    // What the type has against it, such as a component holding a component that isn't a
    // database or storage.
    if let Ok(child) =
        serde_json::from_value::<crate::engine::El<T>>(Value::Object(element.object.clone()))
        && let Some(problem) = T::hold_problem(parent.info, crate::engine::Child::Element(&child))
    {
        return Err(at(problem));
    }
    Ok(())
}

fn check_arrow<'a, T: DiagramType>(
    value: &'a Value,
    by_id: &BTreeMap<&str, &Checked<T::Kind>>,
    arrows: &BTreeMap<&str, (&str, &str)>,
    ids: &mut BTreeSet<&'a str>,
    pairs: &mut BTreeSet<(&'a str, &'a str)>,
    subtype: Option<&str>,
) -> Result<(), String> {
    let object = value.as_object();
    let text = |key: &str| {
        object
            .and_then(|o| o.get(key))
            .and_then(Value::as_str)
            .filter(|s| !is_blank(s))
    };
    let ends = text("sourceId")
        .and_then(|s| by_id.get(s))
        .zip(text("targetId").and_then(|t| by_id.get(t)));
    let noun = T::ID.arrow_noun();
    let arrow = noun.one;
    let prefix = match (ends, text("id")) {
        (Some((source, target)), _) => {
            format!("The {arrow} from “{}” to “{}”", source.label, target.label)
        }
        (None, Some(id)) => format!("The {arrow} {id}"),
        (None, None) => noun.with_capital_article(),
    };
    let at = |message: String| format!("{prefix}: {message}");
    // 26.
    let object = object.ok_or_else(|| format!("{prefix} must be an object."))?;
    let id = required_text(object, "id").map_err(at)?;
    if !ids.insert(id) {
        return Err(format!("The id {id} is used twice."));
    }
    let source_id = required_text(object, "sourceId").map_err(at)?;
    let target_id = required_text(object, "targetId").map_err(at)?;
    // An end on another arrow, where the type allows it: one between two elements, and not
    // to or from the element at its other end.
    let on_arrow = |end: &str, other: &str| {
        T::ARROWS_ON_ARROWS
            && !by_id.contains_key(end)
            && by_id.contains_key(other)
            && arrows.get(end).is_some_and(|(s, t)| {
                by_id.contains_key(s) && by_id.contains_key(t) && *s != other && *t != other
            })
    };
    if on_arrow(source_id, target_id) || on_arrow(target_id, source_id) {
        if !pairs.insert((source_id, target_id)) && !T::repeated_arrows(subtype) {
            return Err(at(format!(
                "There’s already {} from {source_id} to {target_id}.",
                noun.with_article()
            )));
        }
        return check_arrow_fields::<T>(object, None, subtype, &prefix, at);
    }
    // 27.
    for end in [source_id, target_id] {
        if !by_id.contains_key(end) {
            return Err(at(format!("There’s no element with id {end}.")));
        }
    }
    let (source, target) = (by_id[source_id], by_id[target_id]);
    // 28 to 30.
    if source_id == target_id && !T::SELF_ARROWS {
        return Err(at(format!(
            "{} can’t point to the element it starts from.",
            noun.with_capital_article()
        )));
    }
    if !source.info.connects_to.contains(&target.info.kind) {
        return Err(at(format!(
            "{} can’t have {} to {}.",
            capital_a(source.info.label),
            noun.with_article(),
            a(target.info.label)
        )));
    }
    if let Some(problem) = T::arrow_problem(
        (source_id, source.info.kind),
        (target_id, target.info.kind),
        &mut pairs.iter().copied(),
    ) {
        return Err(at(problem.to_owned()));
    }
    if !pairs.insert((source_id, target_id)) && !T::repeated_arrows(subtype) {
        return Err(at(format!(
            "There’s already {} from “{}” to “{}”.",
            noun.with_article(),
            source.label,
            target.label
        )));
    }
    // Which tags it's in, where tags hold arrows; whether they're the diagram's is checked
    // with the diagram.
    if T::ID.tags_hold_arrows()
        && let Some(tags) = object.get("tags")
    {
        if is_empty(tags) {
            return Err(at(left_out("tags")));
        }
        let list = tags
            .as_array()
            .ok_or_else(|| at(must_be("tags", "a list")))?;
        if !list.iter().all(Value::is_string) {
            return Err(at(must_be("tags", "a list of text")));
        }
    }
    let ends = Some((source.info.kind, target.info.kind));
    check_arrow_fields::<T>(object, ends, subtype, &prefix, at)
}

/// Checks an arrow's fields: only those it has (31), the type's own checks, what its ends allow,
/// and each field's rule (32). `ends` are its ends' kinds, unset for one on another arrow.
fn check_arrow_fields<T: DiagramType>(
    object: &Object,
    ends: Option<(T::Kind, T::Kind)>,
    subtype: Option<&str>,
    prefix: &str,
    at: impl Fn(String) -> String,
) -> Result<(), String> {
    let noun = T::ID.arrow_noun();
    // 31.
    let allowed = |k: &str| {
        matches!(k, "id" | "sourceId" | "targetId")
            || (T::ID.tags_hold_arrows() && k == "tags")
            || T::ARROW_FIELDS.iter().any(|f| f.key == k)
            || T::ARROW_CHECKED_KEYS.contains(&k)
            || (T::HAS_ARROW_ROUTING
                && (ARROW_ROUTING_FIELDS.iter().any(|f| f.key == k)
                    // A line's bend, from a prototype build before its corners (`vertices`),
                    // which hold its shape: ignored.
                    || k == "bend"))
    };
    if let Some(key) = first_unknown(object, allowed) {
        return Err(at(format!(
            "“{key}” isn’t a field {} has.",
            noun.with_article()
        )));
    }
    // The type's own, such as a C4 relationship's Structurizr details and order.
    T::check_file_arrow(object, subtype, prefix)?;
    T::check_arrow_ends(object, ends).map_err(&at)?;
    // 32.
    for f in T::ARROW_FIELDS {
        field(object, f).map_err(&at)?;
    }
    if T::HAS_ARROW_ROUTING {
        for f in ARROW_ROUTING_FIELDS {
            field(object, f).map_err(&at)?;
        }
    }
    Ok(())
}
