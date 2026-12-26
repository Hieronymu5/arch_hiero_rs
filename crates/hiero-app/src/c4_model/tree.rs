//! The model's tree: its elements, each with what it holds, and its environments.

use egui::{RichText, Ui};
use hiero_structurizr::index::index_model;
use hiero_structurizr::model::edits::type_label;
use hiero_structurizr::model::views::{ModelTreeNode, TreeKind, deployment_tree, model_tree};

use super::ModelEditor;
use super::editor::TreeButton;

/// The extra room between the elements in the model tree, each a name over its type.
pub(super) const TREE_GAP: f32 = 2.0;

/// The size of an element's name in the model tree, and of its type under it.
pub(super) const TREE_NAME_SIZE: f32 = 14.0;

pub(super) const TREE_TYPE_SIZE: f32 = 12.0;

impl ModelEditor {
    /// Expands the tree down to `id`.
    pub(super) fn expand_to(&mut self, id: &str) {
        let index = index_model(&self.workspace);
        let mut at = index.element(id).and_then(|e| e.parent_id.clone());
        while let Some(parent) = at {
            at = index.element(&parent).and_then(|e| e.parent_id.clone());
            self.expanded.insert(parent);
        }
    }

    pub(super) fn tree_ui(&mut self, ui: &mut Ui) {
        let model = model_tree(&self.workspace);
        let deployment = deployment_tree(&self.workspace);
        let mut chose: Option<String> = None;
        let mut toggled: Option<String> = None;
        if model.is_empty() && deployment.is_empty() {
            ui.label(
                RichText::new(if self.viewing {
                    "The model is empty. Choose DSL to paste a workspace’s Structurizr DSL, or Edit to add to it."
                } else {
                    "The model is empty: add a person or a software system to start it."
                })
                .weak(),
            );
        }
        // Leaves are marked, to line up with the toggles, only when there are toggles.
        let nested = model
            .iter()
            .chain(&deployment)
            .any(|n| !n.children.is_empty());
        for node in model.iter().chain(&deployment) {
            self.tree_node(ui, node, 0, nested, &mut chose, &mut toggled);
        }
        if let Some(id) = toggled
            && !self.expanded.remove(&id)
        {
            self.expanded.insert(id);
        }
        // Choosing what's chosen again chooses the whole model.
        if let Some(id) = chose {
            let next = (self.selected.as_ref() != Some(&id)).then_some(id);
            self.choose(next);
        }
    }

    pub(super) fn tree_node(
        &self,
        ui: &mut Ui,
        node: &ModelTreeNode,
        depth: usize,
        nested: bool,
        chose: &mut Option<String>,
        toggled: &mut Option<String>,
    ) {
        let expanded = self.expanded.contains(&node.id);
        let kind = match node.kind {
            TreeKind::Element(t) => type_label(t),
            TreeKind::Environment => "Deployment Environment",
        };
        let mut kind_line = kind.to_owned();
        if let Some(t) = &node.technology {
            kind_line.push_str(&format!(" · {t}"));
        }
        let selected = self.selected.as_deref() == Some(node.id.as_str());
        let marked = nested || !node.children.is_empty();
        ui.horizontal_top(|ui| {
            // As the diagram list's tree: each level indented, a boxed + or − that shows or
            // hides what an element holds, and a boxed − beside one that holds nothing, unless
            // nothing in the tree holds anything.
            ui.add_space(depth as f32 * crate::pages::TREE_INDENT);
            let marker = if marked {
                crate::pages::TREE_TOGGLE + ui.spacing().item_spacing.x
            } else {
                0.0
            };
            let button = TreeButton::new(
                ui,
                &node.name,
                &kind_line,
                selected,
                ui.available_width() - marker,
            );
            if marked {
                // In the middle of the row, beside the button.
                ui.vertical(|ui| {
                    ui.add_space((button.height() - crate::pages::TREE_TOGGLE) / 2.0);
                    if node.children.is_empty() {
                        crate::pages::leaf_marker(ui);
                    } else {
                        let hint = if expanded {
                            format!("Hide what {} holds", node.name)
                        } else {
                            format!("Show what {} holds", node.name)
                        };
                        if crate::pages::tree_toggle(ui, expanded, &hint).clicked() {
                            *toggled = Some(node.id.clone());
                        }
                    }
                });
            }
            if button
                .show(ui, &node.name, node.description.as_deref())
                .clicked()
            {
                *chose = Some(node.id.clone());
            }
        });
        // A little room between the buttons.
        ui.add_space(TREE_GAP);
        if expanded {
            for child in &node.children {
                self.tree_node(ui, child, depth + 1, nested, chose, toggled);
            }
        }
    }
}
