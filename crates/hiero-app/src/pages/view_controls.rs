//! The editor toolbar's quiet controls on the right: formatting, download, grid, panels,
//! tagging, perspectives, help, and zoom; plus their button and icon helpers.

use egui::{Align, Color32, Layout, RichText, Ui};
use hiero_editor::editor::{GridMode, Panels, grid_mode, panels, set_grid_mode, set_panels};
use hiero_editor::theme::{DOWNLOAD_ICON, download_icon, palette};
use hiero_editor::{DiagramEditor, fonts};

/// The toolbar's quiet controls on the right: while editing, the formatting controls for
/// what's selected (see `format_bar`); Download, a download icon and a chevron listing the
/// formats to download, SVG and draw.io, and for a C4 diagram or model, or a sequence diagram,
/// DSL (and for C4, JSON); then how the canvas is shown: while editing, Grid, which draws
/// the grid for every diagram as dots, then lines, then not at all; while editing a diagram with tags, the tag buttons;
/// when its elements have perspectives, the perspective button; Help, which shows or hides the editor's instructions;
/// then Zoom out, the zoom, which resets it to 100%, and Zoom in. Zooming says the new zoom to
/// screen readers. They're laid out left to right in a box of their own width, so Tab visits
/// them in the order they're seen. Returns `"svg"`, `"drawio"`, for a C4 diagram or model
/// `"structurizr_dsl"` or `"structurizr_json"`, or for a sequence diagram `"sequence_dsl"`, when
/// a download is clicked.
pub(super) fn view_controls(
    ui: &mut Ui,
    editor: &mut dyn DiagramEditor,
    diagram_type: hiero_core::model::DiagramTypeId,
    look: &dyn Fn() -> crate::format_bar::DiagramLook,
    attributes: Option<bool>,
    restyle: &mut Option<crate::format_bar::Restyle>,
) -> Option<&'static str> {
    use hiero_core::model::DiagramTypeId;
    const BUTTON: egui::Vec2 = egui::vec2(28.0, 24.0);
    const LEVEL: egui::Vec2 = egui::vec2(48.0, 24.0);
    const GAP: f32 = 2.0;
    const GROUP_GAP: f32 = 6.0;
    /// The room either side of the download button's icon and chevron, and between them.
    const DOWNLOAD_PADDING: f32 = 6.0;
    const DOWNLOAD_GAP: f32 = 4.0;
    const DOWNLOAD_WIDTH: f32 = 2.0 * DOWNLOAD_PADDING + DOWNLOAD_ICON + DOWNLOAD_GAP + CHEVRON;
    let viewing = editor.viewing();
    let has_content = editor.has_content();
    let formatting = if viewing {
        hiero_editor::formatting::Formatting::default()
    } else {
        editor.formatting()
    };
    // With nothing selected on the canvas being edited, the diagram's own look in its place.
    let look =
        (!viewing && formatting.is_empty() && editor.canvas_selection() == Some(false)).then(look);
    let formatting_width = crate::format_bar::width(ui, &formatting)
        + look.as_ref().map_or(0.0, crate::format_bar::look_width);
    let mut formats = vec![
        ("SVG", "Export SVG", "svg"),
        ("draw.io", "Export draw.io", "drawio"),
    ];
    match diagram_type {
        DiagramTypeId::C4 | DiagramTypeId::C4Model => {
            // A Structurizr workspace, as DSL or as JSON.
            formats.push(("DSL", "Download Structurizr DSL", "structurizr_dsl"));
            formats.push(("JSON", "Download Structurizr JSON", "structurizr_json"));
        }
        DiagramTypeId::Sequence => {
            formats.push(("DSL", "Download js-sequence-diagrams DSL", "sequence_dsl"));
        }
        _ => {}
    }
    let exports_width = formatting_width + DOWNLOAD_WIDTH + GAP;
    let zoom_width = 2.0 * BUTTON.x + LEVEL.x + 2.0 * GAP;
    // While editing, the Grid and Properties panel buttons.
    let grid_width = if viewing { 0.0 } else { 2.0 * (BUTTON.x + GAP) };
    // While editing a diagram with tags, the tag button and the current tag's name.
    let tags = if viewing {
        Vec::new()
    } else {
        editor.tag_names()
    };
    let applying = editor.applying_tag();
    let choice_id = tag_choice_id();
    let chosen: Option<String> = ui.data(|d| d.get_temp(choice_id));
    // The tag being applied, otherwise the one last chosen, otherwise the top one.
    let current = applying
        .as_ref()
        .or(chosen.as_ref())
        .and_then(|id| tags.iter().find(|(t, _)| t == id))
        .or(tags.first())
        .cloned();
    // Bolder while tagging.
    let tag_font = fonts::font_id(
        13.0,
        if applying.is_some() {
            hiero_core::text::Weight::SemiBold
        } else {
            hiero_core::text::Weight::Regular
        },
    );
    let name_width = current.as_ref().map_or(0.0, |(_, name)| {
        let text = ui
            .painter()
            .layout_no_wrap(name.clone(), tag_font.clone(), Color32::PLACEHOLDER)
            .size()
            .x;
        TAG_NAME_PADDING + text.min(TAG_NAME_MAX) + 4.0 + CHEVRON + 4.0
    });
    let tag_width = if current.is_some() {
        BUTTON.x + GAP + name_width + GAP
    } else {
        0.0
    };
    // Viewing or editing, the perspective button, when the diagram's elements have some.
    let perspectives = editor.perspective_names();
    let perspective = editor.perspective();
    let perspective_width = if perspectives.is_empty() {
        0.0
    } else {
        perspective_button_width(ui, perspective.as_deref()) + GAP
    };
    // Viewing a conceptual diagram whose entities have attributes, the Entity Attributes
    // button, which shows or hides them for now. While editing it's with the diagram's look.
    let viewed_attributes = attributes.filter(|_| viewing);
    let attributes_width = if viewed_attributes.is_some() {
        BUTTON.x + GAP
    } else {
        0.0
    };
    let width = exports_width
        + GAP
        + GROUP_GAP
        + grid_width
        + tag_width
        + attributes_width
        + perspective_width
        + BUTTON.x
        + GAP
        + GROUP_GAP
        + zoom_width;
    let mut action = None;
    ui.allocate_ui_with_layout(
        egui::vec2(width, BUTTON.y),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            crate::format_bar::show(ui, editor, &formatting);
            if let Some(look) = &look {
                *restyle = crate::format_bar::show_look(ui, look);
            }
            // One button listing the formats to download.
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
                        for (format, name, export) in &formats {
                            if ui.button(*format).on_hover_text(*name).clicked() {
                                action = Some(*export);
                            }
                        }
                    });
            }
            ui.add_space(GROUP_GAP);
            // Viewing never shows the grid. Each click draws it the next way.
            if !viewing {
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
                // Whether the Properties are docked on the right: shaded when they are.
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
            if let Some((id, name)) = &current {
                tag_buttons(
                    ui,
                    editor,
                    (id, name),
                    applying.as_deref(),
                    name_width,
                    &tag_font,
                );
            }
            if let Some(shown) = viewed_attributes
                && let Some(change) = crate::format_bar::entity_attributes_button(ui, shown)
            {
                *restyle = Some(change);
            }
            if !perspectives.is_empty() {
                perspective_button(ui, editor, &perspectives, perspective.as_deref());
            }
            // Shaded while the help shows.
            let help = editor.show_help();
            let button = quiet_button(ui, BUTTON, "Help", true, Some(*help), help_icon);
            if button.on_hover_text("Help").clicked() {
                *help = !*help;
            }
            ui.add_space(GROUP_GAP);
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
        },
    );
    action
}

