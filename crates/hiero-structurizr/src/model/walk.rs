//! Walks over a workspace's JSON: each element of its model, wherever it is, and each
//! relationship, kept on its source.

use serde_json::{Map, Value};

/// The lists of a deployment node that hold what's deployed on it.
pub const NODE_LISTS: [&str; 4] = [
    "children",
    "infrastructureNodes",
    "softwareSystemInstances",
    "containerInstances",
];

/// What visits what an element holds, calling the function it's given with each.
type Inside = dyn Fn(&mut Map<String, Value>, &mut dyn FnMut(&mut Map<String, Value>));

/// Each element in `list` of `holder`, then those each holds, through `inside`.
fn each_in(
    holder: &mut Map<String, Value>,
    list: &str,
    f: &mut dyn FnMut(&mut Map<String, Value>),
    inside: &Inside,
) {
    if let Some(items) = holder.get_mut(list).and_then(Value::as_array_mut) {
        for item in items {
            if let Some(element) = item.as_object_mut() {
                f(element);
                inside(element, f);
            }
        }
    }
}

fn nothing(_: &mut Map<String, Value>, _: &mut dyn FnMut(&mut Map<String, Value>)) {}

fn in_container(container: &mut Map<String, Value>, f: &mut dyn FnMut(&mut Map<String, Value>)) {
    each_in(container, "components", f, &nothing);
}

fn in_system(system: &mut Map<String, Value>, f: &mut dyn FnMut(&mut Map<String, Value>)) {
    each_in(system, "containers", f, &in_container);
}

fn in_node(node: &mut Map<String, Value>, f: &mut dyn FnMut(&mut Map<String, Value>)) {
    each_in(node, "children", f, &in_node);
    for list in &NODE_LISTS[1..] {
        each_in(node, list, f, &nothing);
    }
}

/// Calls `f` with each element of `workspace`'s model: people, custom elements, systems with
/// their containers and components, and deployment nodes with what's deployed on them.
pub fn each_element_mut(workspace: &mut Value, f: &mut dyn FnMut(&mut Map<String, Value>)) {
    let Some(model) = workspace.get_mut("model").and_then(Value::as_object_mut) else {
        return;
    };
    each_in(model, "people", f, &nothing);
    each_in(model, "customElements", f, &nothing);
    each_in(model, "softwareSystems", f, &in_system);
    each_in(model, "deploymentNodes", f, &in_node);
}

/// Calls `f` with each relationship of `workspace`'s model.
pub fn each_relationship_mut(workspace: &mut Value, f: &mut dyn FnMut(&mut Map<String, Value>)) {
    each_element_mut(workspace, &mut |element| {
        if let Some(relationships) = element
            .get_mut("relationships")
            .and_then(Value::as_array_mut)
        {
            for r in relationships.iter_mut().filter_map(Value::as_object_mut) {
                f(r);
            }
        }
    });
}

/// The lists an element holds others in, whichever kind it is.
const HOLDING: [&str; 6] = [
    "containers",
    "components",
    "children",
    "infrastructureNodes",
    "softwareSystemInstances",
    "containerInstances",
];

/// Where element `id` is in `list`: each list and place down to it.
fn path_in(list: &Value, name: &'static str, id: &str) -> Option<Vec<(&'static str, usize)>> {
    for (at, item) in list.as_array()?.iter().enumerate() {
        if item.get("id").and_then(Value::as_str) == Some(id) {
            return Some(vec![(name, at)]);
        }
        for inner in HOLDING {
            if let Some(mut path) = item.get(inner).and_then(|l| path_in(l, inner, id)) {
                path.insert(0, (name, at));
                return Some(path);
            }
        }
    }
    None
}

/// Where element `id` is in `workspace`'s model: each list and place down to it.
pub fn path_to(workspace: &Value, id: &str) -> Option<Vec<(&'static str, usize)>> {
    let model = workspace.get("model")?;
    [
        "people",
        "customElements",
        "softwareSystems",
        "deploymentNodes",
    ]
    .into_iter()
    .find_map(|list| model.get(list).and_then(|l| path_in(l, list, id)))
}

