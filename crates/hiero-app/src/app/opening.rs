//! Opening a diagram, editing and saving it, undo and redo, and reloading changes made elsewhere.

use super::{
    App, DetailsForm, DetailsTab, DiagramId, DiagramRequest, DiagramSnapshot, Dialog, Duration,
    Event, Instant, Kind, OpenDiagram, OpenError, Outcome, Page, Record, Request, StoreError,
    TYPING_DELAY, UndoStack, editor_for,
};

impl App {
    /// Opens a diagram in the editor, to view or to edit, keeping its undo history from
    /// earlier in the session.
    pub fn open_diagram(&mut self, id: &DiagramId, viewing: bool) {
        match self.load_open(id, viewing) {
            Ok(()) => self.go(Page::Editor(id.clone())),
            // The diagram open before couldn't be saved: show it, with why.
            Err(OpenError::Unsaved) => {
                if let Some(open) = &self.open {
                    let id = open.record.meta.id.clone();
                    self.go(Page::Editor(id));
                }
            }
            Err(OpenError::Load(e)) => self.outcome = Some(Outcome::error(e)),
        }
    }

    /// Makes `id` the open diagram, to view or to edit, saving the one open before. If that
    /// one can't be saved, it stays open, showing why.
    pub(super) fn load_open(&mut self, id: &DiagramId, viewing: bool) -> Result<(), OpenError> {
        if let Some(open) = self.open.as_mut().filter(|o| o.record.meta.id == *id) {
            open.editor.set_viewing(viewing);
            return Ok(());
        }
        if !self.save_before_leaving() {
            return Err(OpenError::Unsaved);
        }
        let mut open = self.load(id).map_err(OpenError::Load)?;
        open.editor.set_viewing(viewing);
        if let Some(before) = &self.open {
            self.viewed
                .insert(before.record.meta.id.clone(), before.editor.viewing());
        }
        self.worker.send(Request::Reloaded {
            id: id.clone(),
            revision: open.revision,
        });
        self.open = Some(open);
        self.share_diagram_names();
        Ok(())
    }

    /// Saves the open diagram and waits for the answer, before another diagram takes its
    /// place: once it's gone, a conflict or failure couldn't be shown with it. Returns whether
    /// it's saved; if not, it's left showing why, as an autosave would.
    pub(super) fn save_before_leaving(&mut self) -> bool {
        let due = self.save_due.take().is_some();
        let Some(open) = &mut self.open else {
            return true;
        };
        if !due && !open.saving {
            return true;
        }
        let diagram = open.record.clone();
        let expected = open.revision;
        match self.worker.call(|reply| Request::SaveNow {
            diagram,
            expected,
            reply,
        }) {
            Ok(record) => {
                open.revision = record.revision;
                open.saving = false;
                open.save_failed = None;
                true
            }
            Err(StoreError::Conflict) => {
                let id = open.record.meta.id.clone();
                self.conflict(&id);
                false
            }
            Err(e) => {
                open.saving = false;
                open.save_failed = Some(e.to_string());
                false
            }
        }
    }

    /// Does what the open diagram's editor asked: opens the diagram an element opens, or
    /// starts adding one for an element.
    pub fn editor_request(&mut self) {
        let Some(open) = &mut self.open else {
            return;
        };
        let Some(request) = open.editor.take_request() else {
            return;
        };
        let from = open.record.meta.id.clone();
        let diagram_type = open.record.meta.diagram_type;
        match request {
            DiagramRequest::Open { diagram, viewing } => self.open_diagram(&diagram, viewing),
            DiagramRequest::EditTags => {
                self.start_details();
                self.form.tab = DetailsTab::Tags;
            }
            DiagramRequest::Add { element, name } => {
                // A sub diagram starts as the same type as the diagram it's in. Its type may
                // say what it starts as for this element, such as a C4 container diagram with a
                // boundary round a system; otherwise it's one level more detailed, where the
                // type has levels.
                let start = open
                    .editor
                    .content()
                    .elements
                    .iter()
                    .find(|e| e.id == element)
                    .and_then(|e| hiero_registry::ops(diagram_type).sub_diagram_start(e));
                let subtypes = diagram_type.subtypes();
                let current = subtypes
                    .iter()
                    .position(|s| s.id == open.record.subtype())
                    .unwrap_or_default();
                let subtype = match &start {
                    Some(start) => Some(start.subtype.to_owned()),
                    None => subtypes
                        .get(current + 1)
                        .or_else(|| subtypes.get(current))
                        .map(|s| s.id.to_owned()),
                };
                self.form = DetailsForm {
                    name,
                    diagram_type: Some(diagram_type),
                    subtype,
                    starting: start.map(|s| (diagram_type, s.content)),
                    opened_from: Some((from, element)),
                    focus_name: true,
                    ..DetailsForm::default()
                };
                self.go(Page::New);
            }
        }
    }

