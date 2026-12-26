//! SQLite row reading, writing, and graph helpers for the diagram store.

use std::collections::BTreeMap;

use hiero_core::file::diagram_to_json;
use hiero_core::history::content_hash;
use hiero_core::model::{
    ConnectionId, DiagramId, DiagramMeta, DiagramTypeId, ElementId, LineWeight, now_rfc3339,
};
use hiero_core::stored::{StoredConnection, StoredContent, StoredDiagram, StoredElement};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde_json::{Map, Value};

use crate::types::{Record, Result, Status, StoreError};

/// The element property that names the diagram an element opens.
pub(crate) const SUB_DIAGRAM: &str = "subDiagramId";

fn colors_json(colors: &BTreeMap<String, String>) -> Option<String> {
    (!colors.is_empty()).then(|| serde_json::to_string(colors).expect("colours serialise"))
}

fn props_json(props: &Map<String, Value>) -> String {
    serde_json::to_string(props).expect("props serialise")
}

fn read_props(text: &str) -> Result<Map<String, Value>> {
    match serde_json::from_str::<Value>(text) {
        Ok(Value::Object(map)) => Ok(map),
        _ => Err(StoreError::Corrupt(
            "properties aren't a JSON object".into(),
        )),
    }
}

pub(crate) fn read_type(text: &str) -> Result<DiagramTypeId> {
    DiagramTypeId::parse(text).ok_or_else(|| StoreError::Corrupt(format!("unknown type {text}")))
}

pub(crate) fn status_of(conn: &Connection, id: &DiagramId) -> Result<Status> {
    conn.query_row(
        "SELECT d.content_hash = (SELECT v.content_hash FROM diagram_versions v
                                  WHERE v.diagram_id = d.id ORDER BY v.version DESC LIMIT 1),
                (SELECT MAX(v.version) FROM diagram_versions v WHERE v.diagram_id = d.id)
         FROM diagrams d WHERE d.id = ?1",
        params![id.0],
        |row| {
            Ok(Status {
                saved: row.get::<_, Option<bool>>(0)?.unwrap_or(false),
                latest: row.get(1)?,
            })
        },
    )
    .optional()?
    .ok_or(StoreError::NotFound)
}

/// A diagram and its sub diagrams, and theirs: the diagram first.
pub(crate) fn descendants(conn: &Connection, id: &DiagramId) -> Result<Vec<DiagramId>> {
    let mut statement = conn.prepare(
        "WITH RECURSIVE below(id) AS (
           SELECT id FROM diagrams WHERE id = ?1
           UNION SELECT d.id FROM diagrams d JOIN below b ON d.parent_diagram_id = b.id
         )
         SELECT id FROM below",
    )?;
    let ids = statement
        .query_map(params![id.0], |row| row.get(0).map(DiagramId))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(ids)
}

pub(crate) fn parent_of(conn: &Connection, id: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT parent_diagram_id FROM diagrams WHERE id = ?1",
            params![id],
            |row| row.get::<_, Option<String>>(0),
        )
        .optional()?
        .flatten())
}

pub(crate) fn exists(conn: &Connection, id: &DiagramId) -> Result<bool> {
    Ok(conn
        .prepare_cached("SELECT 1 FROM diagrams WHERE id = ?1")?
        .exists(params![id.0])?)
}

/// Stops `content`'s elements opening diagrams that don't exist. Returns whether any did.
pub(crate) fn drop_dead_links(conn: &Connection, content: &mut StoredContent) -> Result<bool> {
    let mut dropped = false;
    for element in &mut content.elements {
        let Some(link) = element.props.get(SUB_DIAGRAM) else {
            continue;
        };
        let live = match link.as_str() {
            Some(id) if !id.is_empty() => exists(conn, &DiagramId::from(id))?,
            _ => false,
        };
        if !live {
            element.props.remove(SUB_DIAGRAM);
            dropped = true;
        }
    }
    Ok(dropped)
}

/// Takes the parent away from one diagram in each loop of diagrams under each other, which
/// the migration's fill could make, so deleting a diagram never deletes what it's under.
pub(crate) fn break_parent_loops(conn: &Connection) -> Result<()> {
    let ids: Vec<String> = conn
        .prepare("SELECT id FROM diagrams WHERE parent_diagram_id IS NOT NULL ORDER BY id")?
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for id in ids {
        let mut seen = vec![id.clone()];
        let mut at = id.clone();
        while let Some(parent) = parent_of(conn, &at)? {
            if parent == id {
                conn.execute(
                    "UPDATE diagrams SET parent_diagram_id = NULL WHERE id = ?1",
                    params![id],
                )?;
                break;
            }
            if seen.contains(&parent) {
                break;
            }
            seen.push(parent.clone());
            at = parent;
        }
    }
    Ok(())
}

