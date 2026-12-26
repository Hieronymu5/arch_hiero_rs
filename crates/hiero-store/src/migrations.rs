//! SQLite schema and migrations for the diagram store.

use hiero_core::file::{diagram_from_json, diagram_to_json};
use hiero_core::history::content_hash;
use hiero_core::model::DiagramId;
use rusqlite::{Connection, Transaction, params};
use serde_json::Value;

use crate::codec::read_record;

const MIGRATION_1: &str = r"
CREATE TABLE diagrams (
  id           TEXT PRIMARY KEY,
  type         TEXT NOT NULL CHECK (type IN ('conceptual', 'physical', 'deployed-component')),
  name         TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 100),
  description  TEXT CHECK (description IS NULL OR length(description) <= 1000),
  colors       TEXT CHECK (colors IS NULL OR json_valid(colors)),
  content_hash TEXT NOT NULL,
  revision     INTEGER NOT NULL DEFAULT 0,
  next_version INTEGER NOT NULL DEFAULT 1,
  created_at   TEXT NOT NULL,
  updated_at   TEXT NOT NULL
) STRICT;

CREATE TRIGGER diagrams_type_is_fixed BEFORE UPDATE OF type ON diagrams
WHEN NEW.type <> OLD.type
BEGIN SELECT RAISE(ABORT, 'A diagram''s type can''t be changed.'); END;

CREATE TABLE elements (
  diagram_id  TEXT NOT NULL REFERENCES diagrams(id) ON DELETE CASCADE,
  id          TEXT NOT NULL,
  ord         INTEGER NOT NULL,
  kind        TEXT NOT NULL,
  label       TEXT NOT NULL,
  description TEXT,
  parent_id   TEXT,
  x REAL NOT NULL,
  y REAL NOT NULL,
  width REAL,
  height REAL,
  props       TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(props)),
  PRIMARY KEY (diagram_id, id)
) STRICT;

CREATE TABLE connections (
  diagram_id TEXT NOT NULL REFERENCES diagrams(id) ON DELETE CASCADE,
  id         TEXT NOT NULL,
  ord        INTEGER NOT NULL,
  source_id  TEXT NOT NULL,
  target_id  TEXT NOT NULL,
  props      TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(props)),
  PRIMARY KEY (diagram_id, id)
) STRICT;

CREATE TABLE diagram_versions (
  diagram_id   TEXT NOT NULL REFERENCES diagrams(id) ON DELETE CASCADE,
  version      INTEGER NOT NULL CHECK (version >= 1),
  saved_at     TEXT NOT NULL,
  description  TEXT CHECK (description IS NULL OR length(description) <= 200),
  content_hash TEXT NOT NULL,
  snapshot     TEXT NOT NULL CHECK (json_valid(snapshot)),
  PRIMARY KEY (diagram_id, version)
) STRICT;

CREATE INDEX diagrams_by_name ON diagrams(name COLLATE NOCASE);
";

/// How thick elements' lines are; unset means the type's default.
const MIGRATION_2: &str = r"
ALTER TABLE diagrams ADD COLUMN line_weight TEXT
  CHECK (line_weight IS NULL OR line_weight IN ('thin', 'thick'));
";

/// Allows a medium line weight. SQLite can't change a column's CHECK, so the column is
/// replaced, keeping its values.
const MIGRATION_3: &str = r"
ALTER TABLE diagrams ADD COLUMN line_weight_3 TEXT
  CHECK (line_weight_3 IS NULL OR line_weight_3 IN ('thin', 'medium', 'thick'));
UPDATE diagrams SET line_weight_3 = line_weight;
ALTER TABLE diagrams DROP COLUMN line_weight;
ALTER TABLE diagrams RENAME COLUMN line_weight_3 TO line_weight;
";

/// The diagram each diagram is a sub diagram of. Deleting a diagram deletes its sub diagrams,
/// and theirs. It was filled in here from the elements' `subDiagramId`; since then it's set
/// only when a diagram is added as a sub diagram, and elements' links don't change it.
const MIGRATION_4: &str = r"
ALTER TABLE diagrams ADD COLUMN parent_diagram_id TEXT
  REFERENCES diagrams(id) ON DELETE CASCADE;
CREATE INDEX diagrams_by_parent ON diagrams(parent_diagram_id);
CREATE INDEX elements_by_sub_diagram ON elements(json_extract(props, '$.subDiagramId'))
  WHERE json_extract(props, '$.subDiagramId') IS NOT NULL;
