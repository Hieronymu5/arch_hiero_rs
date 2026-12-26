//! The editor toolbar's quiet controls on the right: formatting, download, grid, panels,
//! tagging, perspectives, help, and zoom; plus the button they're made of.

mod icons;
mod perspectives;
mod tags;

use egui::{Align, Color32, Layout, Ui};
use hiero_core::model::DiagramTypeId;
use hiero_editor::editor::{GridMode, Panels, grid_mode, panels, set_grid_mode, set_panels};
use hiero_editor::theme::{DOWNLOAD_ICON, download_icon, palette};
use hiero_editor::{DiagramEditor, fonts};

use crate::app::ExportFormat;
use icons::{grid_icon, help_icon, magnifier_icon, panels_icon};
use tags::{CurrentTag, tag_buttons};

/// The size of a button with an icon alone, and of the zoom's.
const BUTTON: egui::Vec2 = egui::vec2(28.0, 24.0);
const LEVEL: egui::Vec2 = egui::vec2(48.0, 24.0);
/// The gap between buttons, and what's added to it between groups of them.
const GAP: f32 = 2.0;
const GROUP_GAP: f32 = 6.0;
/// The room either side of the download button's icon and chevron, and between them.
const DOWNLOAD_PADDING: f32 = 6.0;
const DOWNLOAD_GAP: f32 = 4.0;
const DOWNLOAD_WIDTH: f32 = 2.0 * DOWNLOAD_PADDING + DOWNLOAD_ICON + DOWNLOAD_GAP + CHEVRON;

/// The room either side of a button holding a name, such as a tag's; the most the name takes
/// before it's cut short; and the size of the chevron after it.
const NAME_PADDING: f32 = 6.0;
const NAME_MAX: f32 = 160.0;
pub(crate) const CHEVRON: f32 = 10.0;

/// The toolbar's quiet controls on the right: while editing, the formatting controls for
/// what's selected (see `format_bar`), or with nothing selected, the diagram's own look, as
/// `look` gives it; Download; then how the canvas is shown: while editing, Grid and the
/// Properties panel, and for a diagram with tags, the tag buttons; while viewing a conceptual
/// diagram whose entities have attributes, whether they show, as `attributes` says; when its
/// elements have perspectives, the perspective button; Help, which shows or hides the editor's
/// instructions; then the zoom. They're laid out left to right in a box of their own width, so
/// Tab visits them in the order they're seen. What's changed of the diagram's look goes in
/// `restyle`. Returns the format to download when one is clicked.
pub(super) fn view_controls(
    ui: &mut Ui,
    editor: &mut dyn DiagramEditor,
    diagram_type: DiagramTypeId,
    look: &dyn Fn() -> crate::format_bar::DiagramLook,
    attributes: Option<bool>,
    restyle: &mut Option<crate::format_bar::Restyle>,
) -> Option<ExportFormat> {
    let viewing = editor.viewing();
    let formatting = if viewing {
        hiero_editor::formatting::Formatting::default()
    } else {
        editor.formatting()
    };
    // With nothing selected on the canvas being edited, the diagram's own look in its place.
    let look =
        (!viewing && formatting.is_empty() && editor.canvas_selection() == Some(false)).then(look);
    let tag = if viewing {
        None
    } else {
        CurrentTag::of(ui, editor)
    };
    let perspectives = editor.perspective_names();
    let perspective = editor.perspective();
    // While editing, this is with the diagram's look.
    let attributes = attributes.filter(|_| viewing);

    let mut width = crate::format_bar::width(ui, &formatting)
        + look.as_ref().map_or(0.0, crate::format_bar::look_width)
        + DOWNLOAD_WIDTH
        + 2.0 * GAP
        + GROUP_GAP;
    if !viewing {
        width += 2.0 * (BUTTON.x + GAP);
    }
    if let Some(tag) = &tag {
        width += tag.width(ui);
    }
    if attributes.is_some() {
        width += BUTTON.x + GAP;
    }
    if !perspectives.is_empty() {
        width += perspectives::width(ui, perspective.as_deref()) + GAP;
    }
    // Help, then the zoom.
    width += BUTTON.x + GAP + GROUP_GAP + 2.0 * BUTTON.x + LEVEL.x + 2.0 * GAP;

    ui.allocate_ui_with_layout(
        egui::vec2(width, BUTTON.y),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            crate::format_bar::show(ui, editor, &formatting);
            if let Some(look) = &look {
                *restyle = crate::format_bar::show_look(ui, look);
            }
            let download = download_button(ui, editor.has_content(), diagram_type);
            ui.add_space(GROUP_GAP);
            // Viewing never shows the grid.
            if !viewing {
                grid_button(ui);
                panels_button(ui);
            }
            if let Some(tag) = &tag {
                tag_buttons(ui, editor, tag);
            }
            if let Some(shown) = attributes
                && let Some(change) = crate::format_bar::entity_attributes_button(ui, shown)
            {
                *restyle = Some(change);
            }
            if !perspectives.is_empty() {
                perspectives::perspective_button(ui, editor, &perspectives, perspective.as_deref());
            }
            help_button(ui, editor.show_help());
            ui.add_space(GROUP_GAP);
            zoom_buttons(ui, editor);
            download
        },
    )
    .inner
}

