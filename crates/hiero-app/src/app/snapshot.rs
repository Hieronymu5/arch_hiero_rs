//! Saving a C4 model's views, as they are now, as diagrams of their own.

use hiero_core::model::DiagramId;

use super::{App, Outcome};
use crate::worker::Request;

impl App {
    /// Saves each of the open C4 model's views, as it's drawn now, as a C4 diagram of its own,
    /// in a tree of sub diagrams under the model, its context view at the top.
    pub fn take_snapshot(&mut self) {
        let Some(open) = &self.open else {
            return;
        };
        let model = open.record.meta.id.clone();
        let workspace = hiero_registry::c4_model::workspace_of(&open.record);
        let name = open.record.meta.name.clone();
        let now = hiero_core::model::now_rfc3339();
        let today = jiff::Zoned::now().strftime("%Y-%m-%d").to_string();
        let Some(snapshot) =
            hiero_registry::c4_model::model_snapshot(&workspace, &name, &now, &today, &mut || {
                DiagramId::new_v4().0
            })
        else {
            self.outcome = Some(Outcome::error(
                "The model has no views to take a snapshot of yet.",
            ));
            return;
        };
        let mut made = 0;
        let mut first = None;
        let parents = std::iter::once((snapshot.diagram.clone(), model)).chain(
            snapshot
                .sub_diagrams
                .iter()
                .map(|s| (s.diagram.clone(), s.parent.clone())),
        );
        for (diagram, parent) in parents {
            let (reply, answer) = std::sync::mpsc::channel();
            self.worker.send(Request::Create {
                diagram,
                parent: Some(parent),
                reply,
            });
            match answer.recv() {
                Ok(Ok(record)) => {
                    made += 1;
                    first.get_or_insert(record.diagram.meta.name.clone());
                }
                Ok(Err(e)) => {
                    self.outcome = Some(Outcome::error(format!(
                        "The snapshot couldn't be saved. {e}"
                    )));
                    return;
                }
                Err(_) => return,
            }
        }
        self.outcome = Some(Outcome::ok(format!(
            "Saved “{}”, with {} sub diagrams, under the model.",
            first.unwrap_or_default(),
            made - 1
        )));
    }
}
