//! What an import was given, read, following the prototype's `import-files.ts`: one of the
//! app's diagram zips, or a Structurizr workspace, from a `workspace.json`, picked alone or in
//! a zip. A workspace written in Structurizr's DSL is recognised, but can't be read yet.

use hiero_core::file::{DIAGRAM_FILE_ENTRY, zip_entries};
use hiero_core::structurizr::{Workspace, read_workspace_json};

use crate::{DiagramFile, read_diagram_files};

/// A Structurizr workspace, read from the files picked.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkspaceSource {
    pub workspace: Workspace,
    /// What reading its JSON left out, such as `model.people[].defaultTags`.
    pub ignored: Vec<String>,
    /// What reading it warned of, a sentence each.
    pub warnings: Vec<String>,
    /// The workspace file's name, such as "workspace.json", to say where it came from.
    pub file_name: String,
    /// Whether it says where its views' elements are, as a workspace's JSON does.
    pub has_layout: bool,
}

/// What the picked files hold.
#[derive(Debug, Clone, PartialEq)]
pub enum ImportSource {
    Diagram(Box<DiagramFile>),
    Workspace(Box<WorkspaceSource>),
}

/// Reads `files`, each a name and its bytes, or says why they can't be read, as a sentence to
/// show.
pub fn read_import_files(files: &[(String, Vec<u8>)]) -> Result<ImportSource, String> {
    let is = |name: &str, extension: &str| {
        std::path::Path::new(name)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case(extension))
    };
    let zips = files.iter().filter(|(n, _)| is(n, "zip")).count();
    if zips > 0 && files.len() > 1 {
        return Err("Choose a zip file on its own.".into());
    }
    let Some((first, bytes)) = files.first() else {
        return Err("No file was chosen.".into());
    };
    // A file that's neither a workspace's DSL nor its JSON is read as a zip, which says if it
    // isn't one.
    if zips > 0 || (files.len() == 1 && !is(first, "dsl") && !is(first, "json")) {
        let entries = zip_entries(bytes).map_err(|e| e.0)?;
        if entries.iter().any(|(n, _)| n == DIAGRAM_FILE_ENTRY) {
            return read_diagram_files(bytes)
                .map(|d| ImportSource::Diagram(Box::new(d)))
                .map_err(|e| e.0);
        }
        return read_workspace(
            &entries,
            "The zip file has neither an Arch Hiero diagram.json nor a Structurizr workspace in it.",
        );
    }
    read_workspace(
        files,
        "The files hold no Structurizr .dsl or .json workspace.",
    )
}

/// The workspace among `files`: `workspace.dsl`, nearest the top, else the only `.dsl`, else
/// `workspace.json`, else the only `.json`.
fn read_workspace(files: &[(String, Vec<u8>)], none: &str) -> Result<ImportSource, String> {
    let (path, bytes) = pick(files, "dsl")
        .or_else(|| pick(files, "json"))
        .ok_or_else(|| none.to_owned())?;
    let file_name = path.rsplit('/').next().unwrap_or(path).to_owned();
    let text = std::str::from_utf8(bytes).map_err(|_| format!("{file_name} isn’t UTF-8 text."))?;
    if !path.to_ascii_lowercase().ends_with(".json") {
        return Err(format!(
            "{file_name} is a Structurizr DSL workspace, which can’t be imported yet. Export the workspace’s JSON from Structurizr, and import that."
        ));
    }
    let read = read_workspace_json(text).map_err(|e| e.0)?;
    Ok(ImportSource::Workspace(Box::new(WorkspaceSource {
        workspace: read.workspace,
        ignored: read.ignored,
        warnings: Vec::new(),
        file_name,
        has_layout: true,
    })))
}

/// The workspace file of `extension` among `files`, as `read_workspace` says, if any.
fn pick<'a>(files: &'a [(String, Vec<u8>)], extension: &str) -> Option<(&'a str, &'a [u8])> {
    let depth = |path: &str| path.split('/').count();
    let named = format!("workspace.{extension}");
    let found = files
        .iter()
        .filter(|(p, _)| {
            p.rsplit('/')
                .next()
                .unwrap_or(p)
                .eq_ignore_ascii_case(&named)
        })
        .min_by_key(|(p, _)| depth(p))
        .or_else(|| {
            let mut all = files
                .iter()
                .filter(|(p, _)| p.to_ascii_lowercase().ends_with(&format!(".{extension}")));
            match (all.next(), all.next()) {
                (Some(only), None) => Some(only),
                _ => None,
            }
        })?;
    Some((found.0.as_str(), found.1.as_slice()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workspace_json() -> Vec<u8> {
        br#"{"name": "Shop", "model": {"softwareSystems": [{"id": "1", "name": "Shop"}]}}"#.to_vec()
    }

    #[test]
    fn reads_a_workspaces_json_alone_or_in_a_zip() {
        let alone = read_import_files(&[("shop.json".into(), workspace_json())]).unwrap();
        let ImportSource::Workspace(source) = alone else {
            panic!("not a workspace");
        };
        assert_eq!(source.file_name, "shop.json");
        assert_eq!(source.workspace.name.as_deref(), Some("Shop"));

        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default();
        for (name, data) in [
            ("__MACOSX/._workspace.json", b"x".to_vec()),
            ("shop/notes.json", b"{}".to_vec()),
            ("shop/workspace.json", workspace_json()),
        ] {
            zip.start_file(name, options).unwrap();
            std::io::Write::write_all(&mut zip, &data).unwrap();
        }
        let bytes = zip.finish().unwrap().into_inner();
        let zipped = read_import_files(&[("shop.zip".into(), bytes)]).unwrap();
        assert!(matches!(zipped, ImportSource::Workspace(s) if s.file_name == "workspace.json"));
    }

    #[test]
    fn says_why_files_cant_be_read() {
        assert_eq!(
            read_import_files(&[("a.zip".into(), vec![]), ("b.json".into(), vec![])]).unwrap_err(),
            "Choose a zip file on its own."
        );
        assert!(
            read_import_files(&[("workspace.dsl".into(), b"workspace {}".to_vec())])
                .unwrap_err()
                .contains("can’t be imported yet")
        );
        assert_eq!(
            read_import_files(&[("x.json".into(), b"[]".to_vec())]).unwrap_err(),
            "The file isn’t a Structurizr workspace: it has no model and no views."
        );
        assert_eq!(
            read_import_files(&[("x.json".into(), vec![0xff, 0xfe])]).unwrap_err(),
            "x.json isn’t UTF-8 text."
        );
    }
}
