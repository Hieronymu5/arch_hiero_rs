//! Creating, importing, and deleting diagrams, and applying their settings.

use std::collections::HashMap;

use hiero_store::Imported;

use super::{
    App, DOMAIN_LETTERS, DetailsTab, DiagramId, DiagramSnapshot, DiagramTag, DiagramTypeId, Dialog,
    Instant, Kind, Outcome, Page, Path, PathBuf, Request, SHOW_ENTITY_ATTRIBUTES, StoredDiagram,
    import_message, scene_of, untag_connections, untag_elements, validate_description,
    validate_name,
};
use hiero_core::icon_packs::IconPack;

impl App {
    pub fn create(&mut self) {
        let form = self.form.clone();
        let Some(diagram_type) = form.diagram_type else {
            return;
        };
        let mut diagram =
            hiero_registry::new_diagram(diagram_type, &form.name, Some(form.description.clone()));
        if let Some(subtype) = &form.subtype {
            diagram.set_subtype(subtype);
        }
        if diagram_type == DiagramTypeId::Physical {
            IconPack::set(&mut diagram.fields, &form.icon_packs);
        }
        if let Some((for_type, content)) = &form.starting
            && Some(*for_type) == form.diagram_type
        {
            diagram.content = content.clone();
        }
        // A diagram added for an element is a sub diagram of the element's diagram.
        let parent = form.opened_from.as_ref().map(|(from, _)| from.clone());
        match self.worker.call(|reply| Request::Create {
            diagram,
            parent,
            reply,
        }) {
            Ok(record) => {
                // The next diagram added starts as this type.
                self.new_type = diagram_type;
                let id = record.diagram.meta.id;
                let mut unlinked = false;
                match form.opened_from {
                    // The element it's for opens it, and Back goes back to the element's
                    // diagram.
                    Some((from, element)) => {
                        // The element may have gone while the form was open, such as by an agent.
                        unlinked = !self
                            .open
                            .as_mut()
                            .filter(|o| o.record.meta.id == from)
                            .is_some_and(|o| o.editor.link_diagram(&element, Some(id.clone())));
                        // Opening the new diagram saves this one first.
                        self.collect_changes();
                        self.page = self.back.pop().unwrap_or(Page::List);
                    }
                    None => {
                        self.back.clear();
                        self.page = Page::List;
                    }
                }
                self.refresh_list();
                self.open_diagram(&id, false);
                if unlinked
                    && let Some(open) = self.open.as_mut().filter(|o| o.record.meta.id == id)
                {
                    open.notice = Some((
                        Kind::Warning,
                        "The element this diagram was for is gone, so nothing opens it.".into(),
                    ));
                }
            }
            Err(e) => self.form.error = Some(format!("The diagram couldn't be saved. {e}")),
        }
    }