UPDATE diagrams SET parent_diagram_id = (
  SELECT MIN(e.diagram_id) FROM elements e
  WHERE json_extract(e.props, '$.subDiagramId') = diagrams.id AND e.diagram_id <> diagrams.id
);
";

/// The size of each diagram's drawing area; unset means the default size.
const MIGRATION_5: &str = r"
ALTER TABLE diagrams ADD COLUMN canvas_width REAL CHECK (canvas_width IS NULL OR canvas_width > 0);
ALTER TABLE diagrams ADD COLUMN canvas_height REAL
  CHECK (canvas_height IS NULL OR canvas_height > 0);
";

/// Allows the C4 model's three types. SQLite can't change a column's CHECK, so the table is
/// rebuilt, keeping its rows; foreign keys are off while it is, so the rows that refer to
/// diagrams stay. Its trigger and indexes go with the old table and are made again.
const MIGRATION_6: &str = r"
CREATE TABLE diagrams_6 (
  id                TEXT PRIMARY KEY,
  type              TEXT NOT NULL CHECK (type IN ('conceptual', 'physical', 'deployed-component',
                                                  'c4-context', 'c4-container', 'c4-component')),
  name              TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 100),
  description       TEXT CHECK (description IS NULL OR length(description) <= 1000),
  colors            TEXT CHECK (colors IS NULL OR json_valid(colors)),
  content_hash      TEXT NOT NULL,
  revision          INTEGER NOT NULL DEFAULT 0,
  next_version      INTEGER NOT NULL DEFAULT 1,
  created_at        TEXT NOT NULL,
  updated_at        TEXT NOT NULL,
  line_weight       TEXT CHECK (line_weight IS NULL OR line_weight IN ('thin', 'medium', 'thick')),
  parent_diagram_id TEXT REFERENCES diagrams(id) ON DELETE CASCADE,
  canvas_width      REAL CHECK (canvas_width IS NULL OR canvas_width > 0),
  canvas_height     REAL CHECK (canvas_height IS NULL OR canvas_height > 0)
) STRICT;
INSERT INTO diagrams_6 (id, type, name, description, colors, content_hash, revision,
                        next_version, created_at, updated_at, line_weight, parent_diagram_id,
                        canvas_width, canvas_height)
  SELECT id, type, name, description, colors, content_hash, revision, next_version, created_at,
         updated_at, line_weight, parent_diagram_id, canvas_width, canvas_height
  FROM diagrams;
DROP TABLE diagrams;
ALTER TABLE diagrams_6 RENAME TO diagrams;

CREATE TRIGGER diagrams_type_is_fixed BEFORE UPDATE OF type ON diagrams
WHEN NEW.type <> OLD.type
BEGIN SELECT RAISE(ABORT, 'A diagram''s type can''t be changed.'); END;
CREATE INDEX diagrams_by_name ON diagrams(name COLLATE NOCASE);
CREATE INDEX diagrams_by_parent ON diagrams(parent_diagram_id);
";

/// Replaces the three C4 types with one, whose diagrams choose their level as a sub type kept
/// in a new column. Diagrams of the three old types are deleted, with their versions; a sub
/// diagram of one stays, as a diagram of its own. The table is rebuilt to change its CHECK, as
/// migration 6 did.
const MIGRATION_7: &str = r"
UPDATE diagrams SET parent_diagram_id = NULL
  WHERE parent_diagram_id IN (SELECT id FROM diagrams
                              WHERE type IN ('c4-context', 'c4-container', 'c4-component'));
DELETE FROM elements WHERE diagram_id IN (
  SELECT id FROM diagrams WHERE type IN ('c4-context', 'c4-container', 'c4-component'));
DELETE FROM connections WHERE diagram_id IN (
  SELECT id FROM diagrams WHERE type IN ('c4-context', 'c4-container', 'c4-component'));
DELETE FROM diagram_versions WHERE diagram_id IN (
  SELECT id FROM diagrams WHERE type IN ('c4-context', 'c4-container', 'c4-component'));
DELETE FROM diagrams WHERE type IN ('c4-context', 'c4-container', 'c4-component');

