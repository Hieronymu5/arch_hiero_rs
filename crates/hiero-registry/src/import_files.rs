//! What an import was given, read, following the prototype's `import-files.ts`: one of the
//! app's diagram zips, an Open Group ArchiMate Model Exchange `.xml` (alone or in a zip), read
//! as diagrams, or a Structurizr workspace, from a `workspace.dsl` or `workspace.json`,
//! picked alone or with the files it includes, or in a zip. A DSL with a `workspace.json`
//! beside it takes its layout from that, as Structurizr does.

use std::collections::BTreeMap;

use hiero_core::file::{DIAGRAM_FILE_ENTRY, zip_entries};
use hiero_core::structurizr::dsl::{DslFile, parse_dsl, text::to_base64};
use hiero_core::structurizr::layout::merge_layout;
use hiero_core::structurizr::{Workspace, read_workspace_json};

use crate::archimate_xml::{is_archimate_xml, read_archimate_xml};
use crate::{DiagramFile, read_diagram_files};

/// A Structurizr workspace, read from the files picked.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkspaceSource {
    pub workspace: Workspace,
    /// What reading its JSON left out, such as `model.people[].defaultTags`.
    pub ignored: Vec<String>,
    /// What reading it warned of, such as the DSL's documentation, a sentence each.
    pub warnings: Vec<String>,
    /// The workspace file's name, such as "workspace.dsl", to say where it came from.
    pub file_name: String,
    /// Whether it says where its views' elements are: a workspace's JSON does, and so does a
    /// DSL with a `workspace.json` beside it, whose layout it takes.
    pub has_layout: bool,
}

