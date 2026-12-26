//! Reading, adding, editing, and reconnecting relationships in a model.

use std::collections::{BTreeSet, HashMap, HashSet};

use serde_json::{Map, Value, json};

use super::super::views::{
    deployment_groups_of, environment_in, is_deployment_type, same_deployment_groups,
};
use super::super::walk::{each_relationship_mut, views_mut};
use super::super::{from_stored, to_stored};
use super::{
    Details, Ids, RELATIONSHIP_TAGS, VIEW_LISTS, add_relationships, details_of, is_instance,
    relationships_in_views, split_tags, text, trimmed, without_items,
};
use crate::Workspace;
use crate::index::{ModelIndex, ModelType, index_model};
use crate::workspace::{InteractionStyle, built_in_tags};

/// What can be changed about a relationship besides its Structurizr details.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelationshipFields {
    pub description: Option<String>,
    pub technology: Option<String>,
    pub interaction_style: InteractionStyle,
}

/// A relationship of the model, as its properties show it, with the names of what it joins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelationshipInModel {
    pub source_id: String,
    pub destination_id: String,
    pub source_name: String,
    pub destination_name: String,
    pub fields: RelationshipFields,
    pub details: Details,
}

/// The relationship `id` of `workspace`, as its properties show it.
pub fn relationship_in(workspace: &Workspace, id: &str) -> Option<RelationshipInModel> {
    let index = index_model(workspace);
    let entry = index.relationship(id)?;
    let r = &entry.relationship;
    let name_of = |e: &str| {
        index
            .element(e)
            .map_or_else(|| e.to_owned(), |x| x.name.clone())
    };
    let style = r.interaction_style.unwrap_or(
        if entry.tags.iter().any(|t| t == built_in_tags::ASYNCHRONOUS) {
            InteractionStyle::Asynchronous
        } else {
            InteractionStyle::Synchronous
        },
    );
    let value = serde_json::to_value(r).unwrap_or_default();
    Some(RelationshipInModel {
        source_id: r.source_id.clone(),
        destination_id: r.destination_id.clone(),
        source_name: name_of(&r.source_id),
        destination_name: name_of(&r.destination_id),
        fields: RelationshipFields {
            description: trimmed(r.description.as_deref()),
            technology: trimmed(r.technology.as_deref()),
            interaction_style: style,
        },
        details: details_of(value.as_object().unwrap_or(&Map::new())),
    })
}

/// The relationships copied from `id`, and those copied from them, on and on.
fn copies_of(index: &ModelIndex, id: &str) -> HashSet<String> {
    let mut linked: HashSet<String> = HashSet::from([id.to_owned()]);
    let mut added = true;
    while added {
        added = false;
        for r in index.relationships() {
            let r = &r.relationship;
            if let Some(l) = &r.linked_relationship_id
                && linked.contains(l)
                && linked.insert(r.item.id.clone())
            {
                added = true;
            }
        }
    }
    linked
}

/// `workspace` with relationship `id`'s fields as `fields`, each left out when blank. Those
/// copied from it, on and on, take its description and technology too.
pub fn with_relationship_fields(
    workspace: &Workspace,
    id: &str,
    fields: &RelationshipFields,
) -> Workspace {
    let index = index_model(workspace);
    let linked = copies_of(&index, id);
    let description = trimmed(fields.description.as_deref());
    let technology = trimmed(fields.technology.as_deref());
    let asynchronous = fields.interaction_style == InteractionStyle::Asynchronous;
    let mut value = to_stored(workspace);
    each_relationship_mut(&mut value, &mut |r| {
        let rid = text(r, "id").unwrap_or_default().to_owned();
        if !linked.contains(&rid) {
            return;
        }
        r.remove("description");
        r.remove("technology");
        if let Some(d) = &description {
            r.insert("description".into(), json!(d));
        }
        if let Some(t) = &technology {
            r.insert("technology".into(), json!(t));
        }
        if rid == id {
            // The built-in tag that says which it is, in place of the other.
            let swapped: Vec<String> = split_tags(text(r, "tags"))
                .into_iter()
                .map(|t| {
                    if t == built_in_tags::SYNCHRONOUS || t == built_in_tags::ASYNCHRONOUS {
                        if asynchronous {
                            built_in_tags::ASYNCHRONOUS.to_owned()
                        } else {
                            built_in_tags::SYNCHRONOUS.to_owned()
                        }
                    } else {
                        t
                    }
                })
                .collect();
            if !swapped.is_empty() {
                r.insert("tags".into(), json!(swapped.join(",")));
            }
            r.insert(
                "interactionStyle".into(),
                json!(fields.interaction_style.as_str()),
            );
        }
    });
    from_stored(Some(&value))
}