    /// The open diagram with the Settings page's changes: its details, appearance, tags, and
    /// scenes as they are there, and its elements taken out of the tags deleted there.
    pub fn settings_applied(&self) -> Option<StoredDiagram> {
        let form = &self.form;
        let open = self.open.as_ref()?;
        let mut record = open.record.clone();
        let ops = hiero_registry::ops(record.meta.diagram_type);
        record.meta.name = form.name.trim().to_owned();
        record.meta.description =
            Some(form.description.trim().to_owned()).filter(|d| !d.is_empty());
        record.colors = ops.normalize_colors(&form.colors);
        if let Some(weight) = form.line_weight
            && record.meta.diagram_type != DiagramTypeId::C4Model
        {
            record.set_line_weight(weight);
        }
        // A C4 model's Compact and line thickness are kept in its workspace.
        if record.meta.diagram_type == DiagramTypeId::C4Model {
            use hiero_structurizr::model::display::{ModelDisplay, with_display};
            use hiero_structurizr::model::{WORKSPACE_FIELD, to_stored};
            let workspace = hiero_registry::c4_model::workspace_of(&record);
            let display = ModelDisplay {
                compact: form.c4.compact,
                line_weight: form
                    .line_weight
                    .unwrap_or(hiero_core::model::LineWeight::Medium),
            };
            let next = with_display(&workspace, display);
            if next != workspace {
                record
                    .fields
                    .insert(WORKSPACE_FIELD.to_owned(), to_stored(&next));
            }
        }
        if let Some(subtype) = &form.subtype {
            record.set_subtype(subtype);
        }
        // A C4 diagram's own settings, from Appearance and the Structurizr tab.
        if record.meta.diagram_type == DiagramTypeId::C4 {
            let ids: Vec<&str> = record
                .content
                .elements
                .iter()
                .map(|e| e.id.0.as_str())
                .collect();
            let fields = form.c4.fields(record.subtype(), &ids);
            record.fields = fields;
        }
        if let Some(shown) = form.entity_attributes {
            record.set_flag(SHOW_ENTITY_ATTRIBUTES, shown);
        }
        if record.meta.diagram_type == DiagramTypeId::Archimate {
            record.set_flag(DOMAIN_LETTERS, form.domain_letters);
        }
        if record.meta.diagram_type == DiagramTypeId::Physical {
            IconPack::set(&mut record.fields, &form.icon_packs);
        }
        for gone in open
            .record
            .tags
            .iter()
            .filter(|t| !form.tags.tags.iter().any(|kept| kept.id == t.id))
        {
            untag_elements(&mut record.content.elements, &gone.id);
            untag_connections(&mut record.content.connections, &gone.id);
        }
        record.tags = form
            .tags
            .tags
            .iter()
            .map(|t| DiagramTag {
                id: t.id.clone(),
                name: t.name.trim().to_owned(),
            })
            .collect();
        record.scenes = form
            .tags
            .scenes
            .iter()
            .map(|s| scene_of(s.id.clone(), &s.name, &s.tags, &record.tags))
            .collect();
        Some(record)
    }

    /// Whether anything has been changed on the Settings page since it was opened, which Back
    /// applies.
    pub fn settings_changed(&self) -> bool {
        self.open.as_ref().is_some_and(|open| {
            self.form.removed != open.removals
                || self.settings_applied().is_some_and(|applied| {
                    DiagramSnapshot::of(&applied) != DiagramSnapshot::of(&open.record)
                })
        })
    }

    /// The first section of the Settings page with something that isn't valid, if any.
    pub fn settings_problem(&self) -> Option<DetailsTab> {
        let form = &self.form;
        if validate_name(&form.name).is_err() || validate_description(&form.description).is_err() {
            Some(DetailsTab::Details)
        } else if !form.tags.tag_problems().is_empty() {
            Some(DetailsTab::Tags)
        } else if !form.tags.scene_problems().is_empty() {
            Some(DetailsTab::Scenes)
        } else if !form.c4.is_valid() {
            Some(DetailsTab::Structurizr)
        } else {
            None
        }
    }

    /// Goes back to the diagram from its Settings page. Every section's changes are applied to
    /// it as one undo step, once they're all valid, and kept as the diagram's other changes
    /// are: Save on the diagram records them in a version, and deletes the sub diagrams
    /// removed; Cancel puts them all back. If a section isn't valid, it shows, saying what to
    /// fix. Opened while viewing with nothing changed, it goes back to viewing.
    pub fn leave_settings(&mut self) {
        if !self.settings_changed() {
            if self.form.from_viewing
                && let Some(open) = &mut self.open
                && open.removals.is_empty()
                && open.edit_start.as_ref() == Some(&DiagramSnapshot::of(&open.record))
            {
                open.edit_start = None;
                open.editor.set_viewing(true);
            }
            self.go_back();
            return;
        }
        self.form.tried = true;
        self.form.error = None;
        if let Some(tab) = self.settings_problem() {
            self.form.tab = tab;
            return;
        }
        let Some(applied) = self.settings_applied() else {
            return;
        };
        let Some(open) = &mut self.open else {
            return;
        };
        let id = open.record.meta.id.clone();
        let before = DiagramSnapshot::of(&open.record);
        open.removals.clone_from(&self.form.removed);
        if DiagramSnapshot::of(&applied) != before {
            let content_changed = applied.content != open.record.content;
            open.record = applied;
            open.editor.set_colors(&open.record.colors);
            open.editor.set_line_weight(open.record.line_weight());
            open.editor.set_fields(&open.record.fields);
            open.editor.set_settings(open.shown_settings());
            open.editor.set_meta(
                &open.record.meta.name,
                open.record.meta.description.as_deref(),
            );
            if content_changed && let Err(e) = open.editor.replace_content(&open.record.content) {
                open.save_failed = Some(e.to_string());
            }
            open.editor.set_tags(&open.record.tags, &open.record.scenes);
            let stack = self.undo_stack(&id);
            stack.break_group();
            stack.push(before);
            self.save_due = Some(Instant::now());
        }
        self.go_back();
    }

