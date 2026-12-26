//! An element's form: its fields, its look, and what it holds, or for an instance, what it's an
//! instance of.

use egui::{RichText, Ui};
use hiero_editor::theme::page_button;
use hiero_editor::widgets::{properties_header, properties_heading, select, text_field};
use hiero_structurizr::Workspace;
use hiero_structurizr::index::{ModelEntry, ModelType, index_model};
use hiero_structurizr::model::edits::{
    AddableType, Details, ElementFields, NodePlace, element_in, element_name_problem,
    first_deployable, type_label, with_details, with_element_fields, with_instance_of,
    with_new_deployment_node, with_new_element, with_new_infrastructure_node, with_new_instance,
    without_items,
};
use hiero_structurizr::model::styles::element_styles;
use hiero_structurizr::model::views::{ModelViewChoice, ModelViewKind, view_name};

use super::Edit;
use crate::c4_model::{ModelEditor, is_instance};

/// The view a software system or container opens, of what's in it, when it holds something.
fn opened_view(ws: &Workspace, id: &str) -> Option<ModelViewChoice> {
    let index = index_model(ws);
    let kind = match index.element(id)?.model_type {
        ModelType::SoftwareSystem => ModelViewKind::Container,
        ModelType::Container => ModelViewKind::Component,
        _ => return None,
    };
    let holds = index.elements().iter().any(|e| {
        e.parent_id.as_deref() == Some(id)
            && matches!(e.model_type, ModelType::Container | ModelType::Component)
    });
    holds.then(|| ModelViewChoice::of(kind, id))
}

impl ModelEditor {
    /// An element's properties; `header` with its type and what deletes it at the top, as on
    /// the Properties tab, or without, under the header the view's sidebar draws.
    pub(in crate::c4_model) fn element_form(
        &self,
        ui: &mut Ui,
        id: &str,
        header: bool,
    ) -> Option<Edit> {
        let ws = &self.workspace;
        let entry = index_model(ws).element(id)?.clone();
        if header && let Some(deleted) = self.element_header(ui, id, entry.model_type) {
            return Some(deleted);
        }
        if is_instance(entry.model_type) {
            return self.instance_form(ui, id, &entry);
        }
        let current = element_in(ws, id)?;
        let mut edit = self.element_fields(ui, id, entry.model_type, &current.fields);
        // Its look, from the workspace's styles, when there are some to choose from.
        edit = self.look_form(ui, id).or(edit);
        edit = self.details_form(ui, id, &current.details).or(edit);
        if !self.viewing {
            ui.add_space(12.0);
            edit = ui
                .horizontal_wrapped(|ui| add_inside(ui, ws, id, entry.model_type))
                .inner
                .or(edit);
        }
        self.relationships_form(ui, id).or(edit)
    }

    /// What heads an element's form. Its name is in the Name field (an instance's in Instance
    /// of): its type heads it, with what deletes it: an instance only leaves its environment,
    /// anything else leaves the model, with what it holds. Returns the model without it, once
    /// that's pressed.
    fn element_header(&self, ui: &mut Ui, id: &str, model_type: ModelType) -> Option<Edit> {
        let (label, hint) = if is_instance(model_type) {
            (
                "Remove from Environment",
                "Remove it from this environment, keeping what it's an instance of in the model",
            )
        } else {
            (
                "Delete from Model",
                "Delete it from the model, with what it holds, and so from every view",
            )
        };
        let kind = RichText::new(type_label(model_type)).weak();
        if self.viewing {
            ui.label(kind);
            return None;
        }
        let pressed = properties_header(
            ui,
            |ui| {
                ui.label(kind);
            },
            label,
            hint,
        );
        pressed.then(|| {
            let deleted = without_items(&self.workspace, &[id.to_owned()], &[]);
            let mut edit = Edit::choosing(deleted.workspace.clone(), None);
            edit.notice = Some(deleted.summary());
            edit
        })
    }

    /// An element's name, description, technology, and group, those its type has.
    fn element_fields(
        &self,
        ui: &mut Ui,
        id: &str,
        model_type: ModelType,
        fields: &ElementFields,
    ) -> Option<Edit> {
        let ws = &self.workspace;
        let mut edit = None;
        let with = |f: ElementFields, field: &str| {
            Edit::typed(with_element_fields(ws, id, &f), format!("{id}:{field}"))
        };
        if let Some(name) = text_field(
            ui,
            self.field_id(id, "name"),
            "Name",
            &fields.name,
            false,
            |name| element_name_problem(ws, id, name).map_or(Ok(()), Err),
        ) {
            edit = Some(with(
                ElementFields {
                    name,
                    ..fields.clone()
                },
                "name",
            ));
        }
        if let Some(description) = self.optional_text(
            ui,
            (id, "description"),
            "Description",
            fields.description.as_deref(),
            true,
        ) {
            edit = Some(with(
                ElementFields {
                    description,
                    ..fields.clone()
                },
                "description",
            ));
        }
        let technology_label = match model_type {
            ModelType::CustomElement => Some("Type"),
            ModelType::Container
            | ModelType::Component
            | ModelType::DeploymentNode
            | ModelType::InfrastructureNode => Some("Technology"),
            _ => None,
        };
        if let Some(label) = technology_label
            && let Some(technology) = self.optional_text(
                ui,
                (id, "technology"),
                label,
                fields.technology.as_deref(),
                false,
            )
        {
            edit = Some(with(
                ElementFields {
                    technology,
                    ..fields.clone()
                },
                "technology",
            ));
        }
        if model_type.is_static()
            && let Some(group) =
                self.optional_text(ui, (id, "group"), "Group", fields.group.as_deref(), false)
        {
            edit = Some(with(
                ElementFields {
                    group,
                    ..fields.clone()
                },
                "group",
            ));
        }
        edit
    }