CREATE TABLE diagrams_7 (
  id                TEXT PRIMARY KEY,
  type              TEXT NOT NULL CHECK (type IN ('conceptual', 'physical', 'deployed-component',
                                                  'c4')),
  name              TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 100),
  description       TEXT CHECK (description IS NULL OR length(description) <= 1000),
  colors            TEXT CHECK (colors IS NULL OR json_valid(colors)),
  content_hash      TEXT NOT NULL,
  revision          INTEGER NOT NULL DEFAULT 0,
  next_version      INTEGER NOT NULL DEFAULT 1,
  created_at        TEXT NOT NULL,
  updated_at        TEXT NOT NULL,
  line_weight       TEXT CHECK (line_weight IS NULL OR line_weight IN ('thin', 'medium', 'thick')),
  parent_diagram_id TEXT REFERENCES diagrams(id) ON DELETE CASCADE,
  canvas_width      REAL CHECK (canvas_width IS NULL OR canvas_width > 0),
  canvas_height     REAL CHECK (canvas_height IS NULL OR canvas_height > 0),
  subtype           TEXT CHECK (subtype IS NULL OR length(subtype) > 0)
) STRICT;
INSERT INTO diagrams_7 (id, type, name, description, colors, content_hash, revision,
                        next_version, created_at, updated_at, line_weight, parent_diagram_id,
                        canvas_width, canvas_height)
  SELECT id, type, name, description, colors, content_hash, revision, next_version, created_at,
         updated_at, line_weight, parent_diagram_id, canvas_width, canvas_height
  FROM diagrams;
DROP TABLE diagrams;
ALTER TABLE diagrams_7 RENAME TO diagrams;

CREATE TRIGGER diagrams_type_is_fixed BEFORE UPDATE OF type ON diagrams
WHEN NEW.type <> OLD.type
BEGIN SELECT RAISE(ABORT, 'A diagram''s type can''t be changed.'); END;
CREATE INDEX diagrams_by_name ON diagrams(name COLLATE NOCASE);
CREATE INDEX diagrams_by_parent ON diagrams(parent_diagram_id);
";

/// Allows the flowchart type. The table is rebuilt to change its CHECK, as migration 6 did.
const MIGRATION_8: &str = r"
CREATE TABLE diagrams_8 (
  id                TEXT PRIMARY KEY,
  type              TEXT NOT NULL CHECK (type IN ('conceptual', 'physical', 'deployed-component',
                                                  'c4', 'flowchart')),
  name              TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 100),
  description       TEXT CHECK (description IS NULL OR length(description) <= 1000),
  colors            TEXT CHECK (colors IS NULL OR json_valid(colors)),
  content_hash      TEXT NOT NULL,
  revision          INTEGER NOT NULL DEFAULT 0,
  next_version      INTEGER NOT NULL DEFAULT 1,
  created_at        TEXT NOT NULL,
  updated_at        TEXT NOT NULL,
  line_weight       TEXT CHECK (line_weight IS NULL OR line_weight IN ('thin', 'medium', 'thick')),
  parent_diagram_id TEXT REFERENCES diagrams(id) ON DELETE CASCADE,
  canvas_width      REAL CHECK (canvas_width IS NULL OR canvas_width > 0),
  canvas_height     REAL CHECK (canvas_height IS NULL OR canvas_height > 0),
  subtype           TEXT CHECK (subtype IS NULL OR length(subtype) > 0)
) STRICT;
INSERT INTO diagrams_8 (id, type, name, description, colors, content_hash, revision,
                        next_version, created_at, updated_at, line_weight, parent_diagram_id,
                        canvas_width, canvas_height, subtype)
  SELECT id, type, name, description, colors, content_hash, revision, next_version, created_at,
         updated_at, line_weight, parent_diagram_id, canvas_width, canvas_height, subtype
  FROM diagrams;
DROP TABLE diagrams;
ALTER TABLE diagrams_8 RENAME TO diagrams;

CREATE TRIGGER diagrams_type_is_fixed BEFORE UPDATE OF type ON diagrams
WHEN NEW.type <> OLD.type
BEGIN SELECT RAISE(ABORT, 'A diagram''s type can''t be changed.'); END;
CREATE INDEX diagrams_by_name ON diagrams(name COLLATE NOCASE);
CREATE INDEX diagrams_by_parent ON diagrams(parent_diagram_id);
";