    /// Asks before deleting a diagram, with its sub diagrams and theirs.
    pub fn ask_delete(&mut self, id: &DiagramId) {
        let name = self
            .list
            .iter()
            .find(|s| s.meta.id == *id)
            .map_or_else(|| id.to_string(), |s| s.meta.name.clone());
        let sub_diagrams = self.store.sub_diagrams(id).map_or(0, |s| s.len());
        self.dialog = Some(Dialog::DeleteDiagram {
            id: id.clone(),
            name,
            sub_diagrams,
        });
    }

    pub(super) fn load(&self, id: &DiagramId) -> Result<OpenDiagram, String> {
        let record = self
            .store
            .get(id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| StoreError::NotFound.to_string())?;
        let editor = editor_for(&record.diagram)
            .map_err(|e| format!("The diagram couldn't be opened. {e}"))?;
        let status = self.store.status(id).map_err(|e| e.to_string())?;
        Ok(OpenDiagram {
            record: record.diagram,
            revision: record.revision,
            editor,
            status,
            saving: false,
            save_failed: None,
            notice: None,
            zoom_restored: false,
            edit_start: None,
            removals: Vec::new(),
            view_attributes: None,
        })
    }

    pub fn undo_stack(&mut self, id: &DiagramId) -> &mut UndoStack<DiagramSnapshot> {
        self.undo.entry(id.clone()).or_default()
    }

    /// Takes the editor's changes: each goes on the undo history, and the content is saved.
    pub fn collect_changes(&mut self) {
        let Some(open) = &mut self.open else {
            return;
        };
        if let Some(notice) = open.editor.take_notice() {
            open.notice = Some((Kind::Warning, notice));
        }
        let renamed = open.editor.take_name();
        let details = open.editor.take_details();
        let changes = open.editor.take_changes();
        if changes.is_empty() && renamed.is_none() && details.is_none() {
            return;
        }
        let id = open.record.meta.id.clone();
        let mut typing = false;
        let mut befores = Vec::new();
        // The name and description typed in the properties: typing in either is one step.
        if let Some(details) = &details {
            typing = true;
            befores.push((
                DiagramSnapshot::of(&open.record),
                Some(details.group.clone()),
            ));
        }
        // A new name alone is a step of its own.
        if changes.is_empty() && details.is_none() {
            befores.push((DiagramSnapshot::of(&open.record), None));
        }
        for change in changes {
            let mut snapshot = DiagramSnapshot::of(&open.record);
            snapshot.content = change.before;
            if let Some(fields) = change.fields {
                snapshot.fields = fields;
            }
            typing |= change.group.is_some();
            befores.push((snapshot, change.group));
            // The record's content moves on after each.
        }
        open.record.content = open.editor.content();
        if let Some(fields) = open.editor.fields() {
            open.record.fields = fields;
        }
        if let Some(details) = details {
            open.record.meta.name = details.name;
            open.record.meta.description = details.description;
        }
        if let Some(name) = renamed {
            open.record.meta.name = name;
            open.editor.set_meta(
                &open.record.meta.name,
                open.record.meta.description.as_deref(),
            );
        }
        open.notice = None;
        let stack = self.undo.entry(id).or_default();
        for (snapshot, group) in befores {
            match group {
                Some(g) => stack.push_keyed(snapshot, Some(g)),
                None => {
                    stack.break_group();
                    stack.push(snapshot);
                }
            }
        }
        let due = Instant::now() + if typing { TYPING_DELAY } else { Duration::ZERO };
        self.save_due = Some(self.save_due.map_or(due, |d| d.min(due)));
    }

    /// Saves the open diagram if it's due.
    pub fn save_if_due(&mut self) {
        if self.save_due.is_some_and(|due| Instant::now() >= due) {
            self.flush_save();
        }
    }

    /// Saves the open diagram now if there's anything waiting.
    pub fn flush_save(&mut self) {
        if self.save_due.take().is_none() {
            return;
        }
        if let Some(open) = &mut self.open {
            open.saving = true;
            self.worker.send(Request::Save {
                diagram: open.record.clone(),
                expected: open.revision,
            });
        }
    }

    /// Puts `snapshot` into the open diagram, as undo, redo, and outside changes do.
    pub(super) fn show_snapshot(&mut self, snapshot: &DiagramSnapshot) {
        let Some(open) = &mut self.open else {
            return;
        };
        snapshot.apply_to(&mut open.record);
        if let Err(e) = open.editor.replace_content(&open.record.content) {
            open.save_failed = Some(e.to_string());
        }
        open.editor.set_colors(&open.record.colors);
        open.editor.set_line_weight(open.record.line_weight());
        open.editor.set_settings(open.shown_settings());
        open.editor.set_tags(&open.record.tags, &open.record.scenes);
        open.editor.set_fields(&open.record.fields);
        open.editor.set_meta(
            &open.record.meta.name,
            open.record.meta.description.as_deref(),
        );
    }

