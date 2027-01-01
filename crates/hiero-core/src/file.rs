//! A diagram as a file to export and import again, on this machine or another: a zip holding
//! one JSON file with every field of the diagram. The same format as the prototype's, so its
//! files import unchanged. A port of `utils/diagram-file.ts`.
//!
//! The zip also holds the diagram's sub diagrams, and theirs, each as a file of its own in
//! `sub-diagrams/`, with the id of the diagram it's a sub diagram of. They come after their
//! parents. The prototype, which has no sub diagrams, reads only `diagram.json`.

use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};

use serde::Serialize;
use serde_json::{Map, Value};

use crate::model::{DiagramId, DiagramMeta, DiagramTypeId, LineWeight};
use crate::stored::{StoredConnection, StoredContent, StoredDiagram, StoredElement};
use crate::tags::{DiagramScene, DiagramTag};

/// The key a type's colours are kept under in a file: physical diagrams use their own.
pub fn colors_key(diagram_type: DiagramTypeId) -> &'static str {
    match diagram_type {
        DiagramTypeId::Physical => "physicalColors",
        _ => "colors",
    }
}

/// What the JSON file says it is, so a file from something else isn't taken for a diagram.
pub const DIAGRAM_FILE_FORMAT: &str = "arch-hiero-diagram";
/// The version of the file's layout, raised if it changes in a way older readers can't follow.
pub const DIAGRAM_FILE_VERSION: u64 = 1;
/// The JSON file's name in the zip.
pub const DIAGRAM_FILE_ENTRY: &str = "diagram.json";
/// The folder in the zip holding the sub diagrams' files.
pub const SUB_DIAGRAMS_DIR: &str = "sub-diagrams/";

/// A file that can't be imported as a diagram, with a message saying why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagramFileError(pub String);

impl std::fmt::Display for DiagramFileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for DiagramFileError {}

