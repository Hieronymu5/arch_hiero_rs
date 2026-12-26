//! The Properties tab: what's chosen in the tree, as a form. While editing, each field changes
//! the model as it's typed, and buttons add to and delete from it; while viewing, the same
//! form shows, read-only. Follows the prototype's `model-properties.ts`,
//! `instance-properties.ts`, and `environment-properties.ts`.

mod element;
mod relationships;

use egui::{Id, RichText, Ui};
use hiero_editor::theme::page_button;
use hiero_editor::widgets::{properties_header, text_field};
use hiero_structurizr::Workspace;
use hiero_structurizr::model::edits::{
    AddableType, Details, NodePlace, copy_environment_name, environment_name_problem,
    new_environment_name, with_details, with_duplicated_environment, with_environment_name,
    with_new_deployment_node, with_new_element, with_new_environment, without_environment,
};
use hiero_structurizr::model::views::{ModelViewChoice, environment_id, environment_of_id};

use super::ModelEditor;

/// What a form did: a new model, typed into the field `group` when it's typing, and what to
/// choose in the tree after.
pub(super) struct Edit {
    workspace: Workspace,
    group: Option<String>,
    pub(super) choose: Option<Option<String>>,
    notice: Option<String>,
    /// A view to show, such as the one an instance's system or container opens.
    show: Option<ModelViewChoice>,
}

impl Edit {
    fn to(workspace: Workspace) -> Self {
        Self {
            workspace,
            group: None,
            choose: None,
            notice: None,
            show: None,
        }
    }

    fn typed(workspace: Workspace, group: String) -> Self {
        Self {
            group: Some(group),
            ..Self::to(workspace)
        }
    }

    fn choosing(workspace: Workspace, id: Option<String>) -> Self {
        Self {
            choose: Some(id),
            ..Self::to(workspace)
        }
    }
}

impl ModelEditor {
    /// The id of the field `field` of the item `item`, new once something other than typing changes
    /// the model, so what was typed gives way to what the model has.
    fn field_id(&self, item: &str, field: &str) -> Id {
        self.salt.with(("field", self.generation, item, field))
    }

    /// The text field `key` of the item `id`, which can be left empty. Returns what's typed, none
    /// when it's blank.
    fn optional_text(
        &self,
        ui: &mut Ui,
        (id, key): (&str, &str),
        label: &str,
        current: Option<&str>,
        multiline: bool,
    ) -> Option<Option<String>> {
        text_field(
            ui,
            self.field_id(id, key),
            label,
            current.unwrap_or_default(),
            multiline,
            |_| Ok(()),
        )
        .map(|text| Some(text.trim().to_owned()).filter(|t| !t.is_empty()))
    }

    /// While the model is edited, adding to its top, on the toolbar: a person, a software
    /// system, or an element, and a deployment environment, each chosen once it's added.
    pub(super) fn adds_toolbar(&mut self, ui: &mut Ui) {
        let mut edit: Option<Edit> = None;
        for (t, label) in [
            (AddableType::Person, "Add Person"),
            (AddableType::SoftwareSystem, "Add Software System"),
            (AddableType::CustomElement, "Add Element"),
        ] {
            if page_button(ui, label, false)
                .on_hover_text(format!(
                    "Add a {} to the model",
                    label.trim_start_matches("Add ").to_lowercase()
                ))
                .clicked()
                && let Some((w, id)) = with_new_element(&self.workspace, t, t.new_name(), None)
            {
                edit = Some(Edit::choosing(w, Some(id)));
            }
        }
        if page_button(ui, "Add Environment", false)
            .on_hover_text("Add a deployment environment, with its first deployment node")
            .clicked()
        {
            let name = new_environment_name(&self.workspace);
            let (w, _) = with_new_environment(&self.workspace, &name);
            edit = Some(Edit::choosing(w, Some(environment_id(&name))));
        }
        if let Some(edit) = edit {
            self.apply_edit(edit);
        }
    }