/// The formats a diagram of type `diagram_type` downloads as, each as it's listed, with what
/// its button says when it's pointed at.
fn download_formats(
    diagram_type: DiagramTypeId,
) -> Vec<(&'static str, &'static str, ExportFormat)> {
    let mut formats = vec![
        ("SVG", "Export SVG", ExportFormat::Svg),
        ("draw.io", "Export draw.io", ExportFormat::Drawio),
    ];
    match diagram_type {
        DiagramTypeId::C4 | DiagramTypeId::C4Model => {
            // A Structurizr workspace, as DSL or as JSON.
            formats.push((
                "DSL",
                "Download Structurizr DSL",
                ExportFormat::StructurizrDsl,
            ));
            formats.push((
                "JSON",
                "Download Structurizr JSON",
                ExportFormat::StructurizrJson,
            ));
        }
        DiagramTypeId::Sequence => {
            formats.push((
                "DSL",
                "Download js-sequence-diagrams DSL",
                ExportFormat::SequenceDsl,
            ));
        }
        _ => {}
    }
    formats
}

/// One button listing the formats to download, when the diagram has something on it. Returns
/// the one clicked.
fn download_button(
    ui: &mut Ui,
    has_content: bool,
    diagram_type: DiagramTypeId,
) -> Option<ExportFormat> {
    let mut chosen = None;
    let menu_id = egui::Id::unique("hiero-app.download-menu");
    let open = egui::Popup::is_id_open(ui.ctx(), menu_id);
    let button = quiet_button(
        ui,
        egui::vec2(DOWNLOAD_WIDTH, BUTTON.y),
        "Download",
        has_content,
        Some(open),
        |p, c, col| {
            let left = c.x - DOWNLOAD_WIDTH / 2.0 + DOWNLOAD_PADDING;
            download_icon(p, egui::pos2(left + DOWNLOAD_ICON / 2.0, c.y), col);
            chevron(
                p,
                egui::pos2(left + DOWNLOAD_ICON + DOWNLOAD_GAP + CHEVRON / 2.0, c.y),
                col,
            );
        },
    )
    .on_hover_text("Download");
    if has_content {
        egui::Popup::menu(&button)
            .id(menu_id)
            .align(egui::RectAlign::BOTTOM_END)
            .show(|ui| {
                hiero_editor::widgets::menu_heading(ui, "Download");
                for (format, name, export) in download_formats(diagram_type) {
                    if ui.button(format).on_hover_text(name).clicked() {
                        chosen = Some(export);
                    }
                }
            });
    }
    chosen
}

/// Grid, which draws the grid for every diagram as dots, then lines, then not at all: each
/// click the next way.
fn grid_button(ui: &mut Ui) {
    let mode = grid_mode(ui.ctx());
    let label = format!("Grid: {}", mode.label());
    let grid = quiet_button(
        ui,
        BUTTON,
        &label,
        true,
        Some(mode != GridMode::None),
        |p, c, col| grid_icon(p, c, col, mode),
    );
    let hint = match mode {
        GridMode::None => "Grid: None (click for dotted grid)",
        GridMode::Dots => "Grid: Dots (click for grid lines)",
        GridMode::Lines => "Grid: Lines (click to hide grid)",
    };
    if grid.on_hover_text(hint).clicked() {
        set_grid_mode(ui.ctx(), mode.next());
    }
}