/// Allows the sequence type. The table is rebuilt to change its CHECK, as migration 8 did.
const MIGRATION_9: &str = r"
CREATE TABLE diagrams_9 (
  id                TEXT PRIMARY KEY,
  type              TEXT NOT NULL CHECK (type IN ('conceptual', 'physical', 'deployed-component',
                                                  'c4', 'flowchart', 'sequence')),
  name              TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 100),
  description       TEXT CHECK (description IS NULL OR length(description) <= 1000),
  colors            TEXT CHECK (colors IS NULL OR json_valid(colors)),
  content_hash      TEXT NOT NULL,
  revision          INTEGER NOT NULL DEFAULT 0,
  next_version      INTEGER NOT NULL DEFAULT 1,
  created_at        TEXT NOT NULL,
  updated_at        TEXT NOT NULL,
  line_weight       TEXT CHECK (line_weight IS NULL OR line_weight IN ('thin', 'medium', 'thick')),
  parent_diagram_id TEXT REFERENCES diagrams(id) ON DELETE CASCADE,
  canvas_width      REAL CHECK (canvas_width IS NULL OR canvas_width > 0),
  canvas_height     REAL CHECK (canvas_height IS NULL OR canvas_height > 0),
  subtype           TEXT CHECK (subtype IS NULL OR length(subtype) > 0)
) STRICT;
INSERT INTO diagrams_9 (id, type, name, description, colors, content_hash, revision,
                        next_version, created_at, updated_at, line_weight, parent_diagram_id,
                        canvas_width, canvas_height, subtype)
  SELECT id, type, name, description, colors, content_hash, revision, next_version, created_at,
         updated_at, line_weight, parent_diagram_id, canvas_width, canvas_height, subtype
  FROM diagrams;
DROP TABLE diagrams;
ALTER TABLE diagrams_9 RENAME TO diagrams;

CREATE TRIGGER diagrams_type_is_fixed BEFORE UPDATE OF type ON diagrams
WHEN NEW.type <> OLD.type
BEGIN SELECT RAISE(ABORT, 'A diagram''s type can''t be changed.'); END;
CREATE INDEX diagrams_by_name ON diagrams(name COLLATE NOCASE);
CREATE INDEX diagrams_by_parent ON diagrams(parent_diagram_id);
";

/// Allows the high level conceptual type. The table is rebuilt to change its CHECK, as
/// migration 8 did.
const MIGRATION_10: &str = r"
CREATE TABLE diagrams_10 (
  id                TEXT PRIMARY KEY,
  type              TEXT NOT NULL CHECK (type IN ('conceptual', 'physical', 'deployed-component',
                                                  'c4', 'flowchart', 'sequence',
                                                  'high-level-conceptual')),
  name              TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 100),
  description       TEXT CHECK (description IS NULL OR length(description) <= 1000),
  colors            TEXT CHECK (colors IS NULL OR json_valid(colors)),
  content_hash      TEXT NOT NULL,
  revision          INTEGER NOT NULL DEFAULT 0,
  next_version      INTEGER NOT NULL DEFAULT 1,
  created_at        TEXT NOT NULL,
  updated_at        TEXT NOT NULL,
  line_weight       TEXT CHECK (line_weight IS NULL OR line_weight IN ('thin', 'medium', 'thick')),
  parent_diagram_id TEXT REFERENCES diagrams(id) ON DELETE CASCADE,
  canvas_width      REAL CHECK (canvas_width IS NULL OR canvas_width > 0),
  canvas_height     REAL CHECK (canvas_height IS NULL OR canvas_height > 0),
  subtype           TEXT CHECK (subtype IS NULL OR length(subtype) > 0)
) STRICT;
INSERT INTO diagrams_10 (id, type, name, description, colors, content_hash, revision,
                         next_version, created_at, updated_at, line_weight, parent_diagram_id,
                         canvas_width, canvas_height, subtype)
  SELECT id, type, name, description, colors, content_hash, revision, next_version, created_at,
         updated_at, line_weight, parent_diagram_id, canvas_width, canvas_height, subtype
  FROM diagrams;
DROP TABLE diagrams;
ALTER TABLE diagrams_10 RENAME TO diagrams;

CREATE TRIGGER diagrams_type_is_fixed BEFORE UPDATE OF type ON diagrams
WHEN NEW.type <> OLD.type
BEGIN SELECT RAISE(ABORT, 'A diagram''s type can''t be changed.'); END;
CREATE INDEX diagrams_by_name ON diagrams(name COLLATE NOCASE);
CREATE INDEX diagrams_by_parent ON diagrams(parent_diagram_id);
";