fn err(message: &str) -> DiagramFileError {
    DiagramFileError(message.to_owned())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FileDiagram<'a> {
    id: &'a DiagramId,
    name: &'a str,
    #[serde(rename = "type")]
    diagram_type: DiagramTypeId,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    colors: Option<&'a BTreeMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    physical_colors: Option<&'a BTreeMap<String, String>>,
    line_weight: LineWeight,
    /// The kind of diagram within its type, such as a C4 diagram's level, left out at the
    /// type's first.
    #[serde(skip_serializing_if = "Option::is_none")]
    subtype: Option<&'a str>,
    /// Left out when there are none.
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    tags: &'a [DiagramTag],
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    scenes: &'a [DiagramScene],
    /// The type's own diagram-level fields, such as a C4 diagram's `structurizrView`.
    #[serde(flatten)]
    fields: BTreeMap<&'a str, &'a Value>,
    elements: Vec<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    connections: Option<Vec<Value>>,
    created_at: &'a str,
    updated_at: &'a str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FileOut<'a> {
    format: &'static str,
    version: u64,
    /// The diagram a sub diagram's file is a sub diagram of.
    #[serde(skip_serializing_if = "Option::is_none")]
    parent_id: Option<&'a DiagramId>,
    diagram: FileDiagram<'a>,
}

/// A sub diagram to export with a diagram, under the diagram with id `parent`.
#[derive(Debug, Clone, PartialEq)]
pub struct SubDiagram {
    pub parent: DiagramId,
    pub diagram: StoredDiagram,
}

/// A physical diagram's icon packs, and an element's icon from one, from before icons were
/// images of its own. There are no packs now, so neither is kept: an old file is read, and an old
/// diagram written, without them.
const PACKS_FIELD: &str = "iconPacks";
const PACK_ICON_FIELD: &str = "iconId";

/// A parsed file's `diagram` without the icon packs and pack icons an older physical diagram
/// had, which aren't fields any more.
pub fn without_icon_packs(diagram: &mut Value) {
    if diagram.get("type").and_then(Value::as_str) != Some(DiagramTypeId::Physical.as_str()) {
        return;
    }
    if let Some(diagram) = diagram.as_object_mut() {
        diagram.remove(PACKS_FIELD);
    }
    let elements = diagram.get_mut("elements").and_then(Value::as_array_mut);
    for element in elements.into_iter().flatten() {
        if let Some(element) = element.as_object_mut() {
            element.remove(PACK_ICON_FIELD);
        }
    }
}

/// The diagram as the JSON object a file's `diagram` key holds.
pub fn diagram_to_json(diagram: &StoredDiagram) -> Value {
    serde_json::to_value(file_diagram(diagram)).expect("diagrams serialise")
}

fn file_diagram(diagram: &StoredDiagram) -> FileDiagram<'_> {
    let meta = &diagram.meta;
    let colors = (!diagram.colors.is_empty()).then_some(&diagram.colors);
    let physical = meta.diagram_type == DiagramTypeId::Physical;
    FileDiagram {
        id: &meta.id,
        name: &meta.name,
        diagram_type: meta.diagram_type,
        description: meta.description.as_deref(),
        colors: if physical { None } else { colors },
        physical_colors: if physical { colors } else { None },
        // Always written, as a file without it imports with medium lines.
        line_weight: diagram.line_weight(),
        subtype: diagram.subtype.as_deref(),
        tags: &diagram.tags,
        scenes: &diagram.scenes,
        // Only those the type has now: a diagram kept since before its packs went may have more.
        fields: diagram
            .fields
            .iter()
            .map(|(key, value)| (key.as_str(), value))
            .filter(|(key, _)| meta.diagram_type.diagram_fields().contains(key))
            .collect(),
        elements: diagram
            .content
            .elements
            .iter()
            .map(StoredElement::to_json)
            .map(|mut element| {
                if physical && let Some(fields) = element.as_object_mut() {
                    fields.remove(PACK_ICON_FIELD);
                }
                element
            })
            .collect(),
        // A type without arrows keeps having no list of them.
        connections: meta.diagram_type.has_arrows().then(|| {
            diagram
                .content
                .connections
                .iter()
                .map(StoredConnection::to_json)
                .collect()
        }),
        created_at: &meta.created_at,
        updated_at: &meta.updated_at,
    }
}

/// The diagram file's JSON text: `{format, version, diagram}`, indented by two spaces.
pub fn diagram_file_json(diagram: &StoredDiagram) -> String {
    file_json(diagram, None)
}

fn file_json(diagram: &StoredDiagram, parent: Option<&DiagramId>) -> String {
    let file = FileOut {
        format: DIAGRAM_FILE_FORMAT,
        version: DIAGRAM_FILE_VERSION,
        parent_id: parent,
        diagram: file_diagram(diagram),
    };
    serde_json::to_string_pretty(&file).expect("diagram files serialise")
}

/// `diagram` as a zipped JSON file.
pub fn diagram_to_zip(diagram: &StoredDiagram) -> Vec<u8> {
    diagram_with_sub_diagrams_to_zip(diagram, &[])
}

/// `diagram` as a zipped JSON file, with `subs` as more files after it, in their order: put
/// each after its parent.
pub fn diagram_with_sub_diagrams_to_zip(diagram: &StoredDiagram, subs: &[SubDiagram]) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut out);
        let mut options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        if let Some(time) = local_zip_time() {
            options = options.last_modified_time(time);
        }
        let entries = std::iter::once((DIAGRAM_FILE_ENTRY.to_owned(), file_json(diagram, None)))
            .chain(subs.iter().map(|s| {
                (
                    format!("{SUB_DIAGRAMS_DIR}{}.json", s.diagram.meta.id),
                    file_json(&s.diagram, Some(&s.parent)),
                )
            }));
        for (name, json) in entries {
            zip.start_file(name, options).expect("zip entries start");
            zip.write_all(json.as_bytes()).expect("zip entries write");
        }
        zip.finish().expect("zips finish");
    }
    out.into_inner()
}