/// Whether Structurizr allows a relationship from an element of type `source` to one of type
/// `destination`. Relationships between deployed instances, or between a deployment node and
/// an instance, aren't allowed: those between instances come from the model's relationships
/// between what they're instances of.
pub const fn can_relate(source: ModelType, destination: ModelType) -> bool {
    matches!(source, ModelType::CustomElement)
        || matches!(destination, ModelType::CustomElement)
        || (source.is_static() && destination.is_static())
        || (matches!(source, ModelType::DeploymentNode)
            && matches!(
                destination,
                ModelType::DeploymentNode | ModelType::InfrastructureNode
            ))
        || (matches!(source, ModelType::InfrastructureNode) && is_deployment_type(destination))
        || (is_instance(source) && matches!(destination, ModelType::InfrastructureNode))
}

fn is_inside(index: &ModelIndex, inner: &str, outer: &str) -> bool {
    let mut at = index.element(inner);
    while let Some(entry) = at {
        if entry.parent_id.as_deref() == Some(outer) {
            return true;
        }
        at = entry.parent_id.as_deref().and_then(|p| index.element(p));
    }
    false
}

fn lineage(index: &ModelIndex, id: &str) -> Vec<String> {
    let mut ids = Vec::new();
    let mut at = index.element(id);
    while let Some(entry) = at {
        ids.push(entry.id.clone());
        at = entry.parent_id.as_deref().and_then(|p| index.element(p));
    }
    ids
}

/// `workspace` with a new relationship from `source` to `destination`, with its id, or why
/// there can't be one: either end isn't in the model, both are the same, one is inside the
/// other, Structurizr doesn't allow one between their types or across environments, or
/// there's one between them already without a description, as Structurizr allows only one
/// with each description.
///
/// One between static elements also adds the relationships it implies between what they're
/// in, as Structurizr's default strategy does, and copies each onto the instances deployed of
/// its ends in the same environment and deployment group; each new one is included in the
/// stored views that hold both its ends.
pub fn with_new_relationship(
    workspace: &Workspace,
    source: &str,
    destination: &str,
    description: Option<&str>,
) -> Result<(Workspace, String), String> {
    let index = index_model(workspace);
    let description = trimmed(description);
    if let Some(problem) =
        relationship_problem(&index, source, destination, description.as_deref(), None)
    {
        return Err(problem);
    }
    let mut ids = Ids::of(workspace);
    let id = ids.take();
    let mut relationship = json!({
        "id": id,
        "sourceId": source,
        "destinationId": destination,
        "tags": RELATIONSHIP_TAGS,
    });
    if let Some(text) = &description {
        relationship["description"] = json!(text);
    }
    Ok((insert_relationship(workspace, relationship, ids), id))
}

