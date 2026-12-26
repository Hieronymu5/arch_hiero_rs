//! The tool that imports a diagram file.

use super::{
    Deserialize, HieroServer, Parameters, PathBuf, ToolResult, failure, schemars, store_failure,
    text, tool, tool_router,
};

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ImportParams {
    /// A .zip diagram file, as exported by Arch Hiero or its prototype; or an Open Group
    /// ArchiMate 3 Model Exchange .xml file (as Archi exports), or a .zip holding one.
    pub path: String,
}

#[tool_router(router = import_router, vis = "pub(super)")]
impl HieroServer {
    #[tool(
        description = "Imports a .zip diagram file: it replaces the diagram with the same id (which must be the same type), or is added as a new diagram. Sub diagrams in the file are imported the same way, a new one under its parent; nothing is imported if any would change a diagram's type. A file that breaks a rule is refused with the first problem, such as a field an element's kind doesn't have. Also imports an Open Group ArchiMate 3 Model Exchange .xml file (as Archi and other tools export them), or a .zip holding one: a model with one view becomes an ArchiMate diagram; a model with more becomes a Conceptual - High Level overview with a block for each view, grouped by the view's folder or by the domain most of its elements are in, each opening its view's ArchiMate diagram, a sub diagram of the overview. Its elements keep their places (1.2 times larger), nesting, and bendpoints; types ArchiMate 4 merged become their common kinds (such as an application service a service). Importing the same file again updates the diagrams it made. The result lists what wasn't imported as it was, such as an element of a type with no ArchiMate 4 kind, made a grouping."
    )]
    pub async fn import_diagram(&self, Parameters(p): Parameters<ImportParams>) -> ToolResult {
        use hiero_registry::import_files::{ImportSource, read_import_files};
        let path = PathBuf::from(&p.path);
        if !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("zip") || e.eq_ignore_ascii_case("xml"))
        {
            return Ok(failure("The path must be a .zip or .xml file."));
        }
        let name = path
            .file_name()
            .map_or_else(|| p.path.clone(), |n| n.to_string_lossy().into_owned());
        let (diagram, warnings) = match std::fs::read(&path)
            .map_err(|e| e.to_string())
            .and_then(|b| read_import_files(&[(name, b)]))
        {
            Ok(ImportSource::Diagram(d, warnings)) => (d, warnings),
            Ok(ImportSource::Workspace(_)) => {
                return Ok(failure(
                    "That's a Structurizr workspace: import it with import_structurizr.",
                ));
            }
            Err(m) => return Ok(failure(m)),
        };
        Ok(
            match self
                .with_store(|s| s.import_with_sub_diagrams(&diagram.diagram, &diagram.sub_diagrams))
            {
                Ok(imported) => {
                    let mut lines: Vec<String> = imported
                        .iter()
                        .map(|i| {
                            format!(
                                "{} “{}” ({}).",
                                if i.replaced { "Updated" } else { "Imported" },
                                i.record.diagram.meta.name,
                                i.record.diagram.meta.id
                            )
                        })
                        .collect();
                    if !warnings.is_empty() {
                        lines.push("Not imported as it was:".into());
                        lines.extend(warnings.iter().map(|w| format!("- {w}")));
                    }
                    text(lines.join("\n"))
                }
                Err(e) => store_failure(&e),
            },
        )
    }
}