    /// Changes the open diagram's look from the toolbar, as its Settings would, as one undo
    /// step: its line thickness, kept in a C4 model's workspace, or its colours.
    pub fn restyle(&mut self, restyle: crate::format_bar::Restyle) {
        use crate::format_bar::Restyle;
        // While viewing, attributes are shown or hidden only for now.
        if let Restyle::EntityAttributes(shown) = restyle
            && let Some(open) = &mut self.open
            && open.editor.viewing()
        {
            open.view_attributes = Some(shown);
            open.editor.set_settings(open.shown_settings());
            return;
        }
        let Some(open) = &self.open else {
            return;
        };
        let id = open.record.meta.id.clone();
        let before = DiagramSnapshot::of(&open.record);
        let mut record = open.record.clone();
        match restyle {
            Restyle::LineWeight(weight) if record.meta.diagram_type == DiagramTypeId::C4Model => {
                use hiero_structurizr::model::display::{display_of, with_display};
                use hiero_structurizr::model::{WORKSPACE_FIELD, to_stored};
                let workspace = hiero_registry::c4_model::workspace_of(&record);
                let display = display_of(&workspace);
                let next = with_display(
                    &workspace,
                    hiero_structurizr::model::display::ModelDisplay {
                        line_weight: weight,
                        ..display
                    },
                );
                record
                    .fields
                    .insert(WORKSPACE_FIELD.to_owned(), to_stored(&next));
            }
            Restyle::LineWeight(weight) => record.set_line_weight(weight),
            Restyle::Colors(colors) => {
                record.colors =
                    hiero_registry::ops(record.meta.diagram_type).normalize_colors(&colors);
            }
            Restyle::DomainLetters(shown) => record.set_flag(DOMAIN_LETTERS, shown),
            Restyle::EntityAttributes(shown) => record.set_flag(SHOW_ENTITY_ATTRIBUTES, shown),
        }
        if DiagramSnapshot::of(&record) == before {
            return;
        }
        let Some(open) = &mut self.open else {
            return;
        };
        open.record = record;
        open.editor.set_colors(&open.record.colors);
        open.editor.set_line_weight(open.record.line_weight());
        open.editor.set_fields(&open.record.fields);
        open.editor.set_settings(open.shown_settings());
        let stack = self.undo_stack(&id);
        stack.break_group();
        stack.push(before);
        self.save_due = Some(Instant::now());
    }

    /// Deletes the sub diagrams removed in the open diagram's Settings, as its changes are
    /// kept. One at a time, each taken off the list once it's gone, so trying again skips it.
    /// False, saying so, when one couldn't be deleted.
    pub(super) fn delete_removals(&mut self) -> bool {
        let removals = self
            .open
            .as_ref()
            .map(|o| o.removals.clone())
            .unwrap_or_default();
        if removals.is_empty() {
            return true;
        }
        for child in removals {
            match self.worker.call(|reply| Request::Delete {
                id: child.id.clone(),
                reply,
            }) {
                Ok(deleted) => {
                    for gone in &deleted {
                        self.undo.remove(gone);
                        self.expanded.remove(gone);
                        self.left.remove(gone);
                    }
                    if let Some(open) = &mut self.open {
                        open.removals.retain(|r| r.id != child.id);
                    }
                }
                Err(e) => {
                    self.outcome = Some(Outcome::error(format!(
                        "“{}” couldn't be deleted, so the changes weren't all saved. {e}",
                        child.name
                    )));
                    self.refresh_list();
                    return false;
                }
            }
        }
        self.refresh_list();
        true
    }