/// `files`, each a name and its contents, as a zip, as an export writes one.
pub fn files_to_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut out);
        let mut options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        if let Some(time) = local_zip_time() {
            options = options.last_modified_time(time);
        }
        for (name, data) in files {
            zip.start_file(*name, options).expect("zip entries start");
            zip.write_all(data).expect("zip entries write");
        }
        zip.finish().expect("zips finish");
    }
    out.into_inner()
}

fn local_zip_time() -> Option<zip::DateTime> {
    let now = jiff::Zoned::now();
    zip::DateTime::from_date_and_time(
        u16::try_from(now.year()).ok()?.max(1980),
        u8::try_from(now.month()).ok()?,
        u8::try_from(now.day()).ok()?,
        u8::try_from(now.hour()).ok()?,
        u8::try_from(now.minute()).ok()?,
        u8::try_from(now.second()).ok()?,
    )
    .ok()
}

/// The parsed JSON of a diagram file's `diagram.json` (checks 1 to 3 of `file_check`).
/// `file_check` then decides whether it's a diagram that can be imported.
pub fn read_zip_json(bytes: &[u8]) -> Result<Value, DiagramFileError> {
    Ok(read_zip_files(bytes)?.0)
}

/// The parsed JSON of a diagram file's `diagram.json`, and of its sub diagrams' files in the
/// order the zip holds them.
pub fn read_zip_files(bytes: &[u8]) -> Result<(Value, Vec<Value>), DiagramFileError> {
    let mut archive =
        zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| err("The file isn’t a zip file."))?;
    let top = read_entry(&mut archive, DIAGRAM_FILE_ENTRY)?;
    // In the zip's order, which puts parents first.
    let names: Vec<String> = (0..archive.len())
        .filter_map(|i| {
            archive
                .name_for_index(i)?
                .ok()
                .map(std::borrow::Cow::into_owned)
        })
        .filter(|n| {
            n.starts_with(SUB_DIAGRAMS_DIR)
                && std::path::Path::new(n)
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("json"))
        })
        .collect();
    let subs = names
        .iter()
        .map(|name| read_entry(&mut archive, name))
        .collect::<Result<_, _>>()?;
    Ok((top, subs))
}

/// Every file in a zip, by its path in it, in the zip's order: folders, and hidden files
/// such as those macOS adds (`__MACOSX/`, `.DS_Store`), left out.
pub fn zip_entries(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>, DiagramFileError> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|_| err("The zip file couldn’t be read."))?;
    let mut entries = Vec::new();
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|_| err("The zip file is damaged."))?;
        let name = entry
            .name()
            .map_err(|_| err("The zip file is damaged."))?
            .into_owned();
        if entry.is_dir()
            || name.ends_with('/')
            || name
                .split('/')
                .any(|part| part.starts_with('.') || part == "__MACOSX")
        {
            continue;
        }
        if entry.encrypted() {
            return Err(err("The zip file is encrypted."));
        }
        let mut data = Vec::new();
        entry
            .read_to_end(&mut data)
            .map_err(|_| err("The zip file is damaged."))?;
        entries.push((name, data));
    }
    Ok(entries)
}

fn read_entry(
    archive: &mut zip::ZipArchive<Cursor<&[u8]>>,
    name: &str,
) -> Result<Value, DiagramFileError> {
    let mut entry = archive.by_name(name).map_err(|error| match error {
        zip::result::ZipError::FileNotFound => err("The zip file has no diagram.json in it."),
        zip::result::ZipError::UnsupportedArchive(message) if message.contains("assword") => {
            err("The zip file is encrypted.")
        }
        zip::result::ZipError::UnsupportedArchive(_) => {
            err("The zip file uses a compression method that isn’t supported.")
        }
        _ => err("The zip file is damaged."),
    })?;
    if entry.encrypted() {
        return Err(err("The zip file is encrypted."));
    }
    let mut data = Vec::new();
    entry
        .read_to_end(&mut data)
        .map_err(|_| err("The zip file is damaged."))?;
    serde_json::from_slice(&data).map_err(|_| err("The diagram in the zip file isn’t valid JSON."))
}