/// The element `id` of `workspace`'s model, wherever it is.
pub fn element_mut<'a>(workspace: &'a mut Value, id: &str) -> Option<&'a mut Map<String, Value>> {
    let path = path_to(workspace, id)?;
    let mut at = workspace.get_mut("model")?;
    for (list, index) in path {
        at = at.get_mut(list)?.get_mut(index)?;
    }
    at.as_object_mut()
}

/// The element `id` of `workspace`'s model, wherever it is.
pub fn element<'a>(workspace: &'a Value, id: &str) -> Option<&'a Map<String, Value>> {
    let path = path_to(workspace, id)?;
    let mut at = workspace.get("model")?;
    for (list, index) in path {
        at = at.get(list)?.get(index)?;
    }
    at.as_object()
}

/// Takes element `id` out of wherever it is in `workspace`'s model, and gives it.
pub fn take_element(workspace: &mut Value, id: &str) -> Option<Map<String, Value>> {
    let mut path = path_to(workspace, id)?;
    let (list, index) = path.pop()?;
    let mut at = workspace.get_mut("model")?;
    for (l, i) in path {
        at = at.get_mut(l)?.get_mut(i)?;
    }
    let items = at.get_mut(list)?.as_array_mut()?;
    let taken = items.remove(index);
    taken.as_object().cloned()
}

/// `list` of `holder`, made when it has none.
pub fn list_mut<'a>(holder: &'a mut Map<String, Value>, list: &str) -> &'a mut Vec<Value> {
    let value = holder
        .entry(list.to_owned())
        .or_insert_with(|| Value::Array(Vec::new()));
    if !value.is_array() {
        *value = Value::Array(Vec::new());
    }
    value.as_array_mut().expect("made a list above")
}

/// The model of `workspace`, made when it has none.
pub fn model_mut(workspace: &mut Value) -> &mut Map<String, Value> {
    if !workspace.is_object() {
        *workspace = Value::Object(Map::new());
    }
    let object = workspace.as_object_mut().expect("made an object above");
    let model = object
        .entry("model".to_owned())
        .or_insert_with(|| Value::Object(Map::new()));
    if !model.is_object() {
        *model = Value::Object(Map::new());
    }
    model.as_object_mut().expect("made an object above")
}

/// The views of `workspace`, made when it has none.
pub fn views_mut(workspace: &mut Value) -> &mut Map<String, Value> {
    if !workspace.is_object() {
        *workspace = Value::Object(Map::new());
    }
    let object = workspace.as_object_mut().expect("made an object above");
    let views = object
        .entry("views".to_owned())
        .or_insert_with(|| Value::Object(Map::new()));
    if !views.is_object() {
        *views = Value::Object(Map::new());
    }
    views.as_object_mut().expect("made an object above")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn finds_and_visits_elements_wherever_they_are() {
        let mut w = json!({"model": {
            "people": [{"id": "1", "name": "U"}],
            "softwareSystems": [{"id": "2", "name": "S", "containers": [
                {"id": "3", "name": "C", "components": [{"id": "4", "name": "X",
                    "relationships": [{"id": "9", "sourceId": "4", "destinationId": "1"}]}]}]}],
            "deploymentNodes": [{"id": "5", "name": "N", "children": [{"id": "6", "name": "M",
                "containerInstances": [{"id": "7", "containerId": "3"}]}]}],
        }});
        let mut ids = Vec::new();
        each_element_mut(&mut w, &mut |e| {
            ids.push(e["id"].as_str().unwrap().to_owned());
        });
        assert_eq!(ids, ["1", "2", "3", "4", "5", "6", "7"]);
        element_mut(&mut w, "7")
            .unwrap()
            .insert("x".into(), json!(1));
        assert_eq!(element(&w, "7").unwrap()["x"], 1);
        let mut rels = 0;
        each_relationship_mut(&mut w, &mut |_| rels += 1);
        assert_eq!(rels, 1);
        assert_eq!(take_element(&mut w, "4").unwrap()["name"], "X");
        assert!(element(&w, "4").is_none());
    }
}
