//! Table header and expand-toggle helpers for pages.

use egui::{RichText, Ui};
use hiero_editor::fonts;

use crate::list_sort::ListSort;
pub(super) use crate::ui_controls::{
    GridLook, TREE_INDENT, leaf_marker, ruled_grid, ruled_grid_with, tree_toggle,
};

/// A table's header row, in bold. The caller ends the row.
pub(super) fn column_headers(ui: &mut Ui, headers: &[&str]) {
    let size = egui::TextStyle::Body.resolve(ui.style()).size;
    for header in headers {
        ui.label(
            RichText::new(*header)
                .font(fonts::bold(size))
                .color(ui.visuals().strong_text_color()),
        );
    }
}

/// A column's header that sorts the table when clicked, with an arrow after it when the
/// table is sorted by it.
pub(super) fn sort_header(ui: &mut Ui, header: &str, sort: Option<ListSort>) -> egui::Response {
    let size = egui::TextStyle::Body.resolve(ui.style()).size;
    let text = match sort {
        Some(sort) => format!("{header} {}", sort.arrow()),
        None => header.to_owned(),
    };
    ui.add(
        egui::Label::new(
            RichText::new(text)
                .font(fonts::bold(size))
                .color(ui.visuals().strong_text_color()),
        )
        .sense(egui::Sense::click()),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A boxed + that shows a diagram's sub diagrams, or a boxed − that hides them.
pub(super) fn expand_toggle(ui: &mut Ui, expanded: bool, name: &str) -> egui::Response {
    let label = if expanded {
        format!("Hide the sub diagrams of {name}")
    } else {
        format!("Show the sub diagrams of {name}")
    };
    tree_toggle(ui, expanded, &label)
}