/// A diagram from the JSON object a file's `diagram` key holds, as a version snapshot is. It
/// only converts: a file to import is checked by `file_check` first.
pub fn diagram_from_json(diagram: &Value) -> Result<StoredDiagram, DiagramFileError> {
    let damaged = || err("The diagram in the file is incomplete or damaged.");
    let d = diagram.as_object().ok_or_else(damaged)?;
    let id = d
        .get("id")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(damaged)?;
    let name = d.get("name").and_then(Value::as_str).ok_or_else(damaged)?;
    let diagram_type = d
        .get("type")
        .and_then(Value::as_str)
        .and_then(DiagramTypeId::parse)
        .ok_or_else(damaged)?;
    let elements = match d.get("elements") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(items)) => items
            .iter()
            .map(StoredElement::from_json)
            .collect::<Result<_, _>>()
            .map_err(|_| damaged())?,
        Some(_) => return Err(damaged()),
    };
    let connections = match d.get("connections") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(items)) => items
            .iter()
            .map(StoredConnection::from_json)
            .collect::<Result<_, _>>()
            .map_err(|_| damaged())?,
        Some(_) => return Err(damaged()),
    };
    let colors = d
        .get(colors_key(diagram_type))
        .and_then(Value::as_object)
        .map(colors_from)
        .unwrap_or_default();
    let text = |key: &str| d.get(key).and_then(Value::as_str).map(str::to_owned);
    let line_weight = text("lineWeight")
        .and_then(|w| LineWeight::parse(&w))
        .filter(|w| *w != diagram_type.default_line_weight());
    let now = crate::model::now_rfc3339();
    let stored = StoredDiagram {
        meta: DiagramMeta {
            id: DiagramId(id.to_owned()),
            diagram_type,
            name: name.to_owned(),
            description: text("description").filter(|s| !s.is_empty()),
            created_at: text("createdAt").unwrap_or_else(|| now.clone()),
            updated_at: text("updatedAt").unwrap_or(now),
        },
        colors,
        line_weight,
        subtype: text("subtype").filter(|s| {
            diagram_type.subtype(s).is_some()
                && diagram_type.subtypes().first().map(|f| f.id) != Some(s.as_str())
        }),
        tags: d
            .get("tags")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default(),
        scenes: d
            .get("scenes")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default(),
        fields: diagram_type
            .diagram_fields()
            .iter()
            .filter_map(|key| Some(((*key).to_owned(), d.get(*key)?.clone())))
            .filter(|(_, v)| !v.is_null())
            .collect(),
        content: StoredContent {
            elements,
            connections,
        },
    };
    Ok(stored)
}

fn colors_from(map: &Map<String, Value>) -> BTreeMap<String, String> {
    map.iter()
        .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_owned())))
        .collect()
}