    /// An instance's form: what it's an instance of, the view that opens, and its relationships.
    fn instance_form(&self, ui: &mut Ui, id: &str, entry: &ModelEntry) -> Option<Edit> {
        let ws = &self.workspace;
        let index = index_model(ws);
        let mut edit = None;
        let options: Vec<(String, String)> = index
            .elements()
            .iter()
            .filter(|e| {
                matches!(
                    e.model_type,
                    ModelType::Container | ModelType::SoftwareSystem
                )
            })
            .map(|e| {
                let label = match e.parent_id.as_deref().and_then(|p| index.element(p)) {
                    Some(system) => format!("{} ({})", e.name, system.name),
                    None => e.name.clone(),
                };
                (e.id.clone(), label)
            })
            .collect();
        if let Some(Some(of)) = select(
            ui,
            self.field_id(id, "of"),
            "Instance of",
            &entry.instance_of,
            None,
            &options,
        ) {
            edit = Some(Edit::to(with_instance_of(ws, id, &of)));
        }
        if let Some(description) = &entry.description {
            ui.add_space(8.0);
            ui.label(description);
        }
        // What it's an instance of opens a view of what's in it: that view, to edit.
        if let Some(choice) = entry
            .instance_of
            .as_deref()
            .and_then(|of| opened_view(ws, of))
        {
            ui.add_space(8.0);
            let label = format!(
                "{} {} View",
                if self.viewing { "Open" } else { "Edit" },
                choice.kind.label()
            );
            if page_button(ui, &label, false)
                .on_hover_text(view_name(ws, &choice))
                .clicked()
            {
                edit = Some(Edit {
                    show: Some(choice),
                    ..Edit::to(ws.clone())
                });
            }
        }
        if let Some(e) = self.relationships_form(ui, id) {
            edit = Some(e);
        }
        edit
    }

    /// An element's look, in its properties under a line: of the workspace's styles, the one
    /// setting its shape, and the one setting only its colours, each by the tag the element is
    /// given for it. Choosing one takes off the tag of any other in its group. Nothing shows
    /// when the workspace has no such styles.
    fn look_form(&self, ui: &mut Ui, id: &str) -> Option<Edit> {
        let ws = &self.workspace;
        let current = element_in(ws, id)?;
        let mut shapes: Vec<String> = Vec::new();
        let mut colors: Vec<String> = Vec::new();
        for style in element_styles(ws) {
            let group = if style.shape.is_some() {
                &mut shapes
            } else if style.background.is_some() || style.color.is_some() || style.stroke.is_some()
            {
                &mut colors
            } else {
                continue;
            };
            if !group.contains(&style.tag) {
                group.push(style.tag);
            }
        }
        if shapes.is_empty() && colors.is_empty() {
            return None;
        }
        // Under a line, after what's above it.
        ui.add_space(6.0);
        ui.separator();
        ui.add_space(2.0);
        properties_heading(ui, "Look and Feel");
        let tags = index_model(ws)
            .element(id)
            .map(|e| e.tags.clone())
            .unwrap_or_default();
        let chosen = |group: &[String]| tags.iter().rfind(|t| group.contains(t)).cloned();
        let pick = |group: &[String], next: Option<String>| {
            let mut labels: Vec<String> = current
                .details
                .labels
                .iter()
                .filter(|l| !group.contains(l))
                .cloned()
                .collect();
            labels.extend(next);
            Edit::to(with_details(
                ws,
                id,
                &Details {
                    labels,
                    ..current.details.clone()
                },
            ))
        };
        let mut edit = None;
        for (label, group) in [("Shape", &shapes), ("Color", &colors)] {
            if group.is_empty() {
                continue;
            }
            let options: Vec<(String, String)> =
                group.iter().map(|t| (t.clone(), t.clone())).collect();
            if let Some(next) = select(
                ui,
                self.field_id(id, &format!("look-{label}")),
                label,
                &chosen(group),
                Some("Default"),
                &options,
            ) {
                edit = Some(pick(group, next));
            }
        }
        edit
    }
}

/// The buttons that add what an element of `model_type` can hold.
fn add_inside(ui: &mut Ui, ws: &Workspace, id: &str, model_type: ModelType) -> Option<Edit> {
    let added = |new: Option<(Workspace, String)>| new.map(|(w, id)| Edit::choosing(w, Some(id)));
    match model_type {
        ModelType::SoftwareSystem => page_button(ui, "Add Container", false)
            .clicked()
            .then(|| with_new_element(ws, AddableType::Container, "Container", Some(id)))
            .and_then(added),
        ModelType::Container => page_button(ui, "Add Component", false)
            .clicked()
            .then(|| with_new_element(ws, AddableType::Component, "Component", Some(id)))
            .and_then(added),
        ModelType::DeploymentNode => {
            let mut edit = None;
            if page_button(ui, "Add Deployment Node", false).clicked() {
                edit = added(with_new_deployment_node(
                    ws,
                    &NodePlace::Node(id.to_owned()),
                ));
            }
            if page_button(ui, "Add Infrastructure Node", false).clicked() {
                edit = added(with_new_infrastructure_node(ws, id)).or(edit);
            }
            let deployable = first_deployable(ws);
            if ui
                .add_enabled_ui(deployable.is_some(), |ui| {
                    page_button(ui, "Add Instance", false)
                })
                .inner
                .on_hover_text("Deploy an instance of a container or software system here")
                .clicked()
                && let Some(of) = deployable
            {
                edit = added(with_new_instance(ws, id, &of)).or(edit);
            }
            edit
        }
        _ => None,
    }
}