pub(crate) fn read_record(conn: &Connection, id: &DiagramId) -> Result<Option<Record>> {
    let row = conn
        .query_row(
            "SELECT type, name, description, colors, created_at, updated_at, revision,
                    line_weight, subtype, tags, scenes, fields
             FROM diagrams WHERE id = ?1",
            params![id.0],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, i64>(6)?,
                    row.get::<_, Option<String>>(7)?,
                    row.get::<_, Option<String>>(8)?,
                    row.get::<_, Option<String>>(9)?,
                    row.get::<_, Option<String>>(10)?,
                    row.get::<_, Option<String>>(11)?,
                ))
            },
        )
        .optional()?;
    let Some((
        ty,
        name,
        description,
        colors,
        created_at,
        updated_at,
        revision,
        line_weight,
        subtype,
        tags,
        scenes,
        fields,
    )) = row
    else {
        return Ok(None);
    };
    let line_weight = match line_weight {
        Some(text) => Some(
            LineWeight::parse(&text)
                .ok_or_else(|| StoreError::Corrupt(format!("“{text}” isn't a line weight.")))?,
        ),
        None => None,
    };
    let colors: BTreeMap<String, String> = match colors {
        Some(text) => {
            serde_json::from_str(&text).map_err(|e| StoreError::Corrupt(e.to_string()))?
        }
        None => BTreeMap::new(),
    };
    let mut elements = Vec::new();
    {
        let mut statement = conn.prepare_cached(
            "SELECT id, kind, label, description, parent_id, x, y, width, height, props
             FROM elements WHERE diagram_id = ?1 ORDER BY ord",
        )?;
        let mut rows = statement.query(params![id.0])?;
        while let Some(row) = rows.next()? {
            elements.push(StoredElement {
                id: ElementId(row.get(0)?),
                kind: row.get(1)?,
                label: row.get(2)?,
                description: row.get(3)?,
                parent_id: row.get::<_, Option<String>>(4)?.map(ElementId),
                x: row.get(5)?,
                y: row.get(6)?,
                width: row.get(7)?,
                height: row.get(8)?,
                props: read_props(&row.get::<_, String>(9)?)?,
            });
        }
    }
    let mut connections = Vec::new();
    {
        let mut statement = conn.prepare_cached(
            "SELECT id, source_id, target_id, props FROM connections
             WHERE diagram_id = ?1 ORDER BY ord",
        )?;
        let mut rows = statement.query(params![id.0])?;
        while let Some(row) = rows.next()? {
            connections.push(StoredConnection {
                id: ConnectionId(row.get(0)?),
                source_id: ElementId(row.get(1)?),
                target_id: ElementId(row.get(2)?),
                props: read_props(&row.get::<_, String>(3)?)?,
            });
        }
    }
    Ok(Some(Record {
        diagram: StoredDiagram {
            meta: DiagramMeta {
                id: id.clone(),
                diagram_type: read_type(&ty)?,
                name,
                description,
                created_at,
                updated_at,
            },
            colors,
            line_weight,
            subtype,
            tags: read_list(tags.as_deref(), "tags")?,
            scenes: read_list(scenes.as_deref(), "scenes")?,
            fields: fields
                .as_deref()
                .map(serde_json::from_str)
                .transpose()
                .map_err(|_| StoreError::Corrupt("A diagram's fields are damaged.".into()))?
                .unwrap_or_default(),
            content: StoredContent {
                elements,
                connections,
            },
        },
        revision,
    }))
}

/// A diagram's tags or scenes, from their column.
fn read_list<T: serde::de::DeserializeOwned>(json: Option<&str>, what: &str) -> Result<Vec<T>> {
    json.map_or_else(
        || Ok(Vec::new()),
        |text| {
            serde_json::from_str(text)
                .map_err(|_| StoreError::Corrupt(format!("A diagram's {what} are damaged.")))
        },
    )
}

/// A diagram's tags or scenes for their column: NULL when there are none.
fn list_json<T: serde::Serialize>(items: &[T]) -> Option<String> {
    (!items.is_empty()).then(|| serde_json::to_string(items).expect("lists serialise"))
}