/// Adds a diagram's tags and scenes, each a JSON list, left out when it has none.
const MIGRATION_11: &str = r"
ALTER TABLE diagrams ADD COLUMN tags TEXT CHECK (tags IS NULL OR json_valid(tags));
ALTER TABLE diagrams ADD COLUMN scenes TEXT CHECK (scenes IS NULL OR json_valid(scenes));
";

/// Adds a diagram's own fields for its type, such as a C4 diagram's Structurizr view, as one
/// JSON object, left out when it has none.
const MIGRATION_12: &str = r"
ALTER TABLE diagrams ADD COLUMN fields TEXT CHECK (fields IS NULL OR json_valid(fields));
";

/// Allows the C4 Model type. The table is rebuilt to change its CHECK, as migration 10 did.
const MIGRATION_13: &str = r"
CREATE TABLE diagrams_13 (
  id                TEXT PRIMARY KEY,
  type              TEXT NOT NULL CHECK (type IN ('conceptual', 'physical', 'deployed-component',
                                                  'c4', 'flowchart', 'sequence',
                                                  'high-level-conceptual', 'c4-model')),
  name              TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 100),
  description       TEXT CHECK (description IS NULL OR length(description) <= 1000),
  colors            TEXT CHECK (colors IS NULL OR json_valid(colors)),
  content_hash      TEXT NOT NULL,
  revision          INTEGER NOT NULL DEFAULT 0,
  next_version      INTEGER NOT NULL DEFAULT 1,
  created_at        TEXT NOT NULL,
  updated_at        TEXT NOT NULL,
  line_weight       TEXT CHECK (line_weight IS NULL OR line_weight IN ('thin', 'medium', 'thick')),
  parent_diagram_id TEXT REFERENCES diagrams(id) ON DELETE CASCADE,
  canvas_width      REAL CHECK (canvas_width IS NULL OR canvas_width > 0),
  canvas_height     REAL CHECK (canvas_height IS NULL OR canvas_height > 0),
  subtype           TEXT CHECK (subtype IS NULL OR length(subtype) > 0),
  tags              TEXT CHECK (tags IS NULL OR json_valid(tags)),
  scenes            TEXT CHECK (scenes IS NULL OR json_valid(scenes)),
  fields            TEXT CHECK (fields IS NULL OR json_valid(fields))
) STRICT;
INSERT INTO diagrams_13 (id, type, name, description, colors, content_hash, revision,
                         next_version, created_at, updated_at, line_weight, parent_diagram_id,
                         canvas_width, canvas_height, subtype, tags, scenes, fields)
  SELECT id, type, name, description, colors, content_hash, revision, next_version, created_at,
         updated_at, line_weight, parent_diagram_id, canvas_width, canvas_height, subtype, tags,
         scenes, fields
  FROM diagrams;
DROP TABLE diagrams;
ALTER TABLE diagrams_13 RENAME TO diagrams;

CREATE TRIGGER diagrams_type_is_fixed BEFORE UPDATE OF type ON diagrams
WHEN NEW.type <> OLD.type
BEGIN SELECT RAISE(ABORT, 'A diagram''s type can''t be changed.'); END;
CREATE INDEX diagrams_by_name ON diagrams(name COLLATE NOCASE);
CREATE INDEX diagrams_by_parent ON diagrams(parent_diagram_id);
";

/// The canvas grows with what's on a diagram, so its size is no longer kept: the columns go,
/// and the diagrams that had one are noted for `rehash_without_canvas`.
const MIGRATION_14: &str = r"
CREATE TABLE canvas_rehash AS
  SELECT id FROM diagrams WHERE canvas_width IS NOT NULL OR canvas_height IS NOT NULL;