/// Whether the Properties are docked on the right, for every diagram.
fn panels_button(ui: &mut Ui) {
    // Shaded when they are.
    let shown = panels(ui.ctx());
    let (label, hint) = if shown.docked {
        (
            "Properties panel: Docked right (switch to tabbed Elements and Properties)",
            "Properties: Always on, right side (click for tabbed Elements / Properties)",
        )
    } else {
        (
            "Properties panel: Tabbed with Elements (dock Properties on the right)",
            "Properties: Tabbed with Elements (click to dock Properties on the right)",
        )
    };
    let button = quiet_button(ui, BUTTON, label, true, Some(shown.docked), |p, c, col| {
        panels_icon(p, c, col, shown.docked);
    });
    if button.on_hover_text(hint).clicked() {
        set_panels(
            ui.ctx(),
            Panels {
                docked: !shown.docked,
                ..shown
            },
        );
    }
}

/// Help, shaded while the help shows.
fn help_button(ui: &mut Ui, help: &mut bool) {
    let button = quiet_button(ui, BUTTON, "Help", true, Some(*help), help_icon);
    if button.on_hover_text("Help").clicked() {
        *help = !*help;
    }
}

/// Zoom out, the zoom, which resets it to 100%, and Zoom in. Zooming says the new zoom to
/// screen readers.
fn zoom_buttons(ui: &mut Ui, editor: &mut dyn DiagramEditor) {
    let (can_in, can_out) = editor.can_zoom();
    let before = editor.zoom_percent();
    let zoom_out = quiet_button(ui, BUTTON, "Zoom out", can_out, None, |p, c, col| {
        magnifier_icon(p, c, col, false);
    });
    if zoom_out.on_hover_text("Zoom out (Cmd+Minus)").clicked() && can_out {
        editor.zoom_by(-1);
    }
    let label = format!("Zoom {before}%, reset to 100%");
    let level = quiet_button(ui, LEVEL, &label, true, None, |p, c, col| {
        p.text(
            c,
            egui::Align2::CENTER_CENTER,
            format!("{before}%"),
            egui::FontId::proportional(13.0),
            col,
        );
    });
    if level.on_hover_text("Reset to 100%").clicked() {
        editor.reset_zoom();
    }
    let zoom_in = quiet_button(ui, BUTTON, "Zoom in", can_in, None, |p, c, col| {
        magnifier_icon(p, c, col, true);
    });
    if zoom_in.on_hover_text("Zoom in (Cmd+Plus)").clicked() && can_in {
        editor.zoom_by(1);
    }
    let after = editor.zoom_percent();
    if after != before {
        editor.set_announcement(format!("Zoom {after}%"));
    }
}

/// The font of a name in the toolbar, such as a tag's: bolder while it's in use.
fn name_font(in_use: bool) -> egui::FontId {
    fonts::font_id(
        13.0,
        if in_use {
            hiero_core::text::Weight::SemiBold
        } else {
            hiero_core::text::Weight::Regular
        },
    )
}

/// How wide `name` is in the toolbar.
fn name_width(ui: &Ui, name: &str, in_use: bool) -> f32 {
    let text =
        ui.painter()
            .layout_no_wrap(name.to_owned(), name_font(in_use), Color32::PLACEHOLDER);
    text.size().x.min(NAME_MAX)
}

/// Paints `name`, cut short when it's long, with a chevron after it, from `at`, the middle of
/// its left side.
fn name_and_chevron(
    painter: &egui::Painter,
    at: egui::Pos2,
    name: &str,
    font: &egui::FontId,
    color: Color32,
) {
    let mut job = egui::text::LayoutJob::simple_singleline(name.to_owned(), font.clone(), color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(NAME_MAX);
    let galley = painter.layout_job(job);
    let size = galley.size();
    painter.galley(egui::pos2(at.x, at.y - size.y / 2.0), galley, color);
    let after = egui::pos2(at.x + size.x + 4.0 + CHEVRON / 2.0, at.y);
    chevron(painter, after, color);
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