pub(crate) fn insert_diagram(tx: &Transaction<'_>, diagram: &StoredDiagram) -> Result<()> {
    let m = &diagram.meta;
    tx.execute(
        "INSERT INTO diagrams (id, type, name, description, colors, line_weight, content_hash,
                               revision, next_version, created_at, updated_at,
                               subtype, tags, scenes, fields)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, 1, ?8, ?9, ?10, ?11, ?12, ?13)",
        params![
            m.id.0,
            m.diagram_type.as_str(),
            m.name,
            m.description,
            colors_json(&diagram.colors),
            diagram.line_weight.map(LineWeight::as_str),
            content_hash(diagram),
            m.created_at,
            m.updated_at,
            diagram.subtype,
            list_json(&diagram.tags),
            list_json(&diagram.scenes),
            fields_json(&diagram.fields),
        ],
    )?;
    insert_content(tx, &m.id, &diagram.content)
}

/// A diagram's own fields for their column: NULL when there are none.
fn fields_json(fields: &BTreeMap<String, Value>) -> Option<String> {
    (!fields.is_empty()).then(|| serde_json::to_string(fields).expect("fields serialise"))
}

pub(crate) fn insert_content(
    tx: &Transaction<'_>,
    id: &DiagramId,
    content: &StoredContent,
) -> Result<()> {
    let mut element = tx.prepare_cached(
        "INSERT INTO elements (diagram_id, id, ord, kind, label, description, parent_id, x, y,
                               width, height, props)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
    )?;
    for (ord, e) in content.elements.iter().enumerate() {
        element.execute(params![
            id.0,
            e.id.0,
            ord as i64,
            e.kind,
            e.label,
            e.description,
            e.parent_id.as_ref().map(|p| &p.0),
            e.x,
            e.y,
            e.width,
            e.height,
            props_json(&e.props)
        ])?;
    }
    let mut connection = tx.prepare_cached(
        "INSERT INTO connections (diagram_id, id, ord, source_id, target_id, props)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?;
    for (ord, c) in content.connections.iter().enumerate() {
        connection.execute(params![
            id.0,
            c.id.0,
            ord as i64,
            c.source_id.0,
            c.target_id.0,
            props_json(&c.props)
        ])?;
    }
    Ok(())
}

/// Writes `diagram` over the current record, which is at `revision`.
pub(crate) fn write_record(
    tx: &Transaction<'_>,
    diagram: &StoredDiagram,
    revision: i64,
) -> Result<()> {
    let m = &diagram.meta;
    let changed = tx.execute(
        "UPDATE diagrams SET name = ?2, description = ?3, colors = ?4, line_weight = ?5,
                content_hash = ?6, revision = revision + 1, updated_at = ?7,
                subtype = ?9, tags = ?10, scenes = ?11, fields = ?12
         WHERE id = ?1 AND revision = ?8",
        params![
            m.id.0,
            m.name,
            m.description,
            colors_json(&diagram.colors),
            diagram.line_weight.map(LineWeight::as_str),
            content_hash(diagram),
            now_rfc3339(),
            revision,
            diagram.subtype,
            list_json(&diagram.tags),
            list_json(&diagram.scenes),
            fields_json(&diagram.fields),
        ],
    )?;
    if changed == 0 {
        return Err(StoreError::Conflict);
    }
    tx.execute(
        "DELETE FROM elements WHERE diagram_id = ?1",
        params![m.id.0],
    )?;
    tx.execute(
        "DELETE FROM connections WHERE diagram_id = ?1",
        params![m.id.0],
    )?;
    insert_content(tx, &m.id, &diagram.content)
}

/// Records `diagram` as the next version, returning its number.
pub(crate) fn insert_version(
    tx: &Transaction<'_>,
    diagram: &StoredDiagram,
    description: Option<&str>,
) -> Result<i64> {
    let id = &diagram.meta.id;
    let version: i64 = tx.query_row(
        "UPDATE diagrams SET next_version = next_version + 1 WHERE id = ?1
         RETURNING next_version - 1",
        params![id.0],
        |r| r.get(0),
    )?;
    let description = description.map(str::trim).filter(|d| !d.is_empty());
    tx.execute(
        "INSERT INTO diagram_versions (diagram_id, version, saved_at, description, content_hash,
                                       snapshot)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            id.0,
            version,
            now_rfc3339(),
            description,
            content_hash(diagram),
            serde_json::to_string(&diagram_to_json(diagram)).expect("snapshots serialise")
        ],
    )?;
    Ok(version)
}