/// Where the tag last chosen from the toolbar is kept, while the app runs. One that the
/// diagram open doesn't have gives way to its top tag.
fn tag_choice_id() -> egui::Id {
    egui::Id::unique("hiero-app.tag-choice")
}

/// The room left and right of a tag's name in the toolbar, the most its name takes before it's
/// cut short, and its chevron's size.
const TAG_NAME_PADDING: f32 = 6.0;
const TAG_NAME_MAX: f32 = 160.0;
pub(crate) const CHEVRON: f32 = 10.0;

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
/// The size of the names in the list of tags, as the current one's in the toolbar, and the
/// most the list takes across before a name wraps.
const TAG_MENU_FONT: f32 = 13.0;
const TAG_MENU_WIDTH: f32 = 240.0;

/// The toolbar's tag buttons, while editing a diagram with tags: the tag icon, which turns
/// tagging with the current tag on and off, so clicking elements puts them in it or takes them
/// out, and the current tag's name beside it, which lists the tags to choose another. The
/// current tag is the top one until another is chosen, and choosing one turns tagging on.
/// While tagging, both are shaded; Escape or pressing empty canvas turns it off too.
fn tag_buttons(
    ui: &mut Ui,
    editor: &mut dyn DiagramEditor,
    (id, name): (&String, &String),
    applying: Option<&str>,
    name_width: f32,
    font: &egui::FontId,
) {
    const BUTTON: egui::Vec2 = egui::vec2(28.0, 24.0);
    let tagging = applying.is_some();
    let label = format!("Tag elements with {name}");
    let icon = quiet_button(ui, BUTTON, &label, true, Some(tagging), |p, c, col| {
        hiero_editor::theme::tag_icon(p, c, 18.0, col, tagging);
    });
    let hint = if tagging {
        format!("Stop tagging elements with {name}")
    } else {
        format!("Tag elements with {name} by selecting them")
    };
    if icon.on_hover_text(hint).clicked() {
        editor.apply_tag(if tagging { None } else { Some(id) });
    }
    let menu_id = egui::Id::unique("hiero-app.tag-menu");
    let open = egui::Popup::is_id_open(ui.ctx(), menu_id);
    let size = egui::vec2(name_width, BUTTON.y);
    let picker = quiet_button(
        ui,
        size,
        &format!("Tag: {name}. Choose another"),
        true,
        Some(tagging || open),
        |p, c, col| {
            let left = c.x - name_width / 2.0 + TAG_NAME_PADDING;
            let mut job = egui::text::LayoutJob::simple_singleline(name.clone(), font.clone(), col);
            job.wrap = egui::text::TextWrapping::truncate_at_width(TAG_NAME_MAX);
            let galley = p.layout_job(job);
            let text = egui::Rect::from_min_size(
                egui::pos2(left, c.y - galley.size().y / 2.0),
                galley.size(),
            );
            p.galley(text.min, galley, col);
            // A chevron down, after the name.
            let at = egui::pos2(text.right() + 4.0 + CHEVRON / 2.0, c.y);
            let stroke = egui::Stroke::new(1.5, col);
            p.line(
                vec![
                    at + egui::vec2(-3.0, -1.5),
                    at + egui::vec2(0.0, 1.5),
                    at + egui::vec2(3.0, -1.5),
                ],
                stroke,
            );
        },
    )
    .on_hover_text("Choose the tag");
    let tags = editor.tag_names();
    let mut chosen = None;
    egui::Popup::menu(&picker)
        .id(menu_id)
        .align(egui::RectAlign::BOTTOM_END)
        .show(|ui| {
            hiero_editor::widgets::menu_heading(ui, "Tag elements with");
            // Long names wrap, their lines closer together than the tags are, in the size of
            // the tag's name in the toolbar.
            ui.set_max_width(TAG_MENU_WIDTH);
            ui.spacing_mut().button_padding = egui::vec2(8.0, 3.0);
            for (tag_id, tag_name) in &tags {
                let current = tag_id == id;
                let text = format!("{}  {tag_name}", if current { "✓" } else { "   " });
                let text = RichText::new(text)
                    .font(fonts::font_id(
                        TAG_MENU_FONT,
                        hiero_core::text::Weight::Regular,
                    ))
                    .line_height(Some((TAG_MENU_FONT * 1.2).round()));
                let text = if current {
                    text.color(palette(ui).accent).strong()
                } else {
                    text
                };
                let button = egui::Button::new(text)
                    .wrap()
                    .min_size(egui::vec2(0.0, 24.0))
                    .corner_radius(6.0);
                if ui.add(button).clicked() {
                    chosen = Some(tag_id.clone());
                }
            }
        });
    // Choosing a tag makes it current, and tags with it.
    if let Some(tag) = chosen {
        ui.data_mut(|d| d.insert_temp(tag_choice_id(), tag.clone()));
        editor.apply_tag(Some(&tag));
    }
}

