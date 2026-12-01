//! Test support shared by the Structurizr tests: a workspace's JSON normalized so that ours
//! and Structurizr's Java parser's can be compared, as the prototype's
//! `dsl-corpus-normalize.ts` does.

#![allow(dead_code)]

use serde_json::{Map, Number, Value};

/// Whether `text` holds a UUID, and `text` with each replaced by "<uuid>".
fn without_uuids(text: &str) -> String {
    let bytes = text.as_bytes();
    let groups = [8, 4, 4, 4, 12];
    let mut out = String::new();
    let mut i = 0;
    'outer: while i < bytes.len() {
        let mut at = i;
        for (g, len) in groups.iter().enumerate() {
            if g > 0 {
                if bytes.get(at) != Some(&b'-') {
                    out.push(char::from(bytes[i]));
                    i += 1;
                    continue 'outer;
                }
                at += 1;
            }
            let ok = bytes
                .get(at..at + len)
                .is_some_and(|p| p.iter().all(|b| matches!(b, b'a'..=b'f' | b'0'..=b'9')));
            if !ok {
                // Copy one character, which may be several bytes.
                let c = text[i..].chars().next().unwrap();
                out.push(c);
                i += c.len_utf8();
                continue 'outer;
            }
            at += len;
        }
        out.push_str("<uuid>");
        i = at;
    }
    out
}

/// `value` without what can't match: the workspace's id and documentation, the DSL's own text,
/// generated identifiers, empty lists and objects, view elements' positions, and the encoded
/// diagram text in an image's URL, and image data. With `unordered`, relationships' ids are
/// left out too. `None` for what's left out.
pub fn normalized(value: &Value, key: &str, unordered: bool) -> Option<Value> {
    match value {
        Value::String(s) => {
            let content = matches!(key, "content" | "contentLight" | "contentDark");
            let lower = s.to_ascii_lowercase();
            if content && (lower.starts_with("http://") || lower.starts_with("https://")) {
                let cut = s.rfind('/').map_or(s.as_str(), |i| &s[..i]);
                return Some(Value::String(format!("{cut}/…")));
            }
            if s.starts_with("data:image/") {
                let cut = s.find(',').map_or(s.as_str(), |i| &s[..i]);
                return Some(Value::String(format!("{cut},…")));
            }
            Some(Value::String(without_uuids(s)))
        }
        Value::Number(n) => Some(match n.as_f64() {
            Some(f) if f.fract() == 0.0 && f.abs() < 9e15 => Value::Number(Number::from(f as i64)),
            _ => value.clone(),
        }),
        Value::Array(items) => {
            let mut items: Vec<Value> = items
                .iter()
                .map(|i| normalized(i, key, unordered).unwrap_or(Value::Null))
                .collect();
            if items.is_empty() {
                return None;
            }
            sort_by_identity(&mut items);
            Some(Value::Array(items))
        }
        Value::Object(map) => {
            let mut out = Map::new();
            for (k, v) in map {
                if key.is_empty()
                    && matches!(k.as_str(), "id" | "documentation" | "lastModifiedDate")
                {
                    continue;
                }
                if matches!(
                    k.as_str(),
                    "structurizr.dsl" | "documentation" | "decisions"
                ) {
                    continue;
                }
                if unordered && key == "relationships" && k == "id" {
                    continue;
                }
                if key == "elements" && (k == "x" || k == "y") {
                    continue;
                }
                if let Some(v) = normalized(v, k, unordered) {
                    out.insert(k.clone(), v);
                }
            }
            (!out.is_empty()).then_some(Value::Object(out))
        }
        Value::Null => None,
        Value::Bool(_) => Some(value.clone()),
    }
}

