//! Shared table, tree-toggle, and ruled-grid helpers used by pages and the C4 model tree.

use egui::{RichText, Ui};
use hiero_editor::fonts;
use hiero_editor::theme::palette;

use crate::list_sort::ListSort;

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

/// The vertical gap between a table's rows, with a rule drawn across its middle.
const ROW_GAP: f32 = 20.0;

/// The width of the button that shows or hides a diagram's sub diagrams.
pub(crate) const TREE_TOGGLE: f32 = 16.0;
/// How far each level of sub diagrams is indented.
pub(crate) const TREE_INDENT: f32 = 20.0;

/// A boxed + that shows a diagram's sub diagrams, or a boxed − that hides them.
pub(super) fn expand_toggle(ui: &mut Ui, expanded: bool, name: &str) -> egui::Response {
    let label = if expanded {
        format!("Hide the sub diagrams of {name}")
    } else {
        format!("Show the sub diagrams of {name}")
    };
    tree_toggle(ui, expanded, &label)
}

/// A boxed + that shows what a row of a tree holds, or a boxed − that hides it, named `label`
/// for its tooltip and screen readers.
pub(crate) fn tree_toggle(ui: &mut Ui, expanded: bool, label: &str) -> egui::Response {
    let (_, response) =
        ui.allocate_exact_size(egui::vec2(TREE_TOGGLE, TREE_TOGGLE), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    ui.ctx()
        .accesskit_node_builder(response.id, |node| node.set_expanded(expanded));
    paint_toggle(ui, &response, !expanded);
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(label)
}

/// A boxed − that does nothing, for a row of a tree that holds nothing.
pub(crate) fn leaf_marker(ui: &mut Ui) {
    let (_, response) =
        ui.allocate_exact_size(egui::vec2(TREE_TOGGLE, TREE_TOGGLE), egui::Sense::hover());
    paint_toggle(ui, &response, false);
}

/// Paints a boxed + or −.
fn paint_toggle(ui: &Ui, response: &egui::Response, plus: bool) {
    let stroke = ui.style().interact(response).fg_stroke;
    let painter = ui.painter();
    let square = egui::Rect::from_center_size(response.rect.center(), egui::vec2(11.0, 11.0));
    painter.rect_stroke(square, 2.0, stroke, egui::StrokeKind::Inside);
    let c = square.center();
    let arm = 2.5;
    painter.hline((c.x - arm)..=(c.x + arm), c.y, stroke);
    if plus {
        painter.vline(c.x, (c.y - arm)..=(c.y + arm), stroke);
    }
}

/// A table of rows separated by subtle rules, like the prototype's tables. `rows` adds the
/// cells and calls `end_row` after each row, which records where the rule goes.
pub(crate) fn ruled_grid(
    ui: &mut Ui,
    id: &str,
    columns: usize,
    rows: impl FnOnce(&mut Ui, &mut dyn FnMut(&mut Ui)),
) {
    ruled_grid_with(ui, id, columns, GridLook::default(), rows);
}

/// How a [`ruled_grid_with`] looks.
#[derive(Clone, Copy, Default)]
pub(super) struct GridLook {
    /// Its rows shaded.
    pub(super) shaded: bool,
    /// It has no headings row of its own, its headings drawn over it, so its first row is shaded
    /// and gets no rule above it.
    pub(super) headless: bool,
    /// How far across its shading and rules reach, if not just the grid's width.
    pub(super) across: Option<egui::Rangef>,
    /// The gap between its rows, if not [`ROW_GAP`].
    pub(super) row_gap: Option<f32>,
}

/// A [`ruled_grid`] whose rows under its first, the headings, are shaded when `shaded`, as the
/// prototype's diagram list, and the History page's too: from top to bottom, the odd ones from a little toward the surface
/// to the page, and the even ones from a little toward the rules' colour to less so.
pub(super) fn ruled_grid_with(
    ui: &mut Ui,
    id: &str,
    columns: usize,
    look: GridLook,
    rows: impl FnOnce(&mut Ui, &mut dyn FnMut(&mut Ui)),
) {
    // The shading goes under the rows, once they're laid out.
    let shading = ui.painter().add(egui::Shape::Noop);
    let gap = look.row_gap.unwrap_or(ROW_GAP);
    // Without headings, the first row starts at the top.
    let mut rules = if look.headless {
        vec![ui.cursor().min.y - gap / 2.0]
    } else {
        Vec::new()
    };
    let grid = egui::Grid::new(id)
        .num_columns(columns)
        .spacing([24.0, gap])
        .show(ui, |ui| {
            rows(ui, &mut |ui: &mut Ui| {
                ui.end_row();
                rules.push(ui.cursor().min.y - gap / 2.0);
            });
        });
    let x = look.across.unwrap_or_else(|| grid.response.rect.x_range());
    if look.shaded {
        let colors = palette(ui);
        let page = ui.visuals().panel_fill;
        let meshes = rules
            .windows(2)
            .enumerate()
            .map(|(i, ys)| {
                let (top, bottom) = if i % 2 == 0 {
                    (page.lerp_to_gamma(colors.surface, 0.7), page)
                } else {
                    (
                        page.lerp_to_gamma(colors.border, 0.42),
                        page.lerp_to_gamma(colors.border, 0.16),
                    )
                };
                let rect = egui::Rect::from_x_y_ranges(x, ys[0]..=ys[1]);
                let mut mesh = egui::Mesh::default();
                for (corner, color) in [
                    (rect.left_top(), top),
                    (rect.right_top(), top),
                    (rect.right_bottom(), bottom),
                    (rect.left_bottom(), bottom),
                ] {
                    mesh.colored_vertex(corner, color);
                }
                mesh.add_triangle(0, 1, 2);
                mesh.add_triangle(0, 2, 3);
                egui::Shape::mesh(mesh)
            })
            .collect();
        ui.painter().set(shading, egui::Shape::Vec(meshes));
    }
    // No rule under the last row, nor over the first without headings.
    rules.pop();
    let stroke = egui::Stroke::new(1.0, palette(ui).border);
    for y in rules.into_iter().skip(usize::from(look.headless)) {
        ui.painter().hline(x, y, stroke);
    }
}