    pub(super) fn properties_ui(&mut self, ui: &mut Ui) {
        hiero_editor::theme::form_style(ui);
        let enabled = !self.viewing;
        let selected = self.selected.clone();
        let inner = ui.add_enabled_ui(enabled, |ui| match selected.as_deref() {
            None => {
                ui.label(
                    RichText::new(if self.viewing {
                        "Choose an element or an environment in the tree to see its properties."
                    } else {
                        "Choose an element or an environment in the tree to change it, or add one from the toolbar."
                    })
                    .weak(),
                );
                None
            }
            Some(id) => match environment_of_id(id) {
                Some(environment) => self.environment_form(ui, environment),
                None => self.element_form(ui, id, true),
            },
        });
        if let Some(edit) = inner.inner {
            self.apply_edit(edit);
        }
        self.take_chosen_relationship(ui.ctx());
    }

    /// Makes what a form did the model, and chooses in the tree what it says to.
    pub(super) fn apply_edit(&mut self, edit: Edit) {
        if let Some(notice) = edit.notice {
            self.notice = Some(notice);
        }
        let typing = edit.group.is_some();
        self.commit(edit.workspace, edit.group);
        if let Some(choose) = edit.choose {
            if let Some(id) = &choose {
                self.expand_to(id);
            }
            self.selected = choose;
            self.selected_relationship = None;
            self.view = None;
            self.redraw();
        }
        if !typing {
            self.generation += 1;
        }
        if let Some(choice) = edit.show {
            self.follow_to(choice);
        }
    }

    fn environment_form(&self, ui: &mut Ui, environment: &str) -> Option<Edit> {
        let ws = &self.workspace;
        let mut edit = None;
        // Its name is in the Name field: what it is heads the form, with what deletes it.
        if properties_header(
            ui,
            |ui| {
                ui.label(RichText::new("Deployment Environment").weak());
            },
            "Delete Environment",
            "Delete the environment, with all that's deployed in it",
        ) {
            let deleted = without_environment(ws, environment);
            let mut e = Edit::choosing(deleted.workspace.clone(), None);
            e.notice = Some(deleted.summary());
            return Some(e);
        }
        let validate = |name: &str| match environment_name_problem(ws, environment, name) {
            Some(p) => Err(p),
            None => Ok(()),
        };
        if let Some(name) = text_field(
            ui,
            self.field_id(environment, "name"),
            "Name",
            environment,
            false,
            validate,
        ) {
            let w = with_environment_name(ws, environment, &name);
            edit = Some(Edit::choosing(w, Some(environment_id(name.trim()))));
        }
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if page_button(ui, "Add Deployment Node", false).clicked()
                && let Some((w, id)) =
                    with_new_deployment_node(ws, &NodePlace::Environment(environment.to_owned()))
            {
                edit = Some(Edit::choosing(w, Some(id)));
            }
            if page_button(ui, "Duplicate", false)
                .on_hover_text("Copy the environment, with all that's deployed in it")
                .clicked()
            {
                let name = copy_environment_name(ws, environment);
                let w = with_duplicated_environment(ws, environment, &name);
                edit = Some(Edit::choosing(w, Some(environment_id(&name))));
            }
        });
        edit
    }

    /// An item's Structurizr details: its tags, link, properties, and perspectives, each
    /// property and perspective a row that can be added and removed, as the C4 type's.
    fn details_form(&self, ui: &mut Ui, id: &str, details: &Details) -> Option<Edit> {
        let shown = hiero_c4::model::ModelDetails {
            labels: details.labels.clone(),
            url: details.url.clone(),
            properties: details.properties.clone(),
            perspectives: details.perspectives.clone(),
            ..Default::default()
        };
        let changed = hiero_c4::structurizr_ui::details_fields(
            ui,
            self.field_id(id, "details"),
            &shown,
            "Tags",
        )?;
        let next = Details {
            labels: changed.labels,
            url: changed.url,
            properties: changed.properties,
            perspectives: changed.perspectives,
        };
        Some(Edit::typed(
            with_details(&self.workspace, id, &next),
            format!("{id}:details"),
        ))
    }

    /// The relationship chosen in a form this frame, kept apart from the model's changes.
    pub(super) fn take_chosen_relationship(&mut self, ctx: &egui::Context) {
        let key = self.salt.with("choose-relationship");
        if let Some(choice) = ctx.data_mut(|d| d.remove_temp::<Option<String>>(key)) {
            self.selected_relationship = choice;
        }
    }
}

/// How a relationship heads its properties, by its ends.
pub(super) fn relationship_title(source: &str, destination: &str) -> String {
    format!("Relationship from {source} to {destination}")
}
