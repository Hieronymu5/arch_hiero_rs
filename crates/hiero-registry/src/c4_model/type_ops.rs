//! The C4 Model type as the registry sees it, beside the types with elements of their own.

use std::collections::BTreeMap;

use hiero_core::export::drawio::Stamp;
use hiero_core::file_check;
use hiero_core::geometry::Rect;
use hiero_core::model::{DiagramTypeId, ElementId};
use hiero_core::scene::Scene;
use hiero_core::stored::{ContentError, StoredContent, StoredDiagram};
use hiero_structurizr::model::views::all_views;
use hiero_structurizr::model::{MAX_WORKSPACE_LENGTH, WORKSPACE_FIELD, to_stored};
use serde_json::{Map, Value};

use super::exports::model_drawio;
use super::view::{DrawnModelView, model_view};
use super::{starter_workspace, workspace_of};
use crate::{
    EditError, EditOp, EditOutcome, KindDescription, PropValue, SubDiagramStart, TypeOps, ops,
};

/// The C4 Model type, without its UI.
pub struct C4ModelOps;

pub static C4_MODEL: C4ModelOps = C4ModelOps;

/// The view a C4 model draws first: its context, or nothing for an empty one.
fn first_view(diagram: &StoredDiagram) -> Option<DrawnModelView> {
    let workspace = workspace_of(diagram);
    let choice = all_views(&workspace).into_iter().next()?;
    model_view(&workspace, &choice, &diagram.meta.updated_at)
}

const PROPS_DOC: &str = "A C4 model keeps a whole Structurizr workspace: its model of people, software systems, containers, components, custom elements, and deployment environments, with the relationships between them, and its views, drawn from the model. It has no elements of its own: change it with edit_c4_model, or replace it with replace_c4_model_source, and read it with get_c4_model_source or get_c4_model_view.";

impl TypeOps for C4ModelOps {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId::C4Model
    }

    fn color_fields(&self) -> &'static [(&'static str, &'static str)] {
        &[]
    }

    fn default_colors(&self) -> BTreeMap<String, String> {
        BTreeMap::new()
    }

    fn normalize_colors(&self, _: &BTreeMap<String, String>) -> BTreeMap<String, String> {
        BTreeMap::new()
    }

    fn new_content(&self) -> StoredContent {
        StoredContent::default()
    }

    fn validate(&self, content: &StoredContent) -> Result<(), ContentError> {
        if content.elements.is_empty() && content.connections.is_empty() {
            Ok(())
        } else {
            Err(ContentError(
                "A C4 model’s elements are in its model, so it has none of its own.".into(),
            ))
        }
    }

    fn rename_kinds(&self, _: &mut StoredContent) {}

    fn check_file_diagram(&self, diagram: &Map<String, Value>) -> Result<(), String> {
        file_check::check_workspace_diagram(diagram, hiero_structurizr::check_workspace_value)
    }

    fn arranged(
        &self,
        content: &StoredContent,
        _: &BTreeMap<String, String>,
    ) -> Result<StoredContent, ContentError> {
        Ok(content.clone())
    }

    fn layout(&self, _: &StoredDiagram) -> Result<Vec<(ElementId, Rect)>, ContentError> {
        Ok(Vec::new())
    }

    fn scene(&self, diagram: &StoredDiagram) -> Result<Scene, ContentError> {
        match first_view(diagram) {
            Some(d) => ops(DiagramTypeId::C4).scene(&d.diagram),
            // An empty model draws as an empty C4 diagram.
            None => ops(DiagramTypeId::C4).scene(&crate::new_diagram(
                DiagramTypeId::C4,
                &diagram.meta.name,
                None,
            )),
        }
    }

    fn palette(&self) -> Vec<KindDescription> {
        Vec::new()
    }

    fn props_doc(&self) -> String {
        PROPS_DOC.to_owned()
    }

    fn prop_values(&self) -> BTreeMap<&'static str, Vec<PropValue>> {
        BTreeMap::new()
    }

    fn apply(&self, _: &StoredDiagram, _: &[EditOp]) -> Result<EditOutcome, EditError> {
        Err(EditError {
            index: 0,
            message: "A C4 model has no elements of its own: change its model with edit_c4_model."
                .into(),
        })
    }

    fn sub_diagram_start(&self, _: &hiero_core::stored::StoredElement) -> Option<SubDiagramStart> {
        None
    }

    fn to_drawio(
        &self,
        diagram: &StoredDiagram,
        _: Option<&Stamp>,
    ) -> Result<String, ContentError> {
        model_drawio(&workspace_of(diagram), &diagram.meta.updated_at)
    }

    fn check_fields(&self, diagram: &StoredDiagram) -> Result<(), String> {
        if let Some(key) = diagram.fields.keys().find(|k| *k != WORKSPACE_FIELD) {
            return Err(format!("“{key}” isn’t a field a C4 Model diagram has."));
        }
        let Some(workspace) = diagram.fields.get(WORKSPACE_FIELD) else {
            return Ok(());
        };
        let text = workspace.to_string();
        if text.len() > MAX_WORKSPACE_LENGTH {
            return Err("“workspace” is too big: it can be at most 5 MB.".into());
        }
        hiero_structurizr::read_workspace_json(&text)
            .map(|_| ())
            .map_err(|e| format!("“workspace” isn’t a Structurizr workspace: {}", e.0))
    }

    fn to_svg(
        &self,
        diagram: &StoredDiagram,
        stamp: Option<&Stamp>,
    ) -> Result<String, ContentError> {
        match first_view(diagram) {
            Some(d) => ops(DiagramTypeId::C4).to_svg(&d.diagram, stamp),
            None => Err(ContentError("The model has no views to export yet.".into())),
        }
    }

    fn new_fields(&self) -> BTreeMap<String, Value> {
        BTreeMap::from([(WORKSPACE_FIELD.to_owned(), to_stored(&starter_workspace()))])
    }
}