/// A file name for `name`: characters not allowed in file names on common systems become
/// dashes, and an empty name becomes "Diagram".
pub fn file_name(name: &str, extension: &str) -> String {
    let mut cleaned = String::new();
    let mut in_bad = false;
    for c in name.chars() {
        if matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
            if !in_bad {
                cleaned.push('-');
            }
            in_bad = true;
        } else {
            cleaned.push(c);
            in_bad = false;
        }
    }
    let trimmed = cleaned.trim();
    let base = if trimmed.is_empty() {
        "Diagram"
    } else {
        trimmed
    };
    format!("{base}.{extension}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample() -> StoredDiagram {
        diagram_from_json(&json!({
            "id": "d1", "name": "Infra", "type": "physical",
            "physicalColors": {"servers": "#00ff00"},
            "elements": [
                {"id": "n", "kind": "network", "label": "Intranet", "x": 40, "y": 300},
                {"id": "s", "kind": "server", "label": "Web", "parentId": "n",
                 "serverType": "container", "x": 60, "y": 360}
            ],
            "connections": [{"id": "c", "sourceId": "s", "targetId": "n",
                             "protocol": "HTTPS", "port": "443"}],
            "createdAt": "2026-10-01T09:00:00.000Z",
            "updatedAt": "2026-10-01T09:00:00.000Z"
        }))
        .unwrap()
    }

    fn zip_of(name: &str, data: &[u8]) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        let mut zip = zip::ZipWriter::new(&mut out);
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(data).unwrap();
        zip.finish().unwrap();
        out.into_inner()
    }

    #[test]
    fn reads_diagrams() {
        let d = sample();
        assert_eq!(d.meta.diagram_type, DiagramTypeId::Physical);
        assert_eq!(d.colors.get("servers").map(String::as_str), Some("#00ff00"));
        assert_eq!(d.content.elements.len(), 2);
        assert_eq!(d.content.connections[0].props["port"], json!("443"));
    }

    #[test]
    fn zips_round_trip() {
        let d = sample();
        let file = read_zip_json(&diagram_to_zip(&d)).unwrap();
        assert_eq!(file["format"], json!(DIAGRAM_FILE_FORMAT));
        assert_eq!(diagram_from_json(&file["diagram"]).unwrap(), d);
    }

    #[test]
    fn line_weights_are_always_written_and_round_trip() {
        let mut d = sample();
        // Unset, as in a diagram from before line weights: the type's default, written out.
        assert_eq!(d.line_weight(), LineWeight::Thick);
        let json: Value = serde_json::from_str(&diagram_file_json(&d)).unwrap();
        assert_eq!(json["diagram"]["lineWeight"], json!("thick"));
        assert_eq!(diagram_from_json(&json["diagram"]).unwrap(), d);
        d.set_line_weight(LineWeight::Thin);
        let file = read_zip_json(&diagram_to_zip(&d)).unwrap();
        assert_eq!(file["diagram"]["lineWeight"], json!("thin"));
        assert_eq!(diagram_from_json(&file["diagram"]).unwrap(), d);
        let mut file = file["diagram"].clone();
        file["lineWeight"] = json!("thick");
        assert_eq!(diagram_from_json(&file).unwrap().line_weight, None);
    }

    #[test]
    fn a_canvas_size_from_before_is_ignored_and_left_out() {
        let d = sample();
        let mut file: Value = serde_json::from_str(&diagram_file_json(&d)).unwrap();
        file["diagram"]["canvasWidth"] = json!(4800);
        file["diagram"]["canvasHeight"] = json!(3200);
        assert_eq!(diagram_from_json(&file["diagram"]).unwrap(), d);
        let written: Value = serde_json::from_str(&diagram_file_json(&d)).unwrap();
        assert!(written["diagram"].get("canvasWidth").is_none());
    }

    #[test]
    fn reads_only_diagram_json() {
        let message = |bytes: &[u8]| read_zip_json(bytes).unwrap_err().0;
        assert_eq!(message(b"not a zip"), "The file isn’t a zip file.");
        assert_eq!(
            message(&zip_of("other.json", b"{}")),
            "The zip file has no diagram.json in it."
        );
        assert_eq!(
            message(&zip_of(DIAGRAM_FILE_ENTRY, b"{nope")),
            "The diagram in the zip file isn’t valid JSON."
        );
    }

    #[test]
    fn deployed_component_files_have_no_connections_key() {
        let mut d = sample();
        d.meta.diagram_type = DiagramTypeId::DeployedComponent;
        let json: Value = serde_json::from_str(&diagram_file_json(&d)).unwrap();
        assert!(json["diagram"].get("connections").is_none());
    }

    #[test]
    fn file_names_are_safe() {
        assert_eq!(file_name("A/B: C?", "zip"), "A-B- C-.zip");
        assert_eq!(file_name("  ", "svg"), "Diagram.svg");
    }
}
