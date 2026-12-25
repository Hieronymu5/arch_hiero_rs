//! Saved versions: listing, reverting to, and deleting them.

use super::{App, DiagramId, DiagramSnapshot, Kind, Outcome, Request, Status};

impl App {
    pub fn status_of(&self, id: &DiagramId) -> Option<Status> {
        if let Some(open) = self.open.as_ref().filter(|o| o.record.meta.id == *id) {
            return Some(open.status);
        }
        self.store.status(id).ok()
    }

    /// The number the next saved version will get.
    pub fn next_version(&self, id: &DiagramId) -> i64 {
        self.store
            .list_versions(id)
            .ok()
            .and_then(|v| v.first().map(|f| f.version))
            .unwrap_or(0)
            + 1
    }

    /// Records the open diagram as a new version.
    pub fn save_version(&mut self, description: &str) {
        self.save_due = None;
        let Some(open) = &mut self.open else {
            return;
        };
        let diagram = open.record.clone();
        let expected = open.revision;
        let description = Some(description.trim().to_owned()).filter(|d| !d.is_empty());
        match self.worker.call(|reply| Request::SaveVersion {
            diagram,
            expected,
            description,
            reply,
        }) {
            Ok((record, version)) => {
                // Saving drops links to deleted diagrams, so show what was saved.
                if record.diagram.content != open.record.content {
                    let snapshot = DiagramSnapshot::of(&record.diagram);
                    self.show_snapshot(&snapshot);
                }
                let Some(open) = &mut self.open else {
                    return;
                };
                open.revision = record.revision;
                open.saving = false;
                if let Ok(status) = self.store.status(&record.diagram.meta.id) {
                    open.status = status;
                }
                open.editor.set_announcement(match version {
                    Some(v) => format!("Saved as version {v}."),
                    None => "Already saved.".into(),
                });
            }
            Err(e) => open.save_failed = Some(format!("The version couldn't be saved. {e}")),
        }
        self.refresh_list();
    }

    /// Reverts a diagram to a version, recording that as a new version; undoable.
    pub fn revert(&mut self, id: &DiagramId, version: i64, description: &str) {
        let before = self
            .open
            .as_ref()
            .filter(|o| o.record.meta.id == *id)
            .map(|o| DiagramSnapshot::of(&o.record))
            .or_else(|| {
                self.store
                    .get(id)
                    .ok()
                    .flatten()
                    .map(|r| DiagramSnapshot::of(&r.diagram))
            });
        self.flush_save();
        let description = Some(description.trim().to_owned()).filter(|d| !d.is_empty());
        match self.worker.call(|reply| Request::Revert {
            id: id.clone(),
            version,
            description,
            reply,
        }) {
            Ok((record, new_version)) => {
                if let Some(before) = before {
                    let stack = self.undo_stack(id);
                    stack.break_group();
                    stack.push(before);
                }
                if self.open.as_ref().is_some_and(|o| o.record.meta.id == *id) {
                    self.accept_external(record, Kind::Info, "");
                    if let Some(open) = &mut self.open {
                        open.notice = None;
                        open.editor.set_announcement(format!(
                            "Reverted to v{version}, saved as v{new_version}."
                        ));
                    }
                }
                self.outcome = Some(Outcome::ok(format!(
                    "Reverted to v{version}, saved as v{new_version}."
                )));
            }
            Err(e) => {
                self.outcome = Some(Outcome::error(format!(
                    "The diagram couldn't be reverted. {e}"
                )));
            }
        }
        self.refresh_list();
    }

    pub fn delete_version(&mut self, id: &DiagramId, version: i64) {
        match self.worker.call(|reply| Request::DeleteVersion {
            id: id.clone(),
            version,
            reply,
        }) {
            Ok(()) => self.outcome = Some(Outcome::ok(format!("Deleted v{version}."))),
            Err(e) => {
                self.outcome = Some(Outcome::error(format!(
                    "v{version} couldn't be deleted. {e}"
                )));
            }
        }
        if let Some(open) = self.open.as_mut().filter(|o| o.record.meta.id == *id)
            && let Ok(status) = self.store.status(id)
        {
            open.status = status;
        }
        self.refresh_list();
    }
}