/// The font of the perspective button's name: semibold while a perspective is shown.
fn perspective_font(shown: Option<&str>) -> egui::FontId {
    fonts::font_id(
        13.0,
        if shown.is_some() {
            hiero_core::text::Weight::SemiBold
        } else {
            hiero_core::text::Weight::Regular
        },
    )
}

/// The size of the perspective button's cube icon, and the room either side of what it holds.
const CUBE: f32 = 18.0;
const PERSPECTIVE_PADDING: f32 = 6.0;

/// How wide the perspective button is, showing `shown` or "None".
fn perspective_button_width(ui: &Ui, shown: Option<&str>) -> f32 {
    let text = ui
        .painter()
        .layout_no_wrap(
            shown.unwrap_or("None").to_owned(),
            perspective_font(shown),
            Color32::PLACEHOLDER,
        )
        .size()
        .x;
    2.0 * PERSPECTIVE_PADDING + CUBE + 4.0 + text.min(TAG_NAME_MAX) + 4.0 + CHEVRON
}

/// The toolbar's perspective button, viewing or editing, when the diagram's elements have
/// perspectives: a cube with one face shaded, the perspective shown (or "None"), and a chevron,
/// which lists None and each perspective to choose from. Shaded while a perspective is shown
/// or the list is open.
fn perspective_button(
    ui: &mut Ui,
    editor: &mut dyn DiagramEditor,
    names: &[String],
    shown: Option<&str>,
) {
    let menu_id = egui::Id::unique("hiero-app.perspective-menu");
    let open = egui::Popup::is_id_open(ui.ctx(), menu_id);
    let width = perspective_button_width(ui, shown);
    let font = perspective_font(shown);
    let label = match shown {
        Some(name) => format!("Perspective: {name}. Choose another"),
        None => "Perspective: None. Choose a perspective".to_owned(),
    };
    let button = quiet_button(
        ui,
        egui::vec2(width, 24.0),
        &label,
        true,
        Some(shown.is_some() || open),
        |p, c, col| {
            let left = c.x - width / 2.0 + PERSPECTIVE_PADDING;
            cube_icon(p, egui::pos2(left + CUBE / 2.0, c.y), col);
            let mut job = egui::text::LayoutJob::simple_singleline(
                shown.unwrap_or("None").to_owned(),
                font.clone(),
                col,
            );
            job.wrap = egui::text::TextWrapping::truncate_at_width(TAG_NAME_MAX);
            let galley = p.layout_job(job);
            let text = egui::Rect::from_min_size(
                egui::pos2(left + CUBE + 4.0, c.y - galley.size().y / 2.0),
                galley.size(),
            );
            p.galley(text.min, galley, col);
            // A chevron down, after the name.
            let at = egui::pos2(text.right() + 4.0 + CHEVRON / 2.0, c.y);
            p.line(
                vec![
                    at + egui::vec2(-3.0, -1.5),
                    at + egui::vec2(0.0, 1.5),
                    at + egui::vec2(3.0, -1.5),
                ],
                egui::Stroke::new(1.5, col),
            );
        },
    )
    .on_hover_text("Choose perspective");
    let mut chosen = None;
    egui::Popup::menu(&button)
        .id(menu_id)
        .align(egui::RectAlign::BOTTOM_END)
        .show(|ui| {
            hiero_editor::widgets::menu_heading(ui, "Perspective");
            let none = std::iter::once(None);
            for name in none.chain(names.iter().map(|n| Some(n.as_str()))) {
                let current = name == shown;
                let text = format!(
                    "{}  {}",
                    if current { "✓" } else { "   " },
                    name.unwrap_or("None")
                );
                let text = if current {
                    RichText::new(text).color(palette(ui).accent).strong()
                } else {
                    RichText::new(text)
                };
                if ui.button(text).clicked() {
                    chosen = Some(name.map(str::to_owned));
                }
            }
        });
    if let Some(name) = chosen {
        editor.set_perspective(name.as_deref());
    }
}