/// Why there can't be a relationship from `source` to `destination` described as
/// `description`, or None when there can; `moving` names one being reconnected there, which
/// with its copies doesn't count as one already between them.
fn relationship_problem(
    index: &ModelIndex,
    source: &str,
    destination: &str,
    description: Option<&str>,
    moving: Option<&str>,
) -> Option<String> {
    let (Some(s), Some(d)) = (index.element(source), index.element(destination)) else {
        return Some("Relationships join elements of the model.".into());
    };
    if source == destination {
        return Some("An element can’t have a relationship with itself.".into());
    }
    if is_inside(index, source, destination) || is_inside(index, destination, source) {
        return Some(format!(
            "{} and {} can’t have a relationship, as one is inside the other.",
            s.name, d.name
        ));
    }
    if is_instance(s.model_type) && is_instance(d.model_type) {
        return Some(if s.instance_of == d.instance_of {
            format!(
                "Instances of {} can’t have a relationship with each other.",
                s.name
            )
        } else if moving.is_some() {
            "Relationships between deployed instances come from the model: reconnect the relationship in the model instead."
                .into()
        } else {
            format!(
                "Relationships between deployed instances come from the model: add a relationship from {} to {} in the model instead.",
                s.name, d.name
            )
        });
    }
    if (s.model_type == ModelType::DeploymentNode && is_instance(d.model_type))
        || (is_instance(s.model_type) && d.model_type == ModelType::DeploymentNode)
    {
        return Some(
            "A deployment node can’t have a relationship with a deployed instance.".into(),
        );
    }
    if !can_relate(s.model_type, d.model_type) {
        return Some(
            "A deployed element can only have relationships with other deployed elements in the same environment."
                .into(),
        );
    }
    if is_deployment_type(s.model_type)
        && is_deployment_type(d.model_type)
        && environment_in(index, source) != environment_in(index, destination)
    {
        return Some(
            "Deployed elements in different environments can’t have a relationship.".into(),
        );
    }
    let description = trimmed(description);
    let already = index.relationships().iter().any(|r| {
        let r = &r.relationship;
        moving.is_none_or(|m| r.item.id != m && r.linked_relationship_id.as_deref() != Some(m))
            && r.source_id == source
            && r.destination_id == destination
            && trimmed(r.description.as_deref()) == description
    });
    if !already {
        return None;
    }
    Some(match &description {
        None if moving.is_none() => format!(
            "There’s already a relationship from {} to {} without a description: describe it, then draw another.",
            s.name, d.name
        ),
        None => format!(
            "There’s already a relationship from {} to {}.",
            s.name, d.name
        ),
        Some(text) => format!(
            "There’s already a relationship from {} to {} described as “{text}”.",
            s.name, d.name
        ),
    })
}

/// `workspace` with the relationship `relationship` (its stored JSON, with its id) added to
/// its source, with the relationships it implies between what its ends are in, as
/// Structurizr's default strategy does, and its copies onto the instances deployed of its ends
/// in the same environment and deployment group, their ids from `ids`; each is included in the
/// stored views that hold both its ends.
fn insert_relationship(workspace: &Workspace, relationship: Value, mut ids: Ids) -> Workspace {
    let index = index_model(workspace);
    let text_of = |key: &str| relationship[key].as_str().unwrap_or_default().to_owned();
    let (id, source, destination) = (text_of("id"), text_of("sourceId"), text_of("destinationId"));
    let (source, destination) = (source.as_str(), destination.as_str());
    ids.taken.insert(id.clone());
    let description = trimmed(relationship["description"].as_str());
    let (Some(s), Some(d)) = (index.element(source), index.element(destination)) else {
        return workspace.clone();
    };
    let mut added: Vec<Value> = vec![relationship.clone()];
    if s.model_type.is_static() && d.model_type.is_static() {
        let existing: Vec<&crate::workspace::Relationship> = index
            .relationships()
            .iter()
            .map(|r| &r.relationship)
            .collect();
        let mut pairs: HashSet<(String, String)> = existing
            .iter()
            .map(|r| (r.source_id.clone(), r.destination_id.clone()))
            .collect();
        pairs.insert((source.to_owned(), destination.to_owned()));
        let sources = lineage(&index, source);
        let destinations = lineage(&index, destination);
        let mut statics: Vec<Value> = vec![relationship];
        for src in &sources {
            for dst in &destinations {
                if destinations.contains(src)
                    || sources.contains(dst)
                    || !pairs.insert((src.clone(), dst.clone()))
                {
                    continue;
                }
                let mut implied = json!({
                    "id": ids.take(),
                    "sourceId": src,
                    "destinationId": dst,
                    "tags": RELATIONSHIP_TAGS,
                    "linkedRelationshipId": id,
                });
                if let Some(text) = &description {
                    implied["description"] = json!(text);
                }
                added.push(implied.clone());
                statics.push(implied);
            }
        }
        // Each new one copied onto the instances deployed of its ends.
        struct Deployed {
            id: String,
            of: String,
            environment: Option<String>,
            groups: BTreeSet<String>,
        }
        let instances: Vec<Deployed> = index
            .elements()
            .iter()
            .filter(|e| is_instance(e.model_type))
            .map(|e| Deployed {
                id: e.id.clone(),
                of: e.instance_of.clone().unwrap_or_default(),
                environment: environment_in(&index, &e.id),
                groups: deployment_groups_of(&index, &e.id),
            })
            .collect();
        let mut described: HashSet<(String, String, String)> = existing
            .iter()
            .map(|r| {
                (
                    r.source_id.clone(),
                    r.destination_id.clone(),
                    r.description.clone().unwrap_or_default(),
                )
            })
            .collect();
        for st in &statics {
            let (ss, sd) = (
                st["sourceId"].as_str().unwrap_or_default(),
                st["destinationId"].as_str().unwrap_or_default(),
            );
            let text = st["description"].as_str().unwrap_or_default();
            for from in instances.iter().filter(|i| i.of == ss) {
                for to in &instances {
                    if to.of != sd
                        || from.id == to.id
                        || from.environment != to.environment
                        || !same_deployment_groups(&from.groups, &to.groups)
                        || !described.insert((from.id.clone(), to.id.clone(), text.to_owned()))
                    {
                        continue;
                    }
                    let mut copy = json!({
                        "id": ids.take(),
                        "sourceId": from.id,
                        "destinationId": to.id,
                        "linkedRelationshipId": st["id"],
                    });
                    if !text.is_empty() {
                        copy["description"] = json!(text);
                    }
                    added.push(copy);
                }
            }
        }
    }
    let mut value = to_stored(workspace);
    add_relationships(&mut value, &added);
    relationships_in_views(&mut value, &added);
    from_stored(Some(&value))
}