    pub fn delete(&mut self, id: &DiagramId, name: &str) {
        match self.worker.call(|reply| Request::Delete {
            id: id.clone(),
            reply,
        }) {
            Ok(deleted) => {
                if self
                    .open
                    .as_ref()
                    .is_some_and(|o| deleted.contains(&o.record.meta.id))
                {
                    self.open = None;
                    self.save_due = None;
                }
                for gone in &deleted {
                    self.undo.remove(gone);
                    self.expanded.remove(gone);
                    self.left.remove(gone);
                }
                let message = match deleted.len() - 1 {
                    0 => format!("Deleted “{name}”."),
                    1 => format!("Deleted “{name}” and its sub diagram."),
                    n => format!("Deleted “{name}” and its {n} sub diagrams."),
                };
                self.outcome = Some(Outcome::ok(message));
            }
            Err(e) => {
                self.outcome = Some(Outcome::error(format!("“{name}” couldn't be deleted. {e}")));
            }
        }
        self.refresh_list();
    }

    /// Deletes every diagram in the database in use, with its sub diagrams and history, and
    /// puts every setting back to its default, as the About dialog's Clear All Data does.
    pub fn clear_all_data(&mut self, ctx: &egui::Context) {
        let tops: Vec<DiagramId> = self
            .list
            .iter()
            .filter(|s| s.parent.is_none())
            .map(|s| s.meta.id.clone())
            .collect();
        let mut failed = None;
        for id in tops {
            match self.worker.call(|reply| Request::Delete {
                id: id.clone(),
                reply,
            }) {
                Ok(deleted) => {
                    for gone in &deleted {
                        self.undo.remove(gone);
                    }
                }
                Err(e) => failed = Some(e),
            }
        }
        self.open = None;
        self.save_due = None;
        self.expanded.clear();
        self.left.clear();
        self.theme = egui::ThemePreference::System;
        ctx.set_theme(self.theme);
        self.accent_brightness = hiero_editor::theme::Brightness::default();
        hiero_editor::theme::set_accent_brightness(ctx, self.accent_brightness);
        self.background_brightness = hiero_editor::theme::Brightness::default();
        hiero_editor::theme::set_background_brightness(ctx, self.background_brightness);
        hiero_editor::editor::set_grid_mode(ctx, hiero_editor::editor::GridMode::default());
        hiero_editor::editor::set_panels(ctx, hiero_editor::editor::Panels::default());
        crate::zoom_memory::clear(ctx);
        self.new_type = DiagramTypeId::by_label()[0];
        self.outcome = Some(match failed {
            None => Outcome::ok("Cleared Arch Hiero's data."),
            Some(e) => Outcome::error(format!("Some diagrams couldn't be deleted. {e}")),
        });
        self.refresh_list();
    }

    /// Adds the sample diagrams, which the list offers while it's empty, or replaces those that
    /// differ from the app's, which it offers beside Samples.
    pub fn load_samples(&mut self) {
        let before = self.stored(hiero_store::seed_diagrams().into_iter().map(|d| d.meta.id));
        self.outcome = Some(
            match self.worker.call(|reply| Request::LoadSamples { reply }) {
                Ok(loaded) => {
                    for sample in &loaded {
                        let was = before.get(&sample.record.diagram.meta.id);
                        self.note_replaced(
                            sample,
                            was,
                            "This sample was replaced by the latest. Undo brings back what it was.",
                        );
                    }
                    let n = loaded.len();
                    Outcome::ok(format!(
                        "Loaded {n} sample {}.",
                        if n == 1 { "diagram" } else { "diagrams" }
                    ))
                }
                Err(e) => Outcome::error(format!("The sample diagrams couldn’t be loaded. {e}")),
            },
        );
        self.refresh_list();
    }

    /// Those of the diagrams `ids` that are stored, as they are now.
    fn stored(&self, ids: impl Iterator<Item = DiagramId>) -> HashMap<DiagramId, StoredDiagram> {
        ids.filter_map(|id| {
            let record = self.store.get(&id).ok().flatten()?;
            Some((id, record.diagram))
        })
        .collect()
    }

    /// After a diagram was imported: one that replaced another can be undone back to what it
    /// was, `before`, and if it's open, shows as it is now, with `message`.
    fn note_replaced(
        &mut self,
        imported: &Imported,
        before: Option<&StoredDiagram>,
        message: &str,
    ) {
        let id = &imported.record.diagram.meta.id;
        if let Some(before) = before {
            let stack = self.undo_stack(id);
            stack.break_group();
            stack.push(DiagramSnapshot::of(before));
        }
        if self.open.as_ref().is_some_and(|o| o.record.meta.id == *id) {
            self.accept_external(imported.record.clone(), Kind::Info, message);
        }
    }

