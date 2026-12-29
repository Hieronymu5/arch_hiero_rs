//! The panel beside a view: the properties and look of what's selected in it.

use egui::{RichText, Ui};
use hiero_structurizr::index::ModelType;
use hiero_structurizr::model::edits::type_label;
use hiero_structurizr::model::views::ModelViewKind;

use super::ModelEditor;

/// What's selected in a view, as the model has it.
pub(super) enum Selected {
    Element(String),
    Relationship(String),
}

impl ModelEditor {
    /// On the Properties tab of the sidebar of a view being edited, what's selected in it: an
    /// element's properties, with its look, or a relationship's.
    pub(super) fn side_ui(&mut self, ui: &mut Ui) {
        let Some(selected) = self.selected_in_view() else {
            if self.viewing {
                ui.label(
                    RichText::new("Select an element or relationship to edit its properties.")
                        .weak(),
                );
            } else {
                hiero_editor::theme::form_style(ui);
                if let Some(edit) = hiero_editor::editor::diagram_details_form(
                    ui,
                    self.salt,
                    &self.name,
                    self.description.as_deref(),
                    None,
                ) {
                    self.name.clone_from(&edit.name);
                    self.description.clone_from(&edit.description);
                    self.details_typed = Some(edit);
                }
            }
            return;
        };
        hiero_editor::theme::form_style(ui);
        // What's selected, and what takes it out of the view: as the Delete key does, deleting
        // it from the model, or, on a deployment view, removing it from the deployment, or
        // hiding a relationship copied onto instances.
        let (what, strong, action, hint) = self.side_header(&selected);
        if hiero_editor::widgets::properties_header(
            ui,
            |ui| {
                let text = RichText::new(&what);
                ui.label(if strong { text.strong() } else { text.weak() });
            },
            action,
            hint,
        ) {
            self.canvas.act(None, |eng| {
                eng.delete_selection();
            });
            return;
        }
        let edit = match selected {
            Selected::Relationship(id) => {
                let edit = self.relationship_form(ui, &id, false);
                // How its line is drawn on this view: kept on the view, under the arrow's own
                // id, which on a deployment view is the relationship copied onto instances.
                self.canvas.routing_ui(ui);
                edit
            }
            Selected::Element(id) => self.element_form(ui, &id, false),
        };
        // Beside the view, what's chosen in the tree, and the view, stay as they are.
        if let Some(mut edit) = edit {
            edit.choose = None;
            self.apply_edit(edit);
        }
        self.take_chosen_relationship(ui.ctx());
    }

    /// The header of what's selected in the view: what it is, whether that's in bold, and what
    /// takes it out of the view, with its hint.
    pub(super) fn side_header(
        &self,
        selected: &Selected,
    ) -> (String, bool, &'static str, &'static str) {
        let deployment = self
            .view
            .as_ref()
            .is_some_and(|v| v.kind == ModelViewKind::Deployment);
        let index = hiero_structurizr::index::index_model(&self.workspace);
        match selected {
            Selected::Element(id) => {
                let Some(entry) = index.element(id) else {
                    return (String::new(), false, "Remove", "");
                };
                let kind = type_label(entry.model_type).to_owned();
                let (action, hint) = match entry.model_type {
                    ModelType::ContainerInstance | ModelType::SoftwareSystemInstance => (
                        "Remove from Environment",
                        "Remove it from this environment, keeping what it's an instance of in the model",
                    ),
                    _ if deployment => ("Remove", "Remove it from this deployment"),
                    _ => (
                        "Delete from Model",
                        "Delete it from the model, with what it holds, and so from every view",
                    ),
                };
                (kind, false, action, hint)
            }
            Selected::Relationship(id) => {
                let title = index
                    .relationship(id)
                    .map(|r| {
                        let name = |e: &str| {
                            index
                                .element(e)
                                .map_or_else(|| e.to_owned(), |x| x.name.clone())
                        };
                        super::forms::relationship_title(
                            &name(&r.relationship.source_id),
                            &name(&r.relationship.destination_id),
                        )
                    })
                    .unwrap_or_default();
                // On a deployment view, one copied onto instances from the model's is only
                // hidden; one of the deployment's own is removed.
                let copied = deployment
                    && self
                        .canvas
                        .selected_arrow()
                        .and_then(|a| a.0.strip_prefix("r-").map(str::to_owned))
                        .is_none_or(|shown| {
                            index
                                .relationship(&shown)
                                .is_none_or(|r| r.relationship.linked_relationship_id.is_some())
                        });
                let (action, hint) = if copied {
                    (
                        "Hide from Diagram",
                        "Hide it from this deployment view without deleting it from the model",
                    )
                } else if deployment {
                    ("Remove", "Remove it from this deployment")
                } else {
                    (
                        "Delete from Model",
                        "Delete it from the model, and so from every view",
                    )
                };
                (title, true, action, hint)
            }
        }
    }
}