    /// Shows what's happened as toasts: the outcome of what was done, a notice about the open
    /// diagram, and while its changes can't be saved, an error, closed once one is.
    pub fn post_messages(&mut self) {
        if let Some(outcome) = self.outcome.take() {
            if outcome.error {
                self.toasts.error(outcome.message);
            } else {
                self.toasts.info(outcome.message);
            }
        }
        let Some(open) = &mut self.open else {
            if let Some(id) = self.save_failed_toast.take() {
                self.toasts.dismiss(id);
            }
            return;
        };
        if let Some((kind, notice)) = open.notice.take() {
            self.toasts.show(kind, notice);
        }
        match (&open.save_failed, self.save_failed_toast) {
            (Some(message), None) => {
                self.save_failed_toast = Some(self.toasts.error(format!(
                    "Your last change couldn't be saved. Make another change to try again. ({message})"
                )));
            }
            (None, Some(id)) => {
                self.toasts.dismiss(id);
                self.save_failed_toast = None;
            }
            // Closed by hand while it still fails: shown again with the next failure.
            (Some(_), Some(id)) if !self.toasts.showing(id) => {}
            _ => {}
        }
    }

    /// Starts editing the open diagram, remembering it as it is for Cancel.
    pub fn start_editing(&mut self) {
        if let Some(open) = &mut self.open {
            open.edit_start = Some(DiagramSnapshot::of(&open.record));
            open.editor.set_viewing(false);
        }
    }

    /// Notes the diagram as it is when editing starts, however it starts, such as on a new
    /// diagram opened for editing; and forgets it while viewing.
    pub fn track_editing(&mut self) {
        if let Some(open) = &mut self.open {
            if open.editor.viewing() {
                open.edit_start = None;
            } else {
                if open.edit_start.is_none() {
                    open.edit_start = Some(DiagramSnapshot::of(&open.record));
                }
                // Attributes shown or hidden while viewing are only for then.
                if open.view_attributes.take().is_some() {
                    open.editor.set_settings(open.record.settings());
                }
            }
        }
    }

    /// Ends editing, keeping the changes. Every change is saved as it's made; this records
    /// them as a version too, asking for its description, unless nothing has changed since
    /// editing started. (The version status can lag the last change, until its autosave is
    /// answered, so it isn't asked.)
    pub fn save_editing(&mut self) {
        if !self.apply_typed() {
            return;
        }
        self.flush_save();
        let Some(open) = &mut self.open else {
            return;
        };
        let unchanged = open.edit_start.as_ref() == Some(&DiagramSnapshot::of(&open.record));
        if unchanged {
            if self.delete_removals()
                && let Some(open) = &mut self.open
            {
                open.edit_start = None;
                open.editor.set_viewing(true);
            }
            return;
        }
        let id = open.record.meta.id.clone();
        let next = self.next_version(&id);
        self.dialog = Some(Dialog::SaveVersion {
            description: String::new(),
            next,
            then_view: true,
        });
    }

    /// Applies what's typed in the open diagram's editor and not yet applied, such as a
    /// sequence diagram's DSL, taking it as a change; false when it can't be.
    pub fn apply_typed(&mut self) -> bool {
        let applied = self.open.as_mut().is_none_or(|o| o.editor.apply_typed());
        if applied {
            self.collect_changes();
        }
        applied
    }

    /// Ends editing, keeping the changes without recording a version: they're saved, as every
    /// change is, and the diagram stays a Draft until a version is saved.
    pub fn save_as_draft(&mut self) {
        self.flush_save();
        if self.delete_removals()
            && let Some(open) = &mut self.open
        {
            open.edit_start = None;
            open.editor.set_viewing(true);
        }
    }

    /// Ends editing, putting the diagram back as it was when editing started, as one step Undo
    /// takes back.
    pub fn cancel_editing(&mut self) {
        let Some(open) = &mut self.open else {
            return;
        };
        let start = open.edit_start.take();
        open.removals.clear();
        let current = DiagramSnapshot::of(&open.record);
        open.editor.set_viewing(true);
        let Some(start) = start.filter(|s| *s != current) else {
            return;
        };
        let id = open.record.meta.id.clone();
        let stack = self.undo_stack(&id);
        stack.break_group();
        stack.push(current);
        self.show_snapshot(&start);
        self.save_due = Some(Instant::now());
        if let Some(open) = &mut self.open {
            open.editor
                .set_announcement("The changes were undone.".into());
        }
    }