CREATE TABLE diagrams_14 (
  id                TEXT PRIMARY KEY,
  type              TEXT NOT NULL CHECK (type IN ('conceptual', 'physical', 'deployed-component',
                                                  'c4', 'flowchart', 'sequence',
                                                  'high-level-conceptual', 'c4-model')),
  name              TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 100),
  description       TEXT CHECK (description IS NULL OR length(description) <= 1000),
  colors            TEXT CHECK (colors IS NULL OR json_valid(colors)),
  content_hash      TEXT NOT NULL,
  revision          INTEGER NOT NULL DEFAULT 0,
  next_version      INTEGER NOT NULL DEFAULT 1,
  created_at        TEXT NOT NULL,
  updated_at        TEXT NOT NULL,
  line_weight       TEXT CHECK (line_weight IS NULL OR line_weight IN ('thin', 'medium', 'thick')),
  parent_diagram_id TEXT REFERENCES diagrams(id) ON DELETE CASCADE,
  subtype           TEXT CHECK (subtype IS NULL OR length(subtype) > 0),
  tags              TEXT CHECK (tags IS NULL OR json_valid(tags)),
  scenes            TEXT CHECK (scenes IS NULL OR json_valid(scenes)),
  fields            TEXT CHECK (fields IS NULL OR json_valid(fields))
) STRICT;
INSERT INTO diagrams_14 (id, type, name, description, colors, content_hash, revision,
                         next_version, created_at, updated_at, line_weight, parent_diagram_id,
                         subtype, tags, scenes, fields)
  SELECT id, type, name, description, colors, content_hash, revision, next_version, created_at,
         updated_at, line_weight, parent_diagram_id, subtype, tags, scenes, fields
  FROM diagrams;
DROP TABLE diagrams;
ALTER TABLE diagrams_14 RENAME TO diagrams;

CREATE TRIGGER diagrams_type_is_fixed BEFORE UPDATE OF type ON diagrams
WHEN NEW.type <> OLD.type
BEGIN SELECT RAISE(ABORT, 'A diagram''s type can''t be changed.'); END;
CREATE INDEX diagrams_by_name ON diagrams(name COLLATE NOCASE);
CREATE INDEX diagrams_by_parent ON diagrams(parent_diagram_id);
";

/// ArchiMate 4 diagrams are a type too.
const MIGRATION_15: &str = r"
CREATE TABLE diagrams_15 (
  id                TEXT PRIMARY KEY,
  type              TEXT NOT NULL CHECK (type IN ('conceptual', 'physical', 'deployed-component',
                                                  'c4', 'flowchart', 'sequence',
                                                  'high-level-conceptual', 'c4-model',
                                                  'archimate')),
  name              TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 100),
  description       TEXT CHECK (description IS NULL OR length(description) <= 1000),
  colors            TEXT CHECK (colors IS NULL OR json_valid(colors)),
  content_hash      TEXT NOT NULL,
  revision          INTEGER NOT NULL DEFAULT 0,
  next_version      INTEGER NOT NULL DEFAULT 1,
  created_at        TEXT NOT NULL,
  updated_at        TEXT NOT NULL,
  line_weight       TEXT CHECK (line_weight IS NULL OR line_weight IN ('thin', 'medium', 'thick')),
  parent_diagram_id TEXT REFERENCES diagrams(id) ON DELETE CASCADE,
  subtype           TEXT CHECK (subtype IS NULL OR length(subtype) > 0),
  tags              TEXT CHECK (tags IS NULL OR json_valid(tags)),
  scenes            TEXT CHECK (scenes IS NULL OR json_valid(scenes)),
  fields            TEXT CHECK (fields IS NULL OR json_valid(fields))
) STRICT;
INSERT INTO diagrams_15 (id, type, name, description, colors, content_hash, revision,
                         next_version, created_at, updated_at, line_weight, parent_diagram_id,
                         subtype, tags, scenes, fields)
  SELECT id, type, name, description, colors, content_hash, revision, next_version, created_at,
         updated_at, line_weight, parent_diagram_id, subtype, tags, scenes, fields
  FROM diagrams;
DROP TABLE diagrams;
ALTER TABLE diagrams_15 RENAME TO diagrams;

CREATE TRIGGER diagrams_type_is_fixed BEFORE UPDATE OF type ON diagrams
WHEN NEW.type <> OLD.type
BEGIN SELECT RAISE(ABORT, 'A diagram''s type can''t be changed.'); END;
CREATE INDEX diagrams_by_name ON diagrams(name COLLATE NOCASE);
CREATE INDEX diagrams_by_parent ON diagrams(parent_diagram_id);
";