/// Java writes many lists from sets, in no order of the DSL's, so lists are sorted to
/// compare: by id, a style's tag, or else their JSON. Lists of what has an order aren't.
fn sort_by_identity(items: &mut [Value]) {
    if items
        .iter()
        .any(|v| v.as_object().is_some_and(|o| o.contains_key("order")))
    {
        return;
    }
    let identity = |v: &Value| -> String {
        match v {
            Value::String(s) if !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()) => {
                format!("{s:0>8}")
            }
            Value::Object(o) if o.contains_key("id") => {
                let id = match &o["id"] {
                    Value::String(s) => s.clone(),
                    other => other.to_string(),
                };
                format!("{id:0>8}")
            }
            Value::Object(o) if o.contains_key("tag") => {
                let tag = match &o["tag"] {
                    Value::String(s) => s.clone(),
                    other => other.to_string(),
                };
                let scheme = o.get("colorScheme").map_or(String::new(), |s| match s {
                    Value::String(s) => s.clone(),
                    other => other.to_string(),
                });
                format!("{tag} {scheme}")
            }
            other => other.to_string(),
        }
    };
    items.sort_by_key(identity);
}

fn s(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).map(str::to_owned)
}

fn arr<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v.get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// Adds an element to what `semantic` collects, under a key, noting its id's key.
type Add<'a> = dyn FnMut(&Value, String, &mut std::collections::HashMap<String, String>) + 'a;