/// What the picked files hold: diagrams, with what wasn't imported as it was, a sentence each,
/// or a workspace.
#[derive(Debug, Clone, PartialEq)]
pub enum ImportSource {
    Diagram(Box<DiagramFile>, Vec<String>),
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
    if files.len() == 1 && is(first, "xml") {
        return read_archimate_xml_file(first, bytes);
    }
    // A file that's neither a workspace's DSL nor its JSON is read as a zip, which says if it
    // isn't one.
    if zips > 0 || (files.len() == 1 && !is(first, "dsl") && !is(first, "json")) {
        let entries = zip_entries(bytes).map_err(|e| e.0)?;
        if entries.iter().any(|(n, _)| n == DIAGRAM_FILE_ENTRY) {
            return read_diagram_files(bytes)
                .map(|d| ImportSource::Diagram(Box::new(d), Vec::new()))
                .map_err(|e| e.0);
        }
        // A zip of one ArchiMate model exchange file.
        let mut xml = entries.iter().filter(|(n, _)| is(n, "xml"));
        if let (Some((path, bytes)), None) = (xml.next(), xml.next())
            && std::str::from_utf8(bytes).is_ok_and(is_archimate_xml)
        {
            return read_archimate_xml_file(path.rsplit('/').next().unwrap_or(path), bytes);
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

/// The ArchiMate model exchange file `name`, holding `bytes`, read as diagrams.
fn read_archimate_xml_file(name: &str, bytes: &[u8]) -> Result<ImportSource, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| format!("{name} isn’t UTF-8 text."))?;
    let read = read_archimate_xml(text, &hiero_core::model::now_rfc3339())?;
    Ok(ImportSource::Diagram(Box::new(read.file), read.warnings))
}

/// The workspace among `files`: `workspace.dsl`, nearest the top, else the only `.dsl`, else
/// `workspace.json`, else the only `.json`.
fn read_workspace(files: &[(String, Vec<u8>)], none: &str) -> Result<ImportSource, String> {
    let (path, bytes) = pick(files, "dsl")
        .or_else(|| pick(files, "json"))
        .ok_or_else(|| none.to_owned())?;
    let file_name = path.rsplit('/').next().unwrap_or(path).to_owned();
    let text = std::str::from_utf8(bytes).map_err(|_| format!("{file_name} isn’t UTF-8 text."))?;
    if path.to_ascii_lowercase().ends_with(".json") {
        let read = read_workspace_json(text).map_err(|e| e.0)?;
        return Ok(ImportSource::Workspace(Box::new(WorkspaceSource {
            workspace: read.workspace,
            ignored: read.ignored,
            warnings: Vec::new(),
            file_name,
            has_layout: true,
        })));
    }
    // The other files, which the DSL may include: images as bytes, the rest as text.
    let others: BTreeMap<String, DslFile> = files
        .iter()
        .filter(|(p, _)| p != path)
        .map(|(p, b)| {
            let lower = p.to_ascii_lowercase();
            let image = [".png", ".jpg", ".jpeg", ".gif", ".svg", ".webp"]
                .iter()
                .any(|e| lower.ends_with(e));
            let file = match std::str::from_utf8(b) {
                Ok(t) if !image => DslFile::Text(t.to_owned()),
                _ => DslFile::Base64(to_base64(b)),
            };
            (p.clone(), file)
        })
        .collect();
    let read = parse_dsl(text, Some(path), &others)
        .map_err(|e| format!("{file_name} couldn’t be read: {e}."))?;
    let layout = layout_beside(path, files);
    let has_layout = layout.is_some();
    let workspace = match layout {
        Some(layout) => merge_layout(read.workspace, &layout),
        None => read.workspace,
    };
    Ok(ImportSource::Workspace(Box::new(WorkspaceSource {
        workspace,
        ignored: Vec::new(),
        warnings: read.warnings,
        file_name,
        has_layout,
    })))
}

/// The `workspace.json` beside the DSL at `path`, as Structurizr keeps a workspace's layout,
/// if there's one that reads.
fn layout_beside(path: &str, files: &[(String, Vec<u8>)]) -> Option<Workspace> {
    let folder = path.rfind('/').map_or("", |i| &path[..=i]);
    let wanted = format!("{folder}workspace.json").to_ascii_lowercase();
    let (_, bytes) = files
        .iter()
        .find(|(p, _)| p.to_ascii_lowercase() == wanted)?;
    let text = std::str::from_utf8(bytes).ok()?;
    read_workspace_json(text).ok().map(|r| r.workspace)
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

    #[test]
    fn reads_a_dsl_with_what_it_includes_and_the_layout_beside_it() {
        let dsl = b"workspace \"Shop\" {\n  model {\n    !include people.dsl\n    shop = softwareSystem \"Shop\"\n    user -> shop \"Uses\"\n  }\n  views {\n    systemLandscape Landscape {\n      include *\n    }\n  }\n}\n".to_vec();
        let people = b"user = person \"User\"\n".to_vec();
        let alone = read_import_files(&[
            ("shop/workspace.dsl".into(), dsl.clone()),
            ("shop/people.dsl".into(), people.clone()),
        ])
        .unwrap();
        let ImportSource::Workspace(source) = alone else {
            panic!("not a workspace");
        };
        assert!(!source.has_layout);
        assert_eq!(source.file_name, "workspace.dsl");
        let model = source.workspace.model.as_ref().unwrap();
        assert_eq!(model.people.as_ref().unwrap()[0].element.name, "User");

        // Beside the workspace.json Structurizr keeps its layout in, the elements go there.
        let layout = br#"{"model": {"people": [{"id": "9", "name": "User"}], "softwareSystems": [{"id": "8", "name": "Shop"}]},
            "views": {"systemLandscapeViews": [{"key": "Landscape", "elements": [{"id": "9", "x": 100, "y": 200}, {"id": "8", "x": 700, "y": 200}]}]}}"#.to_vec();
        let laid = read_import_files(&[
            ("shop/workspace.dsl".into(), dsl),
            ("shop/people.dsl".into(), people),
            ("shop/workspace.json".into(), layout),
        ])
        .unwrap();
        let ImportSource::Workspace(source) = laid else {
            panic!("not a workspace");
        };
        assert!(source.has_layout);
        let views = source.workspace.views.as_ref().unwrap();
        let landscape = &views.system_landscape_views.as_ref().unwrap()[0];
        let placed: Vec<(Option<f64>, Option<f64>)> = landscape
            .view
            .elements
            .iter()
            .flatten()
            .map(|e| (e.x, e.y))
            .collect();
        assert!(placed.contains(&(Some(100.0), Some(200.0))));
        assert!(placed.contains(&(Some(700.0), Some(200.0))));
    }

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
        assert_eq!(
            read_import_files(&[(
                "workspace.dsl".into(),
                b"workspace {\n  model {\n    a -> b\n  }\n}".to_vec()
            )])
            .unwrap_err(),
            "workspace.dsl couldn’t be read: The source element \"a\" does not exist at line 3."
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
