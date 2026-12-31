//! Shared low-level UI controls used across pages, the formatting bar, tabs, and the C4 model tree.

use egui::{Color32, RichText, Ui};
use hiero_editor::theme::palette;

/// The size of the chevron after a dropdown's contents.
pub(crate) const CHEVRON: f32 = 10.0;

/// The vertical gap between a table's rows, with a rule drawn across its middle.
const ROW_GAP: f32 = 20.0;

/// The width of the button that shows or hides a diagram's sub diagrams.
pub(crate) const TREE_TOGGLE: f32 = 16.0;
/// How far each level of sub diagrams is indented.
pub(crate) const TREE_INDENT: f32 = 20.0;

/// `text` as an error is shown.
pub(crate) fn error_text(ui: &Ui, text: &str) -> RichText {
    RichText::new(text).color(palette(ui).error)
}

/// Paints a chevron pointing down, centred on `at`, as after a dropdown's contents.
pub(crate) fn chevron(painter: &egui::Painter, at: egui::Pos2, color: Color32) {
    painter.line(
        vec![
            at + egui::vec2(-3.0, -1.5),
            at + egui::vec2(0.0, 1.5),
            at + egui::vec2(3.0, -1.5),
        ],
        egui::Stroke::new(1.5, color),
    );
}

/// A quiet toolbar button, set apart from the buttons that change the diagram: no face, its
/// icon in the muted text colour, shaded in the accent while hovered, or while `pressed` is
/// `Some(true)` for a toggle. One that can't be used is faded but stays focusable, so focus
/// stays put at the least and the most zoom; its clicks are for the caller to ignore.
pub(crate) fn quiet_button(
    ui: &mut Ui,
    size: egui::Vec2,
    label: &str,
    enabled: bool,
    pressed: Option<bool>,
    icon: impl FnOnce(&egui::Painter, egui::Pos2, Color32),
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let response = response.on_hover_cursor(if enabled {
        egui::CursorIcon::PointingHand
    } else {
        egui::CursorIcon::NotAllowed
    });
    response.widget_info(|| match pressed {
        Some(on) => egui::WidgetInfo::selected(egui::Role::Button, enabled, on, label),
        None => egui::WidgetInfo::labeled(egui::Role::Button, enabled, label),
    });
    let colors = palette(ui);
    let painter = ui.painter();
    let shaded = enabled && (response.hovered() || pressed == Some(true));
    let color = if !enabled {
        colors.text_muted.gamma_multiply(0.45)
    } else if shaded {
        painter.rect_filled(
            rect,
            egui::CornerRadius::same(12),
            colors.accent.gamma_multiply(0.12),
        );
        colors.accent
    } else {
        colors.text_muted
    };
    if response.has_focus() {
        painter.rect_stroke(
            rect,
            egui::CornerRadius::same(12),
            egui::Stroke::new(2.0, colors.accent),
            egui::StrokeKind::Inside,
        );
    }
    icon(painter, rect.center(), color);
    response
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
pub(crate) struct GridLook {
    /// Its rows shaded.
    pub(crate) shaded: bool,
    /// It has no headings row of its own, its headings drawn over it, so its first row is shaded
    /// and gets no rule above it.
    pub(crate) headless: bool,
    /// How far across its shading and rules reach, if not just the grid's width.
    pub(crate) across: Option<egui::Rangef>,
    /// The gap between its rows, if not [`ROW_GAP`].
    pub(crate) row_gap: Option<f32>,
}

/// A [`ruled_grid`] whose rows under its first, the headings, are shaded when `shaded`, as the
/// prototype's diagram list, and the History page's too: from top to bottom, the odd ones from a little toward the surface
/// to the page, and the even ones from a little toward the rules' colour to less so.
pub(crate) fn ruled_grid_with(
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