/// Paints the prototype's 18px cube, drawn on a 20-unit grid, with its right face filled.
fn cube_icon(painter: &egui::Painter, center: egui::Pos2, color: Color32) {
    let scale = CUBE / 20.0;
    let at = |x: f32, y: f32| center + egui::vec2(x - 10.0, y - 10.0) * scale;
    painter.add(egui::Shape::convex_polygon(
        vec![
            at(10.0, 10.0),
            at(16.5, 6.25),
            at(16.5, 13.75),
            at(10.0, 17.5),
        ],
        color,
        egui::Stroke::NONE,
    ));
    let stroke = egui::Stroke::new(1.6 * scale, color);
    painter.add(egui::Shape::closed_line(
        vec![
            at(10.0, 2.5),
            at(16.5, 6.25),
            at(16.5, 13.75),
            at(10.0, 17.5),
            at(3.5, 13.75),
            at(3.5, 6.25),
        ],
        stroke,
    ));
    painter.line(vec![at(3.5, 6.25), at(10.0, 10.0), at(16.5, 6.25)], stroke);
    painter.line_segment([at(10.0, 10.0), at(10.0, 17.5)], stroke);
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

/// Paints the prototype's 18px magnifier, drawn on a 20-unit grid: with a plus to zoom in, or a
/// minus to zoom out.
fn magnifier_icon(painter: &egui::Painter, center: egui::Pos2, color: Color32, plus: bool) {
    let scale = 18.0 / 20.0;
    let at = |x: f32, y: f32| center + egui::vec2(x - 10.0, y - 10.0) * scale;
    let stroke = egui::Stroke::new(1.8 * scale, color);
    painter.circle_stroke(at(8.5, 8.5), 5.75 * scale, stroke);
    let line = |from: (f32, f32), to: (f32, f32)| {
        painter.line_segment([at(from.0, from.1), at(to.0, to.1)], stroke);
    };
    line((13.0, 13.0), (17.5, 17.5));
    line((6.0, 8.5), (11.0, 8.5));
    if plus {
        line((8.5, 6.0), (8.5, 11.0));
    }
}

/// Paints the prototype's 18px help icon, drawn on a 20-unit grid: a question mark in a circle.
fn help_icon(painter: &egui::Painter, center: egui::Pos2, color: Color32) {
    use std::f32::consts::PI;
    const STEPS: u8 = 16;
    let scale = 18.0 / 20.0;
    let at = |x: f32, y: f32| center + egui::vec2(x - 10.0, y - 10.0) * scale;
    let stroke = egui::Stroke::new(1.7 * scale, color);
    painter.circle_stroke(at(10.0, 10.0), 7.75 * scale, stroke);
    // The hook: over the top of a circle about (10, 7.75), from its left round to its lower
    // right, then a curve down into the stem.
    let end = 1.95_f32.atan2(1.15);
    let mut points: Vec<egui::Pos2> = (0..=STEPS)
        .map(|i| {
            let angle = PI + (PI + end) * f32::from(i) / f32::from(STEPS);
            at(10.0 + 2.25 * angle.cos(), 7.75 + 2.25 * angle.sin())
        })
        .collect();
    let (p0, c1, c2, p3) = ((11.15, 9.7), (10.45, 10.1), (10.0, 10.65), (10.0, 11.5));
    for i in 1..=STEPS / 2 {
        let t = f32::from(i) / f32::from(STEPS / 2);
        let u = 1.0 - t;
        let bez = |a: f32, b: f32, c: f32, d: f32| {
            u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d
        };
        points.push(at(bez(p0.0, c1.0, c2.0, p3.0), bez(p0.1, c1.1, c2.1, p3.1)));
    }
    points.push(at(10.0, 11.75));
    painter.add(egui::Shape::line(points, stroke));
    // The dot, as the prototype's round stroke draws it.
    painter.circle_filled(at(10.0, 14.25), (0.4 + 1.7 / 2.0) * scale, color);
}

/// Paints the prototype's 18px grid icon: three rows of three dots, on a 20-unit grid.
fn grid_icon(painter: &egui::Painter, center: egui::Pos2, color: Color32, mode: GridMode) {
    let scale = 18.0 / 20.0;
    let at = |x: f32, y: f32| center + egui::vec2(x - 10.0, y - 10.0) * scale;
    // Lines for grid lines; dots otherwise, as for no grid, which the button shows unshaded.
    if mode == GridMode::Lines {
        let stroke = egui::Stroke::new(1.4 * scale, color);
        for v in [4.0, 10.0, 16.0] {
            painter.line_segment([at(v, 3.0), at(v, 17.0)], stroke);
            painter.line_segment([at(3.0, v), at(17.0, v)], stroke);
        }
        return;
    }
    for y in [4.0, 10.0, 16.0] {
        for x in [4.0, 10.0, 16.0] {
            let at = center + egui::vec2(x - 10.0, y - 10.0) * scale;
            painter.circle_filled(at, 1.4 * scale, color);
        }
    }
}

/// Paints the prototype's 18px Properties panel icon, on a 20-unit grid: a window with a panel
/// at each side when `docked`, or one tab-topped panel on its left.
fn panels_icon(painter: &egui::Painter, center: egui::Pos2, color: Color32, docked: bool) {
    let scale = 18.0 / 20.0;
    let at = |x: f32, y: f32| center + egui::vec2(x - 10.0, y - 10.0) * scale;
    let stroke = egui::Stroke::new(1.5 * scale, color);
    painter.rect_stroke(
        egui::Rect::from_min_max(at(2.5, 3.5), at(17.5, 16.5)),
        2.0 * scale,
        stroke,
        egui::StrokeKind::Middle,
    );
    let line = |from: (f32, f32), to: (f32, f32)| {
        painter.line_segment([at(from.0, from.1), at(to.0, to.1)], stroke);
    };
    if docked {
        line((6.75, 3.5), (6.75, 16.5));
        line((13.25, 3.5), (13.25, 16.5));
        return;
    }
    line((8.5, 3.5), (8.5, 16.5));
    line((2.5, 7.5), (8.5, 7.5));
    line((5.5, 3.5), (5.5, 7.5));
}