/// Entity relationship diagrams are a type too.
const MIGRATION_16: &str = r"
CREATE TABLE diagrams_16 (
  id                TEXT PRIMARY KEY,
  type              TEXT NOT NULL CHECK (type IN ('conceptual', 'physical', 'deployed-component',
                                                  'c4', 'flowchart', 'sequence',
                                                  'high-level-conceptual', 'c4-model',
                                                  'archimate', 'erd')),
  name              TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 100),
  description       TEXT CHECK (description IS NULL OR length(description) <= 1000),
  colors            TEXT CHECK (colors IS NULL OR json_valid(colors)),
  content_hash      TEXT NOT NULL,
  revision          INTEGER NOT NULL DEFAULT 0,
  next_version      INTEGER NOT NULL DEFAULT 1,
  created_at        TEXT NOT NULL,
  updated_at        TEXT NOT NULL,
  line_weight       TEXT CHECK (line_weight IS NULL OR line_weight IN ('thin', 'medium', 'thick')),
  parent_diagram_id TEXT REFERENCES diagrams(id) ON DELETE CASCADE,
  subtype           TEXT CHECK (subtype IS NULL OR length(subtype) > 0),
  tags              TEXT CHECK (tags IS NULL OR json_valid(tags)),
  scenes            TEXT CHECK (scenes IS NULL OR json_valid(scenes)),
  fields            TEXT CHECK (fields IS NULL OR json_valid(fields))
) STRICT;
INSERT INTO diagrams_16 (id, type, name, description, colors, content_hash, revision,
                         next_version, created_at, updated_at, line_weight, parent_diagram_id,
                         subtype, tags, scenes, fields)
  SELECT id, type, name, description, colors, content_hash, revision, next_version, created_at,
         updated_at, line_weight, parent_diagram_id, subtype, tags, scenes, fields
  FROM diagrams;
DROP TABLE diagrams;
ALTER TABLE diagrams_16 RENAME TO diagrams;

CREATE TRIGGER diagrams_type_is_fixed BEFORE UPDATE OF type ON diagrams
WHEN NEW.type <> OLD.type
BEGIN SELECT RAISE(ABORT, 'A diagram''s type can''t be changed.'); END;
CREATE INDEX diagrams_by_name ON diagrams(name COLLATE NOCASE);
CREATE INDEX diagrams_by_parent ON diagrams(parent_diagram_id);
";

/// The table no longer lists the types, so a new one needs no migration: the codec reads and
/// writes only the types `DiagramTypeId` has.
const MIGRATION_17: &str = r"
CREATE TABLE diagrams_17 (
  id                TEXT PRIMARY KEY,
  type              TEXT NOT NULL CHECK (length(type) > 0),
  name              TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 100),
  description       TEXT CHECK (description IS NULL OR length(description) <= 1000),
  colors            TEXT CHECK (colors IS NULL OR json_valid(colors)),
  content_hash      TEXT NOT NULL,
  revision          INTEGER NOT NULL DEFAULT 0,
  next_version      INTEGER NOT NULL DEFAULT 1,
  created_at        TEXT NOT NULL,
  updated_at        TEXT NOT NULL,
  line_weight       TEXT CHECK (line_weight IS NULL OR line_weight IN ('thin', 'medium', 'thick')),
  parent_diagram_id TEXT REFERENCES diagrams(id) ON DELETE CASCADE,
  subtype           TEXT CHECK (subtype IS NULL OR length(subtype) > 0),
  tags              TEXT CHECK (tags IS NULL OR json_valid(tags)),
  scenes            TEXT CHECK (scenes IS NULL OR json_valid(scenes)),
  fields            TEXT CHECK (fields IS NULL OR json_valid(fields))
) STRICT;
INSERT INTO diagrams_17 (id, type, name, description, colors, content_hash, revision,
                         next_version, created_at, updated_at, line_weight, parent_diagram_id,
                         subtype, tags, scenes, fields)
  SELECT id, type, name, description, colors, content_hash, revision, next_version, created_at,
         updated_at, line_weight, parent_diagram_id, subtype, tags, scenes, fields
  FROM diagrams;
DROP TABLE diagrams;
ALTER TABLE diagrams_17 RENAME TO diagrams;

CREATE TRIGGER diagrams_type_is_fixed BEFORE UPDATE OF type ON diagrams
WHEN NEW.type <> OLD.type
BEGIN SELECT RAISE(ABORT, 'A diagram''s type can''t be changed.'); END;
CREATE INDEX diagrams_by_name ON diagrams(name COLLATE NOCASE);
CREATE INDEX diagrams_by_parent ON diagrams(parent_diagram_id);
";

