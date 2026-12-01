//! The Snapshots tab: the diagrams under a C4 model, such as those Snapshot took of its views,
//! as a tree, each opened by its name. Shown only when there are some. Follows the prototype's
//! snapshots table in `c4-model-diagram.ts`.

use egui::{RichText, Ui};
use hiero_core::model::DiagramId;
use hiero_editor::editor::DiagramRequest;
use hiero_store::Summary;

use super::ModelEditor;

/// A diagram under the model, as the tab lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotRow {
    pub id: DiagramId,
    pub name: String,
    /// Its type, with its sub type, such as "C4 - Container".
    pub type_label: String,
    /// When it was last changed, as the list shows it.
    pub updated: String,
    /// How far under the model it is: 0 for the model's own.
    pub depth: usize,
}

/// The diagrams under `root` in `list`, each before those under it, by name among those as
/// deep.
pub fn snapshot_rows(list: &[Summary], root: &DiagramId) -> Vec<SnapshotRow> {
    fn under(list: &[Summary], parent: &DiagramId, depth: usize, rows: &mut Vec<SnapshotRow>) {
        // A diagram can't be its own sub diagram, but the list is bounded anyway.
        if depth > 32 {
            return;
        }
        let mut children: Vec<&Summary> = list
            .iter()
            .filter(|s| s.parent.as_ref() == Some(parent))
            .collect();
        children.sort_by_key(|s| s.meta.name.to_lowercase());
        for child in children {
            rows.push(SnapshotRow {
                id: child.meta.id.clone(),
                name: child.meta.name.clone(),
                type_label: child.type_label(),
                updated: crate::format::date(&child.meta.updated_at),
                depth,
            });
            under(list, &child.meta.id, depth + 1, rows);
        }
    }
    let mut rows = Vec::new();
    under(list, root, 0, &mut rows);
    rows
}

impl ModelEditor {
    /// Sets the diagrams under the model, which the Snapshots tab lists.
    pub fn set_snapshots(&mut self, rows: Vec<SnapshotRow>) {
        self.snapshots = rows;
    }

    pub(super) fn snapshots_ui(&mut self, ui: &mut Ui) {
        hiero_editor::widgets::panel_title(ui, "Snapshots");
        ui.label(
            RichText::new("The diagrams under the model, such as those Snapshot took of its views. Choose one to open it.")
                .weak(),
        );
        ui.add_space(8.0);
        let mut open = None;
        egui::Grid::new(self.salt.with("snapshots"))
            .num_columns(3)
            .spacing([32.0, 8.0])
            .striped(true)
            .show(ui, |ui| {
                for header in ["Name", "Type", "Last updated"] {
                    ui.label(RichText::new(header).strong());
                }
                ui.end_row();
                for row in &self.snapshots {
                    ui.horizontal(|ui| {
                        ui.add_space(row.depth as f32 * 20.0);
                        if ui
                            .link(&row.name)
                            .on_hover_text(format!("Open {}", row.name))
                            .clicked()
                        {
                            open = Some(row.id.clone());
                        }
                    });
                    ui.label(&row.type_label);
                    ui.label(&row.updated);
                    ui.end_row();
                }
            });
        if let Some(diagram) = open {
            self.request = Some(DiagramRequest::Open {
                diagram,
                viewing: true,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hiero_core::model::{DiagramMeta, DiagramTypeId};

    fn summary(id: &str, name: &str, parent: Option<&str>) -> Summary {
        Summary {
            meta: DiagramMeta {
                id: DiagramId(id.into()),
                diagram_type: DiagramTypeId::C4,
                name: name.into(),
                description: None,
                created_at: "2026-12-01T09:00:00.000Z".into(),
                updated_at: "2026-12-01T09:00:00.000Z".into(),
            },
            status: hiero_store::Status {
                saved: true,
                latest: Some(1),
            },
            revision: 1,
            parent: parent.map(|p| DiagramId(p.into())),
            subtype: None,
        }
    }

    #[test]
    fn lists_the_diagrams_under_the_model_as_a_tree() {
        let list = [
            summary("m", "Model", None),
            summary("b", "b view", Some("m")),
            summary("a", "A view", Some("m")),
            summary("c", "Its sub diagram", Some("a")),
            summary("x", "Elsewhere", None),
        ];
        let rows = snapshot_rows(&list, &DiagramId("m".into()));
        let rows: Vec<(&str, usize)> = rows.iter().map(|r| (r.id.0.as_str(), r.depth)).collect();
        assert_eq!(rows, [("a", 0), ("c", 1), ("b", 0)]);
    }
}