    /// Records a version from the Save prompt, and when it came from Save, ends editing, unless
    /// the version couldn't be saved.
    pub fn save_version_then(&mut self, description: &str, then_view: bool) {
        self.save_version(description);
        if self.open.as_ref().is_some_and(|o| o.save_failed.is_some()) || !self.delete_removals() {
            return;
        }
        if then_view && let Some(open) = &mut self.open {
            open.edit_start = None;
            open.editor.set_viewing(true);
        }
    }

    pub fn undo(&mut self) {
        self.step(true);
    }

    pub fn redo(&mut self) {
        self.step(false);
    }

    pub(super) fn step(&mut self, back: bool) {
        let Some(open) = &self.open else {
            return;
        };
        let id = open.record.meta.id.clone();
        let current = DiagramSnapshot::of(&open.record);
        let stack = self.undo.entry(id).or_default();
        let next = if back {
            stack.undo(current)
        } else {
            stack.redo(current)
        };
        if let Some(snapshot) = next {
            self.show_snapshot(&snapshot);
            if let Some(open) = &mut self.open {
                open.editor.set_announcement(if back {
                    "Undone.".into()
                } else {
                    "Redone.".into()
                });
            }
            self.save_due = Some(Instant::now());
        }
    }

    pub fn can_undo(&self) -> bool {
        self.open
            .as_ref()
            .and_then(|o| self.undo.get(&o.record.meta.id))
            .is_some_and(UndoStack::can_undo)
    }

    pub fn can_redo(&self) -> bool {
        self.open
            .as_ref()
            .and_then(|o| self.undo.get(&o.record.meta.id))
            .is_some_and(UndoStack::can_redo)
    }

    /// Handles what the store thread says.
    pub fn handle_events(&mut self) {
        while let Ok(event) = self.worker.events.try_recv() {
            match event {
                Event::Saved { id, revision } => {
                    if let Some(open) = self.open.as_mut().filter(|o| o.record.meta.id == id) {
                        open.revision = revision;
                        open.saving = false;
                        open.save_failed = None;
                        if let Ok(status) = self.store.status(&id) {
                            open.status = status;
                        }
                    }
                }
                Event::SaveFailed { id, message } => {
                    if let Some(open) = self.open.as_mut().filter(|o| o.record.meta.id == id) {
                        open.saving = false;
                        open.save_failed = Some(message);
                    }
                }
                Event::Conflict { id } => self.conflict(&id),
                Event::External => {
                    self.refresh_list();
                    self.reload_if_changed();
                }
            }
        }
    }

    /// Our save was overtaken by a change made elsewhere: show theirs, and keep ours on Redo.
    pub(super) fn conflict(&mut self, id: &DiagramId) {
        let Some(open) = self.open.as_ref().filter(|o| o.record.meta.id == *id) else {
            return;
        };
        let mine = DiagramSnapshot::of(&open.record);
        let Ok(Some(record)) = self.store.get(id) else {
            return;
        };
        self.undo_stack(id).push_redo(mine);
        self.accept_external(record, Kind::Warning, "This diagram was changed outside the editor, so it was reloaded. Your last change is on Redo.");
    }

    /// Shows a change made outside the app, as one undo step.
    pub(super) fn reload_if_changed(&mut self) {
        let Some(open) = &self.open else {
            return;
        };
        let id = open.record.meta.id.clone();
        if open.saving || self.save_due.is_some() {
            return;
        }
        match self.store.get(&id) {
            Ok(Some(record)) if record.revision != open.revision => {
                let before = DiagramSnapshot::of(&open.record);
                let stack = self.undo_stack(&id);
                stack.break_group();
                stack.push(before);
                self.accept_external(record, Kind::Info, "This diagram was changed outside the editor, such as by an agent. Undo takes the change back out.");
                if let Some(open) = &mut self.open {
                    open.editor
                        .set_announcement("Changes from an agent.".into());
                }
            }
            Ok(None) => {
                self.open = None;
                self.page = Page::List;
                self.outcome = Some(Outcome::error(
                    "The diagram was deleted outside the editor.",
                ));
            }
            _ => {}
        }
    }

    pub(super) fn accept_external(&mut self, record: Record, kind: Kind, notice: &str) {
        let id = record.diagram.meta.id.clone();
        self.show_snapshot(&DiagramSnapshot::of(&record.diagram));
        if let Some(open) = &mut self.open {
            open.record.meta = record.diagram.meta.clone();
            open.revision = record.revision;
            open.saving = false;
            open.notice = Some((kind, notice.to_owned())).filter(|(_, n)| !n.is_empty());
            if let Ok(status) = self.store.status(&id) {
                open.status = status;
            }
        }
        self.worker.send(Request::Reloaded {
            id,
            revision: record.revision,
        });
    }
}
