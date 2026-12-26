//! A C4 model written out: as Structurizr DSL and JSON, and as a draw.io file of its views.

use std::collections::HashMap;

use hiero_core::export::drawio::{DrawioPage, FIRST_PAGE_ID, combine_pages};
use hiero_core::file::files_to_zip;
use hiero_core::model::{DiagramTypeId, ElementId};
use hiero_core::stored::ContentError;
use hiero_structurizr::dsl::write_dsl;
use hiero_structurizr::model::views::{all_views, as_shown, view_key};
use hiero_structurizr::{Workspace, write_workspace_json};

use super::view::{DrawnModelView, model_view};
use crate::ops;

/// The workspace `workspace` is written as, named `name`, as its DSL and JSON show it.
pub fn source_workspace(workspace: &Workspace, name: &str, description: Option<&str>) -> Workspace {
    let mut shown = workspace.clone();
    if shown.name.as_deref().is_none_or(|n| n.trim().is_empty()) {
        shown.name = Some(name.to_owned());
    }
    if shown.description.is_none()
        && let Some(d) = description
    {
        shown.description = Some(d.to_owned());
    }
    shown
}

/// The model written as Structurizr DSL, with what writing it left out.
pub fn model_dsl(workspace: &Workspace) -> (String, Vec<String>) {
    let written = write_dsl(&as_shown(workspace));
    (written.dsl, written.warnings)
}

/// The model as a zip Structurizr opens, named `name`: `workspace.dsl`, headed by what wasn't
/// exported as drawn, and `workspace.json`, which holds where each view's elements are. With
/// what wasn't exported as drawn.
pub fn model_structurizr_export(
    workspace: &Workspace,
    name: &str,
    today: &str,
) -> (Vec<u8>, Vec<String>) {
    let mut shown = as_shown(workspace);
    shown.name = Some(name.to_owned());
    let written = write_dsl(&shown);
    let notes = written.warnings;
    let mut header = vec![
        format!("// Exported from ArchHiero on {today}."),
        "// workspace.json beside it holds where each view’s elements are.".to_owned(),
    ];
    if !notes.is_empty() {
        header.push("//".into());
        header.push("// Not exported as drawn:".into());
        header.extend(
            notes
                .iter()
                .map(|n| format!("// - {}", n.replace('\n', " "))),
        );
    }
    header.push(String::new());
    let dsl = format!("{}\n{}", header.join("\n"), written.dsl);
    let json = write_workspace_json(&shown);
    (
        files_to_zip(&[
            ("workspace.dsl", dsl.as_bytes()),
            ("workspace.json", json.as_bytes()),
        ]),
        notes,
    )
}

/// Every view of the model as pages of one draw.io file, in the order of its tree, starting
/// with its context, each system or container that opens a view linking to that view's page.
pub fn model_drawio(workspace: &Workspace, now: &str) -> Result<String, ContentError> {
    let drawn: Vec<DrawnModelView> = all_views(workspace)
        .iter()
        .filter_map(|c| model_view(workspace, c, now))
        .collect();
    if drawn.is_empty() {
        return Err(ContentError("The model has no views to export yet.".into()));
    }
    let page_of: HashMap<String, String> = drawn
        .iter()
        .enumerate()
        .map(|(i, d)| {
            let key = view_key(&d.choice);
            let page = if i == 0 {
                FIRST_PAGE_ID.to_owned()
            } else {
                format!("view-{key}")
            };
            (key, page)
        })
        .collect();
    let mut pages = Vec::new();
    for d in &drawn {
        let file = ops(DiagramTypeId::C4).to_drawio(&d.diagram, None)?;
        let links: Vec<(ElementId, String)> = d
            .diagram
            .content
            .elements
            .iter()
            .filter_map(|e| {
                let opened = e.props.get("subDiagramId")?.as_str()?;
                Some((e.id.clone(), page_of.get(opened)?.clone()))
            })
            .collect();
        pages.push(DrawioPage {
            id: page_of[&view_key(&d.choice)].clone(),
            file,
            links,
        });
    }
    Ok(combine_pages(&pages))
}
