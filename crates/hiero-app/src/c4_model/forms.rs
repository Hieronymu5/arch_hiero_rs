//! The Properties tab: what's chosen in the tree, as a form. While editing, each field changes
//! the model as it's typed, and buttons add to and delete from it; while viewing, the same
//! form shows, read-only. Follows the prototype's `model-properties.ts`,
//! `instance-properties.ts`, and `environment-properties.ts`.

use std::collections::BTreeMap;

use egui::{Id, RichText, Ui};
use hiero_core::structurizr::Workspace;
use hiero_core::structurizr::index::{ModelType, index_model};
use hiero_core::structurizr::model::edits::{
    AddableType, Details, ElementFields, NodePlace, RelationshipFields, copy_environment_name,
    element_in, element_name_problem, environment_name_problem, first_deployable,
    new_environment_name, relationship_in, type_label, with_details, with_duplicated_environment,
    with_element_fields, with_environment_name, with_instance_of, with_new_deployment_node,
    with_new_element, with_new_environment, with_new_infrastructure_node, with_new_instance,
    with_new_relationship, with_relationship_fields, without_environment, without_items,
};
use hiero_core::structurizr::model::styles::element_styles;
use hiero_core::structurizr::model::views::{
    ModelViewChoice, ModelViewKind, environment_id, environment_of_id, view_name,
};
use hiero_core::structurizr::workspace::InteractionStyle;
use hiero_editor::theme::page_button;
use hiero_editor::widgets::{heading, properties_header, select, text_field};

use super::{ModelEditor, is_instance};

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

fn blank_none(text: &str) -> Option<String> {
    let t = text.trim();
    (!t.is_empty()).then(|| t.to_owned())
}

