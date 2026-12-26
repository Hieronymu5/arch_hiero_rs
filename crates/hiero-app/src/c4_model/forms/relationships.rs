//! An element's relationships: the list of them, the one chosen as a form, and adding one.

use egui::{RichText, Ui};
use hiero_editor::theme::page_button;
use hiero_editor::widgets::{properties_header, properties_heading, select};
use hiero_structurizr::index::{ModelType, index_model};
use hiero_structurizr::model::edits::{
    RelationshipFields, can_relate, relationship_in, type_label, with_new_relationship,
    with_relationship_fields, without_items,
};
use hiero_structurizr::model::views::relationship_between;
use hiero_structurizr::workspace::{InteractionStyle, Relationship};

use super::{Edit, relationship_title};
use crate::c4_model::ModelEditor;

impl ModelEditor {
    /// The relationships from and to `id`, the one chosen as a form, and a way to add one.
    pub(super) fn relationships_form(&self, ui: &mut Ui, id: &str) -> Option<Edit> {
        ui.add_space(12.0);
        properties_heading(ui, "Relationships");
        self.relationship_list(ui, id);
        let mut edit = None;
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
            edit = self.add_relationship(ui, id).or(edit);
        }
        edit
    }

    /// The relationships from and to `id`, by what's at their other end. Clicking one chooses
    /// it, or no longer chooses it.
    fn relationship_list(&self, ui: &mut Ui, id: &str) {
        let ws = &self.workspace;
        let index = index_model(ws);
        let own: Vec<&Relationship> = index
            .relationships()
            .iter()
            .map(|r| &r.relationship)
            .filter(|r| r.source_id == id || r.destination_id == id)
            .collect();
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
                relationship_between(ws, &r.item.id).unwrap_or_else(|| r.item.id.clone());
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
    }

    /// A list of what `id` can have a relationship to, and the button that adds it.
    fn add_relationship(&self, ui: &mut Ui, id: &str) -> Option<Edit> {
        let ws = &self.workspace;
        let index = index_model(ws);
        let to_id = self.salt.with(("relate-to", id));
        let options: Vec<(String, String)> = index
            .elements()
            .iter()
            .filter(|e| e.id != id)
            .filter(|e| {
                can_relate(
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
        let mut target: Option<String> = ui.data(|d| d.get_temp::<Option<String>>(to_id)).flatten();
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
                Ok((w, _)) => return Some(Edit::to(w)),
                Err(problem) => {
                    return Some(Edit {
                        notice: Some(problem),
                        ..Edit::to(ws.clone())
                    });
                }
            }
        }
        None
    }

    /// A relationship's properties; `header` with its ends and what deletes it at the top, or
    /// without, under the header the view's sidebar draws.
    pub(in crate::c4_model) fn relationship_form(
        &self,
        ui: &mut Ui,
        rid: &str,
        header: bool,
    ) -> Option<Edit> {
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
        if let Some(description) = self.optional_text(
            ui,
            (rid, "description"),
            "Description",
            fields.description.as_deref(),
            false,
        ) {
            edit = Some(with(
                RelationshipFields {
                    description,
                    ..fields.clone()
                },
                "description",
            ));
        }
        if let Some(technology) = self.optional_text(
            ui,
            (rid, "technology"),
            "Technology",
            fields.technology.as_deref(),
            false,
        ) {
            edit = Some(with(
                RelationshipFields {
                    technology,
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
        self.details_form(ui, rid, &current.details).or(edit)
    }
}
