//! JSON read by its spec: what isn't known is left out and listed, and what can't be read refused.

use serde_json::{Map, Number, Value};

use super::JsonError;
use super::spec::{ObjectSpec, SPECS, Spec};

/// What's been left out, each once, in the order found.
#[derive(Default)]
pub(super) struct Ignored(pub(super) Vec<String>);

impl Ignored {
    pub(super) fn add(&mut self, what: String) {
        if !self.0.contains(&what) {
            self.0.push(what);
        }
    }
}

/// Where a value is: its `path`, such as `model.people[0].name`, and its `pattern`, the same
/// with each list index written `[]`, which is how what's left out is listed.
pub(super) struct At {
    pub(super) path: String,
    pub(super) pattern: String,
}

impl At {
    fn field(&self, key: &str) -> Self {
        let join = |base: &str| {
            if base.is_empty() {
                key.to_owned()
            } else {
                format!("{base}.{key}")
            }
        };
        Self {
            path: join(&self.path),
            pattern: join(&self.pattern),
        }
    }

    fn item(&self, index: usize) -> Self {
        Self {
            path: format!("{}[{index}]", self.path),
            pattern: format!("{}[]", self.pattern),
        }
    }

    fn fail<T>(&self, problem: &str) -> Result<T, JsonError> {
        let path = if self.path.is_empty() {
            "The workspace"
        } else {
            &self.path
        };
        Err(JsonError(format!("{path} {problem}.")))
    }
}

/// A number as JavaScript writes it as text: "2", or "2.5".
fn number_text(n: &Number) -> String {
    match (n.as_i64(), n.as_u64(), n.as_f64()) {
        (Some(i), _, _) => i.to_string(),
        (_, Some(u), _) => u.to_string(),
        (_, _, Some(f)) if f.fract() == 0.0 && f.abs() < 1e21 => format!("{f:.0}"),
        (_, _, Some(f)) => f.to_string(),
        _ => n.to_string(),
    }
}

/// `value` read as `spec` says, keeping only what it knows: `None` when it's `null`, or a value
/// this version doesn't know. Adds what it leaves out to `ignored`, and fails when the value
/// can't be read.
pub(super) fn read(
    value: &Value,
    spec: &Spec,
    at: &At,
    ignored: &mut Ignored,
) -> Result<Option<Value>, JsonError> {
    if value.is_null() {
        return Ok(None);
    }
    let kept = match spec {
        Spec::DeploymentNode => return read(value, &SPECS.deployment_node, at, ignored),
        Spec::Text => match value {
            Value::String(_) => value.clone(),
            Value::Number(n) => Value::String(number_text(n)),
            _ => return at.fail("must be text"),
        },
        Spec::Number => match value {
            Value::Number(_) => value.clone(),
            _ => return at.fail("must be a number"),
        },
        Spec::Boolean => match value {
            Value::Bool(_) => value.clone(),
            _ => return at.fail("must be true or false"),
        },
        Spec::TextMap => read_text_map(value, at)?,
        Spec::OneOf(values) => {
            let Value::String(text) = value else {
                return at.fail(&format!("must be one of: {}", values.join(", ")));
            };
            if !values.contains(&text.as_str()) {
                // A value from a newer version, say: what it was set to is lost, not the
                // workspace.
                ignored.add(format!("{} = {value}", at.pattern));
                return Ok(None);
            }
            value.clone()
        }
        Spec::List(each) => {
            let Value::Array(items) = value else {
                return at.fail("must be a list");
            };
            let mut kept = Vec::new();
            for (index, item) in items.iter().enumerate() {
                if let Some(item) = read(item, each, &at.item(index), ignored)? {
                    kept.push(item);
                }
            }
            Value::Array(kept)
        }
        Spec::Object(spec) => read_object(value, spec, at, ignored)?,
    };
    Ok(Some(kept))
}

fn read_object(
    value: &Value,
    spec: &ObjectSpec,
    at: &At,
    ignored: &mut Ignored,
) -> Result<Value, JsonError> {
    let Value::Object(fields) = value else {
        return at.fail("must be an object");
    };
    let mut result = Map::new();
    for (key, each) in fields {
        let Some(field) = spec.field(key) else {
            ignored.add(at.field(key).pattern);
            continue;
        };
        if let Some(kept) = read(each, field, &at.field(key), ignored)? {
            result.insert(key.clone(), kept);
        }
    }
    for key in spec.required {
        match result.get(*key) {
            None => return at.field(key).fail("is missing"),
            Some(Value::String(s)) if s.is_empty() => return at.field(key).fail("is missing"),
            _ => {}
        }
    }
    Ok(Value::Object(result))
}

/// Name and value pairs, such as properties: each value text, or a number or true or false.
fn read_text_map(value: &Value, at: &At) -> Result<Value, JsonError> {
    let Value::Object(fields) = value else {
        return at.fail("must be an object");
    };
    let mut result = Map::new();
    for (key, each) in fields {
        let text = match each {
            Value::Null => continue,
            Value::String(s) => s.clone(),
            Value::Bool(b) => b.to_string(),
            Value::Number(n) => number_text(n),
            _ => {
                let quoted = Value::String(key.clone());
                return At {
                    path: format!("{}[{quoted}]", at.path),
                    pattern: String::new(),
                }
                .fail("must be text");
            }
        };
        result.insert(key.clone(), Value::String(text));
    }
    Ok(Value::Object(result))
}