impl ModelEditor {
    fn field_id(&self, item: &str, field: &str) -> Id {
        self.salt.with(("field", self.generation, item, field))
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

    #[allow(clippy::too_many_lines)]
    /// An element's properties; `header` with its type and what deletes it at the top, as on
    /// the Properties tab, or without, under the header the view's sidebar draws.
    pub(super) fn element_form(&self, ui: &mut Ui, id: &str, header: bool) -> Option<Edit> {
        let ws = &self.workspace;
        let index = index_model(ws);
        let entry = index.element(id)?.clone();
        let mut edit: Option<Edit> = None;
        // Its name is in the Name field (an instance's in Instance of): its type heads the
        // form, with what deletes it: an instance only leaves its environment, anything else
        // leaves the model, with what it holds.
        if header {
            let (label, hint) = if is_instance(entry.model_type) {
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
            let kind = type_label(entry.model_type);
            if self.viewing {
                ui.label(RichText::new(kind).weak());
            } else if properties_header(
                ui,
                |ui| {
                    ui.label(RichText::new(kind).weak());
                },
                label,
                hint,
            ) {
                let deleted = without_items(ws, &[id.to_owned()], &[]);
                let mut e = Edit::choosing(deleted.workspace.clone(), None);
                e.notice = Some(deleted.summary());
                return Some(e);
            }
        }
        if is_instance(entry.model_type) {
            return self.instance_form(ui, id, &entry);
        }
        let current = element_in(ws, id)?;
        let fields = current.fields.clone();
        let name_check = |name: &str| match element_name_problem(ws, id, name) {
            Some(p) => Err(p),
            None => Ok(()),
        };
        let with_fields = |f: ElementFields, field: &str| {
            Edit::typed(with_element_fields(ws, id, &f), format!("{id}:{field}"))
        };
        if let Some(name) = text_field(
            ui,
            self.field_id(id, "name"),
            "Name",
            &fields.name,
            false,
            name_check,
        ) {
            edit = Some(with_fields(
                ElementFields {
                    name,
                    ..fields.clone()
                },
                "name",
            ));
        }
        let description = fields.description.clone().unwrap_or_default();
        if let Some(d) = text_field(
            ui,
            self.field_id(id, "description"),
            "Description",
            &description,
            true,
            |_| Ok(()),
        ) {
            edit = Some(with_fields(
                ElementFields {
                    description: blank_none(&d),
                    ..fields.clone()
                },
                "description",
            ));
        }
        let technology_label = match entry.model_type {
            ModelType::CustomElement => Some("Type"),
            ModelType::Container
            | ModelType::Component
            | ModelType::DeploymentNode
            | ModelType::InfrastructureNode => Some("Technology"),
            _ => None,
        };
        if let Some(label) = technology_label {
            let technology = fields.technology.clone().unwrap_or_default();
            if let Some(t) = text_field(
                ui,
                self.field_id(id, "technology"),
                label,
                &technology,
                false,
                |_| Ok(()),
            ) {
                edit = Some(with_fields(
                    ElementFields {
                        technology: blank_none(&t),
                        ..fields.clone()
                    },
                    "technology",
                ));
            }
        }
        if entry.model_type.is_static() {
            let group = fields.group.clone().unwrap_or_default();
            if let Some(g) = text_field(
                ui,
                self.field_id(id, "group"),
                "Group",
                &group,
                false,
                |_| Ok(()),
            ) {
                edit = Some(with_fields(
                    ElementFields {
                        group: blank_none(&g),
                        ..fields.clone()
                    },
                    "group",
                ));
            }
        }
        // Its look, from the workspace's styles, when there are some to choose from.
        if let Some(e) = self.look_form(ui, id) {
            edit = Some(e);
        }
        if let Some(e) = self.details_form(ui, id, &current.details) {
            edit = Some(e);
        }

        // What it holds, to add to.
        if !self.viewing {
            ui.add_space(12.0);
            ui.horizontal_wrapped(|ui| match entry.model_type {
                ModelType::SoftwareSystem => {
                    if page_button(ui, "Add Container", false).clicked()
                        && let Some((w, new)) =
                            with_new_element(ws, AddableType::Container, "Container", Some(id))
                    {
                        edit = Some(Edit::choosing(w, Some(new)));
                    }
                }
                ModelType::Container => {
                    if page_button(ui, "Add Component", false).clicked()
                        && let Some((w, new)) =
                            with_new_element(ws, AddableType::Component, "Component", Some(id))
                    {
                        edit = Some(Edit::choosing(w, Some(new)));
                    }
                }
                ModelType::DeploymentNode => {
                    if page_button(ui, "Add Deployment Node", false).clicked()
                        && let Some((w, new)) =
                            with_new_deployment_node(ws, &NodePlace::Node(id.to_owned()))
                    {
                        edit = Some(Edit::choosing(w, Some(new)));
                    }
                    if page_button(ui, "Add Infrastructure Node", false).clicked()
                        && let Some((w, new)) = with_new_infrastructure_node(ws, id)
                    {
                        edit = Some(Edit::choosing(w, Some(new)));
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
                        && let Some((w, new)) = with_new_instance(ws, id, &of)
                    {
                        edit = Some(Edit::choosing(w, Some(new)));
                    }
                }
                _ => {}
            });
        }

        // Its relationships.
        if let Some(e) = self.relationships_form(ui, id) {
            edit = Some(e);
        }
        edit
    }

    fn instance_form(
        &self,
        ui: &mut Ui,
        id: &str,
        entry: &hiero_core::structurizr::index::ModelEntry,
    ) -> Option<Edit> {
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

    /// An item's Structurizr details: its tags, link, and properties.
    fn details_form(&self, ui: &mut Ui, id: &str, details: &Details) -> Option<Edit> {
        let ws = &self.workspace;
        let mut edit = None;
        let with = |d: Details, field: &str| {
            Edit::typed(with_details(ws, id, &d), format!("{id}:{field}"))
        };
        let tags = details.labels.join(", ");
        if let Some(t) = text_field(ui, self.field_id(id, "tags"), "Tags", &tags, false, |_| {
            Ok(())
        }) {
            let labels = t
                .split(',')
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(str::to_owned)
                .collect();
            edit = Some(with(
                Details {
                    labels,
                    ..details.clone()
                },
                "tags",
            ));
        }
        let url = details.url.clone().unwrap_or_default();
        let url_check = |u: &str| {
            let u = u.trim();
            if u.is_empty() || u.starts_with("https://") || u.starts_with("http://") {
                Ok(())
            } else {
                Err("Enter a web address, starting with https://.".to_owned())
            }
        };
        if let Some(u) = text_field(ui, self.field_id(id, "url"), "Link", &url, false, url_check) {
            edit = Some(with(
                Details {
                    url: blank_none(&u),
                    ..details.clone()
                },
                "url",
            ));
        }
        // Properties, one a line, as "name = value".
        let properties: String = details
            .properties
            .iter()
            .map(|(k, v)| format!("{k} = {v}"))
            .collect::<Vec<_>>()
            .join("\n");
        let property_check = |text: &str| {
            for line in text.lines().filter(|l| !l.trim().is_empty()) {
                if !line.contains('=')
                    || line.split('=').next().is_some_and(|k| k.trim().is_empty())
                {
                    return Err(format!(
                        "Write each property as name = value: “{}”.",
                        line.trim()
                    ));
                }
            }
            Ok(())
        };
        if let Some(p) = text_field(
            ui,
            self.field_id(id, "properties"),
            "Properties",
            &properties,
            true,
            property_check,
        ) {
            let parsed: BTreeMap<String, String> = p
                .lines()
                .filter_map(|line| {
                    let (k, v) = line.split_once('=')?;
                    let (k, v) = (k.trim(), v.trim());
                    (!k.is_empty() && !v.is_empty()).then(|| (k.to_owned(), v.to_owned()))
                })
                .collect();
            edit = Some(with(
                Details {
                    properties: parsed,
                    ..details.clone()
                },
                "properties",
            ));
        }
        if !details.perspectives.is_empty() {
            ui.add_space(8.0);
            hiero_editor::theme::field_label(ui, "Perspectives", false);
            for p in &details.perspectives {
                let value = p
                    .value
                    .as_deref()
                    .map(|v| format!(": {v}"))
                    .unwrap_or_default();
                ui.label(format!("{}{value}", p.name));
            }
        }
        edit
    }

    /// The relationships from `id`, the one chosen as a form, and a way to add one.
    fn relationships_form(&self, ui: &mut Ui, id: &str) -> Option<Edit> {
        let ws = &self.workspace;
        let index = index_model(ws);
        let mut edit = None;
        let own: Vec<&hiero_core::structurizr::workspace::Relationship> = index
            .relationships()
            .iter()
            .map(|r| &r.relationship)
            .filter(|r| r.source_id == id || r.destination_id == id)
            .collect();
        ui.add_space(12.0);
        heading(ui, "Relationships");
        if own.is_empty() {
            ui.label(RichText::new("None yet.").weak());
        }
        let name_of = |e: &str| {
            index
                .element(e)
                .map_or_else(|| e.to_owned(), |x| x.name.clone())
        };
        let mut chosen: Option<Option<String>> = None;
        for r in &own {
            let (arrow, other) = if r.source_id == id {
                ("→", name_of(&r.destination_id))
            } else {
                ("←", name_of(&r.source_id))
            };
            let text = r
                .description
                .as_deref()
                .map(|d| format!(": {d}"))
                .unwrap_or_default();
            // One implied by another, or copied onto instances, is changed as that one.
            let original =
                hiero_core::structurizr::model::views::relationship_between(ws, &r.item.id)
                    .unwrap_or_else(|| r.item.id.clone());
            let implied = if original == r.item.id {
                ""
            } else {
                " (implied)"
            };
            let selected = self.selected_relationship.as_deref() == Some(original.as_str());
            // Choosing one is allowed while viewing, to see it.
            let response = ui.add_enabled_ui(true, |ui| {
                ui.selectable_label(selected, format!("{arrow} {other}{text}{implied}"))
            });
            if response.inner.clicked() {
                chosen = Some((!selected).then(|| original.clone()));
            }
        }
        if let Some(choice) = chosen {
            // Chosen outside the commit, as it changes nothing in the model.
            ui.ctx()
                .data_mut(|d| d.insert_temp(self.salt.with("choose-relationship"), choice));
        }
        if let Some(rid) = self.selected_relationship.as_deref() {
            ui.add_space(8.0);
            egui::Frame::group(ui.style()).show(ui, |ui| {
                if let Some(e) = self.relationship_form(ui, rid, true) {
                    edit = Some(e);
                }
            });
        }
        if !self.viewing {
            ui.add_space(8.0);
            let to_id = self.salt.with(("relate-to", id));
            let options: Vec<(String, String)> = index
                .elements()
                .iter()
                .filter(|e| e.id != id)
                .filter(|e| {
                    hiero_core::structurizr::model::edits::can_relate(
                        index
                            .element(id)
                            .map_or(ModelType::CustomElement, |x| x.model_type),
                        e.model_type,
                    )
                })
                .map(|e| {
                    (
                        e.id.clone(),
                        format!("{} ({})", e.name, type_label(e.model_type)),
                    )
                })
                .collect();
            // Kept as it's stored, an Option: read as a String, it would never be found.
            let mut target: Option<String> =
                ui.data(|d| d.get_temp::<Option<String>>(to_id)).flatten();
            if let Some(changed) = select(
                ui,
                to_id.with("select"),
                "Add a relationship to",
                &target,
                Some("Choose…"),
                &options,
            ) {
                target = changed;
                ui.data_mut(|d| d.insert_temp(to_id, target.clone()));
            }
            // Always there, and enabled once there's something chosen to relate to.
            let add = ui
                .add_enabled_ui(target.is_some(), |ui| {
                    page_button(ui, "Add Relationship", false)
                })
                .inner;
            if let Some(target) = target
                && add.clicked()
            {
                // Added, the choice goes back to Choose….
                ui.data_mut(|d| d.remove::<Option<String>>(to_id));
                match with_new_relationship(ws, id, &target, None) {
                    Ok((w, _)) => edit = Some(Edit::to(w)),
                    Err(problem) => {
                        edit = Some(Edit {
                            notice: Some(problem),
                            ..Edit::to(ws.clone())
                        });
                    }
                }
            }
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
        heading(ui, "Look");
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

    /// A relationship's properties, to change, and a way to delete it.
    /// A relationship's properties; `header` with its ends and what deletes it at the top, or
    /// without, under the header the view's sidebar draws.
    pub(super) fn relationship_form(&self, ui: &mut Ui, rid: &str, header: bool) -> Option<Edit> {
        let ws = &self.workspace;
        let current = relationship_in(ws, rid)?;
        let mut edit = None;
        if header {
            let title = relationship_title(&current.source_name, &current.destination_name);
            if self.viewing {
                ui.label(RichText::new(title).strong());
            } else if properties_header(
                ui,
                |ui| {
                    ui.label(RichText::new(&title).strong());
                },
                "Delete from Model",
                "Delete it from the model, and so from every view",
            ) {
                let deleted = without_items(ws, &[], &[rid.to_owned()]);
                let mut e = Edit::to(deleted.workspace.clone());
                e.notice = Some(deleted.summary());
                return Some(e);
            }
        }
        let fields = current.fields.clone();
        let with = |f: RelationshipFields, field: &str| {
            Edit::typed(
                with_relationship_fields(ws, rid, &f),
                format!("{rid}:{field}"),
            )
        };
        let description = fields.description.clone().unwrap_or_default();
        if let Some(d) = text_field(
            ui,
            self.field_id(rid, "description"),
            "Description",
            &description,
            false,
            |_| Ok(()),
        ) {
            edit = Some(with(
                RelationshipFields {
                    description: blank_none(&d),
                    ..fields.clone()
                },
                "description",
            ));
        }
        let technology = fields.technology.clone().unwrap_or_default();
        if let Some(t) = text_field(
            ui,
            self.field_id(rid, "technology"),
            "Technology",
            &technology,
            false,
            |_| Ok(()),
        ) {
            edit = Some(with(
                RelationshipFields {
                    technology: blank_none(&t),
                    ..fields.clone()
                },
                "technology",
            ));
        }
        let styles = [
            (InteractionStyle::Synchronous, "Synchronous".to_owned()),
            (InteractionStyle::Asynchronous, "Asynchronous".to_owned()),
        ];
        if let Some(Some(style)) = select(
            ui,
            self.field_id(rid, "style"),
            "Interaction",
            &Some(fields.interaction_style),
            None,
            &styles,
        ) {
            edit = Some(Edit::to(with_relationship_fields(
                ws,
                rid,
                &RelationshipFields {
                    interaction_style: style,
                    ..fields.clone()
                },
            )));
        }
        if let Some(e) = self.details_form(ui, rid, &current.details) {
            edit = Some(e);
        }
        edit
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