/// `workspace` with the relationship `id` moved to join `source` and `destination`, keeping
/// its id, description, technology, tags, properties, and perspectives, and on each view that
/// still shows it, its line style and where its caption is; its corners, drawn for its old
/// ends, are dropped. The relationships it implied and its copies on instances are made again
/// for its new ends. Unchanged when its ends are already those; or why it can't be moved: it's
/// gone, it's implied from or copied off another, or a new one between those ends couldn't be
/// drawn.
pub fn with_reconnected_relationship(
    workspace: &Workspace,
    id: &str,
    source: &str,
    destination: &str,
) -> Result<Workspace, String> {
    let index = index_model(workspace);
    let Some(entry) = index.relationship(id) else {
        return Err("This relationship is no longer in the model.".into());
    };
    let current = &entry.relationship;
    if current.linked_relationship_id.is_some() {
        return Err(
            "This relationship is implied from a child element: reconnect the relationship between the child elements instead."
                .into(),
        );
    }
    if current.source_id == source && current.destination_id == destination {
        return Ok(workspace.clone());
    }
    if let Some(problem) = relationship_problem(
        &index,
        source,
        destination,
        current.description.as_deref(),
        Some(id),
    ) {
        return Err(problem);
    }
    let mut moved = serde_json::to_value(current).unwrap_or_default();
    moved["sourceId"] = json!(source);
    moved["destinationId"] = json!(destination);
    // Each view's line style and caption place for it, kept by view key.
    let stored = to_stored(workspace);
    let mut kept: HashMap<String, Map<String, Value>> = HashMap::new();
    for list in VIEW_LISTS.iter().filter(|l| **l != "dynamicViews") {
        for view in stored["views"][*list].as_array().into_iter().flatten() {
            let Some(key) = view["key"].as_str() else {
                continue;
            };
            let line = view["relationships"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|r| r["id"].as_str() == Some(id));
            let prefs: Map<String, Value> = line
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
                .filter(|(k, _)| matches!(k.as_str(), "routing" | "position"))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            if !prefs.is_empty() {
                kept.insert(key.to_owned(), prefs);
            }
        }
    }
    let without = without_items(workspace, &[], &[id.to_owned()]).workspace;
    let ids = Ids::of(&without);
    let next = insert_relationship(&without, moved, ids);
    if kept.is_empty() {
        return Ok(next);
    }
    let mut value = to_stored(&next);
    if value.get("views").is_some() {
        let views = views_mut(&mut value);
        for list in VIEW_LISTS.iter().filter(|l| **l != "dynamicViews") {
            for view in views
                .get_mut(*list)
                .and_then(Value::as_array_mut)
                .into_iter()
                .flatten()
            {
                let Some(prefs) = view["key"].as_str().and_then(|k| kept.get(k)) else {
                    continue;
                };
                for line in view
                    .get_mut("relationships")
                    .and_then(Value::as_array_mut)
                    .into_iter()
                    .flatten()
                    .filter(|r| r["id"].as_str() == Some(id))
                    .filter_map(Value::as_object_mut)
                {
                    line.extend(prefs.clone());
                }
            }
        }
    }
    Ok(from_stored(Some(&value)))
}