/// A hash covered a diagram's canvas size where it had one, so the hashes of those diagrams,
/// and of the versions that kept a size, are worked out again without it, and the versions'
/// snapshots written without it. A version that matched the diagram still does.
fn rehash_without_canvas(tx: &Transaction<'_>) -> Result<(), String> {
    let ids: Vec<String> = tx
        .prepare("SELECT id FROM canvas_rehash")
        .map_err(|e| e.to_string())?
        .query_map([], |row| row.get(0))
        .map_err(|e| e.to_string())?
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    for id in ids {
        if let Some(record) = read_record(tx, &DiagramId(id.clone())).map_err(|e| e.to_string())? {
            tx.execute(
                "UPDATE diagrams SET content_hash = ?2 WHERE id = ?1",
                params![id, content_hash(&record.diagram)],
            )
            .map_err(|e| e.to_string())?;
        }
    }
    tx.execute_batch("DROP TABLE canvas_rehash;")
        .map_err(|e| e.to_string())?;
    let versions: Vec<(String, i64, String)> = tx
        .prepare(
            "SELECT diagram_id, version, snapshot FROM diagram_versions
             WHERE json_extract(snapshot, '$.canvasWidth') IS NOT NULL
                OR json_extract(snapshot, '$.canvasHeight') IS NOT NULL",
        )
        .map_err(|e| e.to_string())?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .map_err(|e| e.to_string())?
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    for (id, version, snapshot) in versions {
        let value: Value = serde_json::from_str(&snapshot).map_err(|e| e.to_string())?;
        let diagram = diagram_from_json(&value).map_err(|e| e.0)?;
        tx.execute(
            "UPDATE diagram_versions SET content_hash = ?3, snapshot = ?4
             WHERE diagram_id = ?1 AND version = ?2",
            params![
                id,
                version,
                content_hash(&diagram),
                serde_json::to_string(&diagram_to_json(&diagram)).expect("snapshots serialise"),
            ],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

type MigrationHook = fn(&Transaction<'_>) -> Result<(), String>;

struct Migration {
    sql: &'static str,
    hook: Option<MigrationHook>,
}

impl Migration {
    const fn up(sql: &'static str) -> Self {
        Self { sql, hook: None }
    }

    const fn up_with_hook(sql: &'static str, hook: MigrationHook) -> Self {
        Self {
            sql,
            hook: Some(hook),
        }
    }
}

pub(crate) struct Migrations(&'static [Migration]);

impl Migrations {
    pub(crate) fn to_latest(&self, conn: &mut Connection) -> Result<(), String> {
        self.to_version(conn, self.0.len())
    }

    pub(crate) fn to_version(&self, conn: &mut Connection, target: usize) -> Result<(), String> {
        if target > self.0.len() {
            return Err(format!("unknown schema version {target}"));
        }
        let current: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .map_err(|e| e.to_string())?;
        if current < 0 {
            return Err(format!("invalid schema version {current}"));
        }
        let current = current as usize;
        if current > target {
            return Err(format!(
                "database schema version {current} is newer than supported version {target}"
            ));
        }
        for version in (current + 1)..=target {
            let migration = &self.0[version - 1];
            let tx = conn.transaction().map_err(|e| e.to_string())?;
            tx.execute_batch(migration.sql)
                .map_err(|e| format!("migration {version}: {e}"))?;
            if let Some(hook) = migration.hook {
                hook(&tx).map_err(|e| format!("migration {version}: {e}"))?;
            }
            tx.pragma_update(None, "user_version", version as i64)
                .map_err(|e| e.to_string())?;
            tx.commit().map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

const MIGRATIONS: &[Migration] = &[
    Migration::up(MIGRATION_1),
    Migration::up(MIGRATION_2),
    Migration::up(MIGRATION_3),
    Migration::up(MIGRATION_4),
    Migration::up(MIGRATION_5),
    Migration::up(MIGRATION_6),
    Migration::up(MIGRATION_7),
    Migration::up(MIGRATION_8),
    Migration::up(MIGRATION_9),
    Migration::up(MIGRATION_10),
    Migration::up(MIGRATION_11),
    Migration::up(MIGRATION_12),
    Migration::up(MIGRATION_13),
    Migration::up_with_hook(MIGRATION_14, rehash_without_canvas),
    Migration::up(MIGRATION_15),
    Migration::up(MIGRATION_16),
    Migration::up(MIGRATION_17),
];

pub(crate) fn migrations() -> Migrations {
    Migrations(MIGRATIONS)
}
