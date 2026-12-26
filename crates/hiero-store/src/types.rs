//! Public types returned by the diagram store.

use std::path::PathBuf;

use hiero_core::export::drawio::Stamp;
use hiero_core::model::{DiagramId, DiagramMeta, DiagramTypeId};
use hiero_core::stored::StoredDiagram;

/// What went wrong reading or writing the store.
#[derive(Debug)]
pub enum StoreError {
    Sqlite(rusqlite::Error),
    Migration(String),
    /// No diagram (or version) with that id.
    NotFound,
    /// The diagram changed since it was read, such as by an agent.
    Conflict,
    /// An import over a diagram of another type.
    TypeMismatch {
        name: String,
        existing: DiagramTypeId,
        incoming: DiagramTypeId,
    },
    /// Stored data that couldn't be read.
    Corrupt(String),
    /// A file that isn't an Arch Hiero database, such as another app's.
    NotOurs(PathBuf),
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Sqlite(e) => write!(f, "The database couldn't be used: {e}"),
            Self::Migration(e) => write!(f, "The database couldn't be upgraded: {e}"),
            Self::NotFound => f.write_str("That diagram doesn't exist. It may have been deleted."),
            Self::Conflict => {
                f.write_str("The diagram was changed somewhere else in the meantime.")
            }
            Self::TypeMismatch {
                name,
                existing,
                incoming,
            } => write!(
                f,
                "“{name}” is a {} diagram, but the file holds a {} diagram.",
                existing.label().to_lowercase(),
                incoming.label().to_lowercase()
            ),
            Self::Corrupt(e) => write!(f, "Stored data couldn't be read: {e}"),
            Self::NotOurs(path) => {
                write!(f, "{} isn't an Arch Hiero database.", path.display())
            }
        }
    }
}

impl std::error::Error for StoreError {}

impl From<rusqlite::Error> for StoreError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sqlite(error)
    }
}

pub type Result<T> = std::result::Result<T, StoreError>;

/// A diagram as stored, with the revision to pass back when changing it.
#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    pub diagram: StoredDiagram,
    pub revision: i64,
}

/// Whether a diagram's current record matches its latest version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Status {
    pub saved: bool,
    /// The newest version's number. Unset when every version was deleted.
    pub latest: Option<i64>,
}

impl Status {
    /// The version tag: "Release · v4" when the diagram matches its latest version, "Draft · v4"
    /// when it has changed since, or "Draft · no versions".
    pub fn label(self) -> String {
        match (self.saved, self.latest) {
            (true, Some(v)) => format!("Release · v{v}"),
            (false, Some(v)) => format!("Draft · v{v}"),
            (_, None) => "Draft · no versions".into(),
        }
    }

    /// Which version an export of the current diagram shows, for its legend: "Version 4"
    /// when it matches its latest version, "Draft after version 4" when it has changed since,
    /// or "Draft" before its first.
    pub fn version_text(self) -> String {
        match (self.saved, self.latest) {
            (true, Some(v)) => format!("Version {v}"),
            (false, Some(v)) => format!("Draft after version {v}"),
            (_, None) => "Draft".into(),
        }
    }

    /// The stamp for the legend of an export of the current diagram: today, and the version it
    /// matches or follows.
    pub fn stamp(self) -> Stamp {
        Stamp::today(self.version_text())
    }
}

/// A row in the list of diagrams.
#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    pub meta: DiagramMeta,
    pub status: Status,
    pub revision: i64,
    /// The diagram this one was added as a sub diagram of, if any. Deleting that one deletes
    /// this one with it.
    pub parent: Option<DiagramId>,
    /// The kind of diagram within its type, such as a C4 diagram's level, when it isn't the
    /// type's first.
    pub subtype: Option<String>,
}

impl Summary {
    /// The type's name with the diagram's sub type, such as "C4 - Container".
    pub fn type_label(&self) -> String {
        self.meta.diagram_type.label_with(self.subtype.as_deref())
    }
}

/// A row in a diagram's history.
#[derive(Debug, Clone, PartialEq)]
pub struct VersionSummary {
    pub version: i64,
    pub saved_at: String,
    pub description: Option<String>,
    /// Whether it has the same content as the current record.
    pub matches_current: bool,
}

/// What an import did.
#[derive(Debug, Clone, PartialEq)]
pub struct Imported {
    pub record: Record,
    /// Whether it replaced a diagram with the same id, rather than adding one.
    pub replaced: bool,
}
