//! Diagram files read and checked: by the rules every file follows, and by its type's own.

use std::collections::BTreeSet;

use hiero_core::file::{
    DiagramFileError, SubDiagram, diagram_from_json, read_zip_files, without_icon_packs,
};
use hiero_core::file_check;
use hiero_core::model::{DiagramId, LineWeight};
use hiero_core::stored::StoredDiagram;
use serde_json::Value;

use crate::ops;

/// The diagram in a parsed diagram file, if the file follows every rule in
/// `hiero_core::file_check`. Otherwise, the message for the first rule it breaks.
pub fn diagram_from_file(file: &Value) -> Result<StoredDiagram, DiagramFileError> {
    let mut file = file.clone();
    if let Some(diagram) = file.get_mut("diagram") {
        without_icon_packs(diagram);
    }
    let file = &file;
    let (diagram, diagram_type) = file_check::check_file(file).map_err(DiagramFileError)?;
    let ops = ops(diagram_type);
    ops.check_file_diagram(diagram).map_err(DiagramFileError)?;
    let mut stored = diagram_from_json(&file["diagram"])?;
    // A file from before a kind was renamed is stored under the new name.
    ops.rename_kinds(&mut stored.content);
    // A line's bend from a prototype build before corners, which the check let through on a
    // type whose arrows bend, isn't kept: its corners hold the line's shape.
    for connection in &mut stored.content.connections {
        connection.props.remove("bend");
    }
    // A file that doesn't say how thick its lines are, such as the prototype's, gets medium
    // ones, as a new diagram does.
    if file["diagram"].get("lineWeight").is_none() {
        stored.set_line_weight(LineWeight::Medium);
    }
    // The file's rules include the type's own, so this only guards against the two drifting
    // apart and letting in a diagram the editor can't open.
    ops.validate(&stored.content)
        .map_err(|e| DiagramFileError(e.0))?;
    Ok(stored)
}

/// The diagram in a `.zip` diagram file, checked as `diagram_from_file` checks it.
pub fn read_diagram_file(bytes: &[u8]) -> Result<StoredDiagram, DiagramFileError> {
    Ok(read_diagram_files(bytes)?.diagram)
}

/// What a `.zip` diagram file holds: its diagram, and the sub diagrams exported with it.
#[derive(Debug, Clone, PartialEq)]
pub struct DiagramFile {
    pub diagram: StoredDiagram,
    /// Each after the diagram it's a sub diagram of.
    pub sub_diagrams: Vec<SubDiagram>,
}

/// The diagram in a `.zip` diagram file and its sub diagrams, each checked as
/// `diagram_from_file` checks it. Each sub diagram must be one of the diagram's, or of a sub
/// diagram before it.
pub fn read_diagram_files(bytes: &[u8]) -> Result<DiagramFile, DiagramFileError> {
    let (top, subs) = read_zip_files(bytes)?;
    diagram_files_from(&top, &subs)
}

/// The diagram file `top`, and the files of its sub diagrams, `subs`, each checked as
/// `diagram_from_file` checks it. Each sub diagram must be one of the diagram's, or of a sub
/// diagram before it.
pub fn diagram_files_from(top: &Value, subs: &[Value]) -> Result<DiagramFile, DiagramFileError> {
    let diagram = diagram_from_file(top)?;
    let mut ids: BTreeSet<DiagramId> = BTreeSet::from([diagram.meta.id.clone()]);
    let mut sub_diagrams = Vec::with_capacity(subs.len());
    for file in subs {
        let name = file["diagram"]["name"].as_str().unwrap_or("?");
        let at = |message: &str| DiagramFileError(format!("The sub diagram “{name}”: {message}"));
        let sub = diagram_from_file(file).map_err(|e| at(&e.0))?;
        let parent = file["parentId"]
            .as_str()
            .map(|p| DiagramId(p.to_owned()))
            .filter(|p| ids.contains(p))
            .ok_or_else(|| at("It isn’t under the diagram or another of its sub diagrams."))?;
        if !ids.insert(sub.meta.id.clone()) {
            return Err(at(&format!("The id {} is used twice.", sub.meta.id)));
        }
        sub_diagrams.push(SubDiagram {
            parent,
            diagram: sub,
        });
    }
    Ok(DiagramFile {
        diagram,
        sub_diagrams,
    })
}