    /// Imports a diagram's zip, an Open Group ArchiMate model exchange file (`.xml`), whose views
    /// become diagrams, or a Structurizr workspace, asking how to import it first. A
    /// workspace's DSL can be picked with the files it includes, and the `workspace.json`
    /// that holds its layout.
    pub fn import(&mut self) {
        let Some(paths) = rfd::FileDialog::new()
            .add_filter(
                "Diagram, ArchiMate XML, or Structurizr workspace",
                &["zip", "xml", "json", "dsl"],
            )
            .add_filter("All files", &["*"])
            .set_title("Import diagram")
            .pick_files()
        else {
            return;
        };
        self.import_paths(&paths);
    }

    /// Imports the file at `path`, as Import Diagram does once it's picked.
    pub fn import_path(&mut self, path: &Path) {
        self.import_paths(&[path.to_owned()]);
    }

    /// Imports the files at `paths`, as Import Diagram does once they're picked.
    pub fn import_paths(&mut self, paths: &[PathBuf]) {
        let name_of = |path: &Path| {
            path.file_name()
                .map_or_else(String::new, |f| f.to_string_lossy().into_owned())
        };
        let file = paths
            .iter()
            .map(|p| name_of(p))
            .find(|n| n.to_ascii_lowercase().ends_with(".dsl"))
            .or_else(|| paths.first().map(|p| name_of(p)))
            .unwrap_or_default();
        let files: Result<Vec<(String, Vec<u8>)>, String> = paths
            .iter()
            .map(|p| {
                std::fs::read(p)
                    .map(|bytes| (name_of(p), bytes))
                    .map_err(|e| format!("{} couldn’t be read: {e}", name_of(p)))
            })
            .collect();
        let result =
            files.and_then(|files| hiero_registry::import_files::read_import_files(&files));
        match result {
            Ok(hiero_registry::import_files::ImportSource::Diagram(read, warnings)) => {
                self.import_files(*read, &file, &[]);
                // What wasn't imported as it was, such as an ArchiMate XML's unknown types.
                if let Some(Outcome {
                    message,
                    error: false,
                }) = self.outcome.as_mut()
                    && let Some(first) = warnings.first()
                {
                    message.push_str(&match warnings.len() {
                        1 => format!(" 1 thing wasn’t imported as it was: {first}"),
                        n => {
                            format!(" {n} things weren’t imported as they were, the first: {first}")
                        }
                    });
                }
            }
            Ok(hiero_registry::import_files::ImportSource::Workspace(source)) => {
                self.dialog = Some(Dialog::StructurizrImport(Box::new(
                    crate::structurizr_import::StructurizrImportForm::new(*source),
                )));
            }
            Err(reason) => {
                self.outcome = Some(Outcome::error(format!("{file} wasn’t imported. {reason}")));
            }
        }
    }

    /// Imports `read`, from `file`: each diagram replaces the one with its id, which Undo
    /// brings back, or is added. `report` says what wasn't imported as it was.
    pub fn import_files(
        &mut self,
        read: hiero_registry::DiagramFile,
        file: &str,
        report: &[String],
    ) {
        let before = self.stored(
            std::iter::once(&read.diagram)
                .chain(read.sub_diagrams.iter().map(|s| &s.diagram))
                .map(|d| d.meta.id.clone()),
        );
        match self.worker.call(|reply| Request::Import {
            diagram: read.diagram,
            sub_diagrams: read.sub_diagrams,
            reply,
        }) {
            Ok(imported) => {
                for diagram in &imported {
                    let was = before.get(&diagram.record.diagram.meta.id);
                    self.note_replaced(
                        diagram,
                        was,
                        "This diagram was replaced by an import. Undo brings back what it was.",
                    );
                }
                self.outcome = imported.first().map(|first| {
                    let mut message = import_message(first, imported.len() - 1, file);
                    // The dialog listed what, before importing.
                    if !report.is_empty() {
                        message.push_str(" Some of it wasn’t imported as it was.");
                    }
                    Outcome::ok(message)
                });
            }
            Err(e) => self.outcome = Some(Outcome::error(format!("{file} wasn’t imported. {e}"))),
        }
        self.refresh_list();
    }
}