/// What `workspace` holds, without its ids: each element by its path of names, such as
/// "container:Shop/Web", and each relationship by its ends and description, with their own
/// tags, properties and the rest, and each view by its key, with what it shows. Two workspaces
/// with the same meaning, such as one written as DSL and read back, are the same.
pub fn semantic(workspace: &Value) -> Option<Value> {
    use serde_json::json;
    let built_in = [
        "Element",
        "Person",
        "Software System",
        "Container",
        "Component",
        "Deployment Node",
        "Infrastructure Node",
        "Software System Instance",
        "Container Instance",
        "Relationship",
    ];
    let own = |tags: Option<String>| -> Vec<String> {
        let mut t: Vec<String> = tags
            .unwrap_or_default()
            .split(',')
            .map(|t| t.trim().to_owned())
            .filter(|t| !t.is_empty() && !built_in.contains(&t.as_str()))
            .collect();
        t.sort();
        t
    };
    let details = |v: &Value| -> Map<String, Value> {
        let mut properties = v.get("properties").cloned().unwrap_or(json!({}));
        if let Some(p) = properties.as_object_mut() {
            p.remove("structurizr.dsl.identifier");
        }
        let mut perspectives: Vec<Value> = arr(v, "perspectives").to_vec();
        perspectives.sort_by_key(|p| s(p, "name").unwrap_or_default());
        let mut m = Map::new();
        m.insert("tags".into(), json!(own(s(v, "tags"))));
        m.insert("url".into(), v.get("url").cloned().unwrap_or(Value::Null));
        m.insert("properties".into(), properties);
        m.insert("perspectives".into(), json!(perspectives));
        m
    };
    let mut keys: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let mut elements: Vec<Value> = Vec::new();
    let mut relationships: Vec<Value> = Vec::new();
    let mut add = |v: &Value, key: String, keys: &mut std::collections::HashMap<String, String>| {
        keys.insert(s(v, "id").unwrap_or_default(), key.clone());
        relationships.extend(arr(v, "relationships").iter().cloned());
        let mut m = details(v);
        m.insert("key".into(), json!(key));
        for field in [
            "description",
            "technology",
            "metadata",
            "group",
            "healthChecks",
        ] {
            m.insert(field.into(), v.get(field).cloned().unwrap_or(Value::Null));
        }
        let instances = s(v, "instances").filter(|i| i != "1");
        m.insert("instances".into(), json!(instances));
        let mut groups: Vec<Value> = arr(v, "deploymentGroups").to_vec();
        groups.sort_by_key(ToString::to_string);
        m.insert("deploymentGroups".into(), json!(groups));
        elements.push(Value::Object(m));
    };
    let model = workspace.get("model").cloned().unwrap_or(Value::Null);
    for p in arr(&model, "people") {
        add(
            p,
            format!("person:{}", s(p, "name").unwrap_or_default()),
            &mut keys,
        );
    }
    for e in arr(&model, "customElements") {
        add(
            e,
            format!("custom:{}", s(e, "name").unwrap_or_default()),
            &mut keys,
        );
    }
    for sys in arr(&model, "softwareSystems") {
        let sn = s(sys, "name").unwrap_or_default();
        add(sys, format!("softwareSystem:{sn}"), &mut keys);
        for c in arr(sys, "containers") {
            let cn = s(c, "name").unwrap_or_default();
            add(c, format!("container:{sn}/{cn}"), &mut keys);
            for x in arr(c, "components") {
                add(
                    x,
                    format!("component:{sn}/{cn}/{}", s(x, "name").unwrap_or_default()),
                    &mut keys,
                );
            }
        }
    }
    let mut instances: Vec<(Value, String, String)> = Vec::new();
    fn node(
        n: &Value,
        path: &str,
        keys: &mut std::collections::HashMap<String, String>,
        add: &mut Add<'_>,
        instances: &mut Vec<(Value, String, String)>,
    ) {
        let at = format!("{path}/{}", s(n, "name").unwrap_or_default());
        add(n, format!("deploymentNode:{at}"), keys);
        for i in arr(n, "infrastructureNodes") {
            add(
                i,
                format!(
                    "infrastructureNode:{at}/{}",
                    s(i, "name").unwrap_or_default()
                ),
                keys,
            );
        }
        for i in arr(n, "softwareSystemInstances") {
            instances.push((
                i.clone(),
                at.clone(),
                s(i, "softwareSystemId").unwrap_or_default(),
            ));
        }
        for i in arr(n, "containerInstances") {
            instances.push((
                i.clone(),
                at.clone(),
                s(i, "containerId").unwrap_or_default(),
            ));
        }
        for child in arr(n, "children") {
            node(child, &at, keys, add, instances);
        }
    }
    for n in arr(&model, "deploymentNodes") {
        node(
            n,
            &s(n, "environment").unwrap_or_default(),
            &mut keys,
            &mut add,
            &mut instances,
        );
    }
    for (json, at, of) in &instances {
        let number = json
            .get("instanceId")
            .map_or_else(|| "1".to_owned(), ToString::to_string);
        let key = format!(
            "instance:{at}/{}#{number}",
            keys.get(of).cloned().unwrap_or_else(|| "undefined".into())
        );
        add(json, key, &mut keys);
    }
    let relationship_key = |r: &Value| {
        format!(
            "{} -> {} : {}",
            keys.get(&s(r, "sourceId").unwrap_or_default())
                .cloned()
                .unwrap_or_else(|| "undefined".into()),
            keys.get(&s(r, "destinationId").unwrap_or_default())
                .cloned()
                .unwrap_or_else(|| "undefined".into()),
            s(r, "description").unwrap_or_default()
        )
    };
    let relationship_keys: std::collections::HashMap<String, String> = relationships
        .iter()
        .map(|r| (s(r, "id").unwrap_or_default(), relationship_key(r)))
        .collect();
    let views = workspace.get("views").cloned().unwrap_or(Value::Null);
    let ids = |list: &[Value]| -> Vec<Value> {
        let mut out: Vec<String> = list
            .iter()
            .filter_map(Value::as_str)
            .map(|id| {
                keys.get(id)
                    .or_else(|| relationship_keys.get(id))
                    .cloned()
                    .unwrap_or_else(|| "undefined".into())
            })
            .collect();
        out.sort();
        out.into_iter().map(Value::String).collect()
    };
    let mut model_views: Vec<Value> = Vec::new();
    for list in [
        "systemLandscapeViews",
        "systemContextViews",
        "containerViews",
        "componentViews",
        "dynamicViews",
        "deploymentViews",
        "customViews",
    ] {
        for v in arr(&views, list) {
            let element_ids: Vec<Value> = arr(v, "elements")
                .iter()
                .filter_map(|e| e.get("id").cloned())
                .collect();
            let relationship_ids: Vec<Value> = arr(v, "relationships")
                .iter()
                .filter_map(|r| r.get("id").cloned())
                .collect();
            let scope = s(v, "elementId")
                .or_else(|| s(v, "containerId"))
                .or_else(|| s(v, "softwareSystemId"))
                .and_then(|id| keys.get(&id).cloned());
            let relationships = if list == "dynamicViews" {
                Value::Array(
                    arr(v, "relationships")
                        .iter()
                        .map(|r| {
                            json!({
                                "relationship": relationship_keys.get(&s(r, "id").unwrap_or_default()),
                                "description": r.get("description"),
                                "order": r.get("order"),
                                "response": r.get("response").filter(|b| b.as_bool() == Some(true)),
                                "url": r.get("url"),
                                "properties": r.get("properties"),
                            })
                        })
                        .collect(),
                )
            } else {
                Value::Array(ids(&relationship_ids))
            };
            model_views.push(json!({
                "list": list,
                "key": v.get("key"),
                "title": v.get("title"),
                "description": v.get("description"),
                "properties": v.get("properties"),
                "scope": scope,
                "environment": v.get("environment"),
                "automaticLayout": v.get("automaticLayout"),
                "elements": ids(&element_ids),
                "relationships": relationships,
                "animations": arr(v, "animations").iter().map(|step| Value::Array(ids(arr(step, "elements")))).collect::<Vec<_>>(),
            }));
        }
    }
    elements.sort_by_key(|e| s(e, "key").unwrap_or_default());
    let mut rels: Vec<Value> = relationships
        .iter()
        .map(|r| {
            let mut m = details(r);
            m.insert("key".into(), json!(relationship_key(r)));
            m.insert(
                "technology".into(),
                r.get("technology").cloned().unwrap_or(Value::Null),
            );
            Value::Object(m)
        })
        .collect();
    rels.sort_by_key(|r| s(r, "key").unwrap_or_default());
    let configuration = views.get("configuration").cloned().unwrap_or(Value::Null);
    let filtered: Vec<Value> = arr(&views, "filteredViews")
        .iter()
        .map(|f| {
            let mut tags: Vec<Value> = arr(f, "tags").to_vec();
            tags.sort_by_key(ToString::to_string);
            json!({
                "key": f.get("key"), "base": f.get("baseViewKey"), "mode": f.get("mode"),
                "tags": tags, "title": f.get("title"), "description": f.get("description"),
                "properties": f.get("properties"),
            })
        })
        .collect();
    let images: Vec<Value> = arr(&views, "imageViews")
        .iter()
        .map(|i| {
            json!({
                "key": i.get("key"),
                "element": s(i, "elementId").and_then(|id| keys.get(&id).cloned()),
                "title": i.get("title"), "content": i.get("content"),
                "contentLight": i.get("contentLight"), "contentDark": i.get("contentDark"),
            })
        })
        .collect();
    normalized(
        &json!({
            "name": workspace.get("name"),
            "description": workspace.get("description"),
            "properties": workspace.get("properties"),
            "configuration": workspace.get("configuration"),
            "modelProperties": model.get("properties"),
            "elements": elements,
            "relationships": rels,
            "views": model_views,
            "filtered": filtered,
            "images": images,
            "styles": configuration.get("styles"),
            "themes": configuration.get("themes"),
            "terminology": configuration.get("terminology"),
            "metadataSymbols": configuration.get("metadataSymbols"),
            "defaultView": configuration.get("defaultView"),
            "viewProperties": configuration.get("properties"),
        }),
        "",
        false,
    )
}
