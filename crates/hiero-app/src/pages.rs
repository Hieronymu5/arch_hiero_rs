//! The app's pages: the list of diagrams, the Add diagram form and a diagram's Settings, the editor
//! with its toolbar, and a diagram's history; and the dialogs over them.

use std::path::{Path, PathBuf};

use egui::{Align, Color32, Key, Layout, Modifiers, RichText, Ui};
use hiero_core::history::validate_version_description;
use hiero_core::model::{
    DiagramId, DiagramTypeId, LineWeight, validate_description, validate_name,
};
use hiero_editor::editor::{GridMode, Panels, grid_mode, panels, set_grid_mode, set_panels};
use hiero_editor::theme::{
    BRIGHTNESS_STEPS, Brightness, CONTENT_INSET, DOWNLOAD_ICON, accent_button, choice_button,
    danger_button, download_icon, field_label, form_style, page_button, palette, row_button,
    set_accent_brightness, set_background_brightness,
};
use hiero_editor::widgets::{color_swatch, shown_color};
use hiero_editor::{DiagramEditor, fonts};
use hiero_store::Status;

use crate::app::{App, DetailsForm, DetailsTab, Dialog, ExportFormat, Outcome, Page, TagsForm};
use crate::brand::{
    HEADER_RULE_WIDTH, HeaderColors, TypeTone, list_pill, type_pill, type_pill_in_line,
};
use crate::format::date;
use crate::list_sort::{Column, ListSort, tree_rows};
use crate::trail::{NAME_MAX, abbreviate, trail};
use crate::zoom_memory;

/// A database's file name.
fn database_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// A folder for the database menu, with the home folder shortened to `~`.
fn display_folder(folder: &Path) -> String {
    let home = directories::UserDirs::new().map(|d| d.home_dir().to_owned());
    match home.as_deref().and_then(|h| folder.strip_prefix(h).ok()) {
        Some(rest) => Path::new("~").join(rest).display().to_string(),
        None => folder.display().to_string(),
    }
}

/// Something to do once a dialog closes.
type Action = Box<dyn FnOnce(&mut App)>;

pub(crate) fn error_text(ui: &Ui, text: &str) -> RichText {
    RichText::new(text).color(palette(ui).error)
}

/// The prototype's theme picker: a monitor, a sun, and a moon in a bordered group, on the
/// header's colours, with the chosen one filled with its accent. Returns the theme clicked, if
/// any.
fn theme_picker(
    ui: &mut Ui,
    current: egui::ThemePreference,
    header: &HeaderColors,
) -> Option<egui::ThemePreference> {
    const CELL: f32 = HEADER_CONTROL - 6.0;
    const GAP: f32 = 2.0;
    let themes = [
        (egui::ThemePreference::System, "System theme"),
        (egui::ThemePreference::Light, "Light theme"),
        (egui::ThemePreference::Dark, "Dark theme"),
    ];
    // A 1px border, 2px of padding, and the cells 2px apart.
    let inset = 1.0 + GAP;
    let size = egui::vec2(2.0 * inset + 3.0 * CELL + 2.0 * GAP, 2.0 * inset + CELL);
    let (group, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let painter = ui.painter();
    painter.rect(
        group,
        egui::CornerRadius::same(9),
        header.control_face,
        egui::Stroke::new(1.0, header.control_border),
        egui::StrokeKind::Inside,
    );
    let mut chosen = None;
    for (i, (theme, label)) in themes.into_iter().enumerate() {
        #[expect(clippy::cast_precision_loss, reason = "three cells")]
        let left = group.left() + inset + i as f32 * (CELL + GAP);
        let cell = egui::Rect::from_min_size(
            egui::pos2(left, group.top() + inset),
            egui::vec2(CELL, CELL),
        );
        let response = ui
            .interact(cell, ui.scope_id().with(("theme", i)), egui::Sense::click())
            .on_hover_text(label)
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let selected = current == theme;
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::RadioButton, true, selected, label)
        });
        let painter = ui.painter();
        let color = if selected {
            painter.rect_filled(cell, egui::CornerRadius::same(7), header.accent);
            header.on_accent
        } else if response.hovered() {
            header.text
        } else {
            header.text_muted
        };
        if response.has_focus() {
            painter.rect_stroke(
                cell.expand(2.0),
                egui::CornerRadius::same(9),
                egui::Stroke::new(2.0, header.accent),
                egui::StrokeKind::Outside,
            );
        }
        theme_icon(painter, cell.center(), theme, color);
        if response.clicked() {
            chosen = Some(theme);
        }
    }
    chosen
}

/// The brightness picker beside the theme picker: a button with a half-filled circle that drops
/// down two sliders, which make the foreground (the accent and text), F, and the backgrounds,
/// B, lighter or darker in the theme showing: as designed in their middle, and at their ends as
/// light, or as dark, as they can go and keep what's on them readable. Focus goes to the first
/// slider that can be used as it opens; Escape, a click elsewhere, or moving focus away closes
/// it. Returns what was changed, if anything.
fn brightness_picker(
    ui: &mut Ui,
    foreground: Brightness,
    background: Brightness,
    header: &HeaderColors,
) -> Option<BrightnessChange> {
    /// The gap between the two sliders.
    const GAP: f32 = 12.0;
    let colors = palette(ui);
    let label = "Brightness";
    // 7px of padding, the icon, 4px, the arrow, and 7px, inside a 1px border; as tall as the
    // theme picker.
    let (rect, toggle) =
        ui.allocate_exact_size(egui::vec2(42.0, HEADER_CONTROL), egui::Sense::click());
    let toggle = toggle
        .on_hover_text(label)
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    toggle.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    let popup_id = egui::Popup::default_response_id(&toggle);
    let was_open = egui::Popup::is_id_open(ui.ctx(), popup_id);

    let painter = ui.painter();
    painter.rect(
        rect,
        egui::CornerRadius::same(9),
        header.control_face,
        egui::Stroke::new(1.0, header.control_border),
        egui::StrokeKind::Inside,
    );
    let ink = if toggle.hovered() {
        header.text
    } else {
        header.text_muted
    };
    // A circle with its right half filled, HEADER_ICON points across, drawn on a 24-unit grid.
    let scale = HEADER_ICON / 24.0;
    let center = egui::pos2(rect.left() + 8.0 + HEADER_ICON / 2.0, rect.center().y);
    let radius = 8.0 * scale;
    painter.circle_stroke(center, radius, egui::Stroke::new(2.0 * scale, ink));
    let half: Vec<egui::Pos2> = (0..=16)
        .map(|i| {
            let angle =
                std::f32::consts::PI * (f32::from(u8::try_from(i).unwrap_or(0)) / 16.0 - 0.5);
            center + egui::vec2(angle.cos(), angle.sin()) * radius
        })
        .collect();
    painter.add(egui::Shape::convex_polygon(half, ink, egui::Stroke::NONE));
    let corner = egui::pos2(rect.right() - 17.0, rect.center().y - 3.0);
    painter.add(egui::Shape::line(
        vec![
            corner + egui::vec2(1.0, 1.0),
            corner + egui::vec2(5.0, 5.0),
            corner + egui::vec2(9.0, 1.0),
        ],
        egui::Stroke::new(1.5, ink),
    ));
    if toggle.has_focus() {
        painter.rect_stroke(
            rect.expand(2.0),
            egui::CornerRadius::same(11),
            egui::Stroke::new(2.0, header.accent),
            egui::StrokeKind::Outside,
        );
    }

    let slider_id = popup_id.with("brightness");
    let background_id = popup_id.with("background-brightness");
    let mut sliders = Vec::new();
    let mut brighter = None;
    let mut backdrop = None;
    let shown = egui::Popup::from_toggle_button_response(&toggle)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .align(egui::RectAlign::BOTTOM_END)
        .gap(6.0)
        .accessible_name(label)
        .frame(
            egui::Frame::new()
                .fill(colors.surface)
                .stroke(egui::Stroke::new(1.0, colors.border))
                .corner_radius(6)
                .inner_margin(egui::Margin::symmetric(12, 10))
                .shadow(ui.visuals().popup_shadow),
        )
        .show(|ui| {
            let (area, _) = ui.allocate_exact_size(
                egui::vec2(2.0 * SLIDER_WIDTH + GAP, SLIDER_COLUMN_HEIGHT),
                egui::Sense::hover(),
            );
            let dark = ui.visuals().dark_mode;
            let column = |i: f32| {
                egui::Rect::from_min_size(
                    area.min + egui::vec2(i * (SLIDER_WIDTH + GAP), 0.0),
                    egui::vec2(SLIDER_WIDTH, area.height()),
                )
            };
            let limits = hiero_editor::theme::mix_limits(dark);
            let accent = BrightnessSlider {
                id: slider_id,
                label: "Foreground brightness",
                short: "F",
                usable: limits.lighter > 0.0 || limits.darker > 0.0,
            };
            let (moved, id) = brightness_slider(ui, &accent, foreground.of(dark), column(0.0));
            brighter = moved.map(|steps| foreground.with(dark, steps));
            sliders.push((id, accent.usable));
            let limits = hiero_editor::theme::background_limits(dark, palette(ui).accent);
            let backgrounds = BrightnessSlider {
                id: background_id,
                label: "Background brightness",
                short: "B",
                usable: limits.lighter > 0.0 || limits.darker > 0.0,
            };
            let (moved, id) = brightness_slider(ui, &backgrounds, background.of(dark), column(1.0));
            backdrop = moved.map(|steps| background.with(dark, steps));
            sliders.push((id, backgrounds.usable));
            // Focus goes to the first slider that can be used as the menu opens.
            if !was_open && let Some((first, _)) = sliders.iter().find(|(_, usable)| *usable) {
                ui.memory_mut(|m| m.request_focus(*first));
            }
        });
    if shown.is_some() {
        // Escape closes the menu, giving focus back to its button, and Tab moving focus out of
        // it closes it too.
        let escaped = ui.input(|i| i.key_pressed(Key::Escape));
        let focus = ui.memory(egui::Memory::focused);
        let left = focus.is_some_and(|f| f != toggle.id && !sliders.iter().any(|(s, _)| *s == f));
        if escaped {
            toggle.request_focus();
        }
        if escaped || left {
            egui::Popup::close_id(ui.ctx(), popup_id);
        }
    }
    brighter
        .map(BrightnessChange::Foreground)
        .or(backdrop.map(BrightnessChange::Background))
}

/// What the brightness picker changed: the foreground's brightness or the backgrounds'.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BrightnessChange {
    Foreground(Brightness),
    Background(Brightness),
}

/// How wide each of the brightness picker's sliders is.
const SLIDER_WIDTH: f32 = 20.0;
/// How tall a slider's column is: its sun, its 6.5rem track, its dot, and its short name.
const SLIDER_COLUMN_HEIGHT: f32 = 14.0 + 4.0 + 104.0 + 4.0 + 14.0 + 14.0;

/// One of the brightness picker's sliders: what it's named, in full and on it, and whether it
/// can be used.
struct BrightnessSlider {
    id: egui::Id,
    label: &'static str,
    short: &'static str,
    usable: bool,
}

/// A brightness in words: "As designed", or such as "2 steps lighter".
fn steps_text(steps: i8) -> String {
    let count = steps.unsigned_abs();
    match steps {
        0 => "As designed".to_owned(),
        _ => format!(
            "{count} {} {}",
            if count == 1 { "step" } else { "steps" },
            if steps > 0 { "lighter" } else { "darker" }
        ),
    }
}

/// One of the brightness picker's sliders, in `column`: lighter at the top, with a sun, and
/// darker at the bottom, with a filled dot, over its short name. It changes the theme showing,
/// from its `steps` there, and can't be used where what it changes can't go lighter or darker.
/// Returns the steps it was moved to, and the slider's id.
fn brightness_slider(
    ui: &mut Ui,
    slider: &BrightnessSlider,
    steps: i8,
    column: egui::Rect,
) -> (Option<i8>, egui::Id) {
    const ICON: f32 = 14.0;
    /// The room under it for its short name.
    const NAME: f32 = 14.0;
    let colors = palette(ui);
    let name_bottom = column.bottom();
    let column = egui::Rect::from_min_size(
        column.min,
        egui::vec2(column.width(), column.height() - NAME),
    );
    let muted = colors.text_muted;
    let painter = ui.painter();
    painter.text(
        egui::pos2(column.center().x, name_bottom),
        egui::Align2::CENTER_BOTTOM,
        slider.short,
        egui::FontId::proportional(11.0),
        muted,
    );
    let sun = egui::pos2(column.center().x, column.top() + ICON / 2.0);
    painter.circle_stroke(sun, 3.0, egui::Stroke::new(1.3, muted));
    for i in 0..8 {
        let angle = std::f32::consts::FRAC_PI_4 * f32::from(u8::try_from(i).unwrap_or(0));
        let along = egui::vec2(angle.cos(), angle.sin());
        painter.line_segment(
            [sun + along * 5.0, sun + along * 6.8],
            egui::Stroke::new(1.3, muted),
        );
    }
    painter.circle_filled(
        egui::pos2(column.center().x, column.bottom() - ICON / 2.0),
        3.5,
        muted,
    );
    let (id, label, usable) = (slider.id, slider.label, slider.usable);
    let mut now = steps;
    let track = egui::Rect::from_min_max(
        egui::pos2(column.left(), column.top() + ICON + 4.0),
        egui::pos2(column.right(), column.bottom() - ICON - 4.0),
    );
    let text = steps_text(steps);
    let response = ui
        .scope_builder(egui::UiBuilder::new().max_rect(track).id_salt(id), |ui| {
            ui.spacing_mut().slider_width = track.height();
            ui.add_enabled(
                usable,
                egui::Slider::new(&mut now, -BRIGHTNESS_STEPS..=BRIGHTNESS_STEPS)
                    .vertical()
                    .show_value(false)
                    .step_by(1.0),
            )
        })
        .inner;
    let response = response.on_hover_text(format!("{label}: {text}"));
    response.widget_info(|| {
        egui::WidgetInfo::slider(usable, f64::from(now), format!("{label}: {text}"))
    });
    let moved = (response.changed() && now != steps).then_some(now);
    (moved, response.id)
}

/// Paints a theme's 18px icon, drawn on the prototype's 24-unit grid with 2-unit lines.
fn theme_icon(
    painter: &egui::Painter,
    center: egui::Pos2,
    theme: egui::ThemePreference,
    color: Color32,
) {
    let scale = HEADER_ICON / 24.0;
    let at = |x: f32, y: f32| center + egui::vec2(x - 12.0, y - 12.0) * scale;
    let stroke = egui::Stroke::new(2.0 * scale, color);
    let line = |from: (f32, f32), to: (f32, f32)| {
        painter.line_segment([at(from.0, from.1), at(to.0, to.1)], stroke);
    };
    match theme {
        egui::ThemePreference::System => {
            painter.rect_stroke(
                egui::Rect::from_min_max(at(3.0, 4.0), at(21.0, 16.0)),
                egui::CornerRadius::same(1),
                stroke,
                egui::StrokeKind::Middle,
            );
            line((8.0, 20.0), (16.0, 20.0));
            line((12.0, 16.0), (12.0, 20.0));
        }
        egui::ThemePreference::Light => {
            painter.circle_stroke(center, 4.0 * scale, stroke);
            for (from, to) in [
                ((12.0, 2.0), (12.0, 4.0)),
                ((12.0, 20.0), (12.0, 22.0)),
                ((4.9, 4.9), (6.3, 6.3)),
                ((17.7, 17.7), (19.1, 19.1)),
                ((2.0, 12.0), (4.0, 12.0)),
                ((20.0, 12.0), (22.0, 12.0)),
                ((4.9, 19.1), (6.3, 17.7)),
                ((17.7, 6.3), (19.1, 4.9)),
            ] {
                line(from, to);
            }
        }
        egui::ThemePreference::Dark => {
            // Two arcs and round tips, as the icon's round joins: a closed outline's joins
            // would spike off the sharp tips.
            let arcs = crescent(center, scale);
            for arc in &arcs {
                painter.add(egui::Shape::line(arc.clone(), stroke));
            }
            for tip in [arcs[0][0], arcs[1][0]] {
                painter.circle_filled(tip, stroke.width / 2.0, color);
            }
        }
    }
}

/// The moon's outline, on a 24-point icon drawn `scale` times as large around `center`: the
/// crescent's two arcs, each from one tip to the other, from `M20 14.5A8 8 0 1 1 9.5 4a6.5 6.5 0 0 0 10.5 10.5z`, the outer one
/// around (12.64, 11.36), and the inner one, a half circle whose radius SVG stretches to reach
/// its ends, around (14.75, 9.25).
fn crescent(center: egui::Pos2, scale: f32) -> [Vec<egui::Pos2>; 2] {
    let arc = |cx: f32, cy: f32, r: f32, start: f32, sweep: f32| {
        (0..=16).map(move |i| {
            #[expect(clippy::cast_precision_loss, reason = "small counts")]
            let angle = start + sweep * i as f32 / 16.0;
            (cx + r * angle.cos(), cy + r * angle.sin())
        })
    };
    let place = |(x, y): (f32, f32)| center + egui::vec2(x - 12.0, y - 12.0) * scale;
    [
        arc(12.6435, 11.3565, 8.0, 0.4038, 3.9048)
            .map(place)
            .collect(),
        arc(14.75, 9.25, 7.4246, -2.3562, -std::f32::consts::PI)
            .map(place)
            .collect(),
    ]
}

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
fn view_controls(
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

/// The version and build date, at 12pt and muted, as a button: in the accent and underlined
/// while hovered.
fn version_button(ui: &mut Ui) -> egui::Response {
    let text = crate::format::version_and_build();
    // As the prototype's 0.75rem.
    let font = egui::FontId::proportional(12.0);
    let galley = ui
        .painter()
        .layout_no_wrap(text.clone(), font, Color32::PLACEHOLDER);
    let size = galley.size() + egui::vec2(8.0, 8.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Button,
            true,
            format!("{text}. About Arch Hiero"),
        )
    });
    let colors = palette(ui);
    let color = if response.hovered() {
        colors.accent
    } else {
        ui.visuals().weak_text_color()
    };
    let at = rect.center() - galley.size() / 2.0;
    let bottom = at.y + galley.size().y;
    let width = galley.size().x;
    ui.painter().galley(at, galley, color);
    if response.hovered() {
        ui.painter().hline(
            at.x..=at.x + width,
            bottom - 1.0,
            egui::Stroke::new(1.0, color),
        );
    }
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect,
            4,
            egui::Stroke::new(2.0, colors.accent),
            egui::StrokeKind::Inside,
        );
    }
    response.on_hover_text("About Arch Hiero and its data")
}

/// What's chosen in the About dialog.
enum AboutChoice {
    Stay,
    Close,
    Clear,
}

/// The About dialog: the version and build date, the settings in use, and what's kept on this
/// computer, the files listed with Show Details; then Clear All Data, which asks to be sure,
/// and Close.
fn about_dialog(
    ui: &mut Ui,
    app: &App,
    details: &mut bool,
    confirming: &mut bool,
    elapsed: f64,
) -> AboutChoice {
    use crate::about;
    let mut choice = AboutChoice::Stay;
    let rows = |ui: &mut Ui, id: &str, rows: &[(&str, String)]| {
        // The names in one column through the dialog, so the values line up.
        egui::Grid::new(id)
            .num_columns(2)
            .min_col_width(170.0)
            .spacing([16.0, 6.0])
            .show(ui, |ui| {
                for (name, value) in rows {
                    ui.label(RichText::new(*name).weak());
                    ui.label(value);
                    ui.end_row();
                }
            });
    };
    let heading = |ui: &mut Ui, text: &str| {
        ui.add_space(12.0);
        ui.label(RichText::new(text).font(fonts::bold(15.0)));
        ui.add_space(4.0);
    };
    // The logo, as the app's icon, beside the title, the version, and when it was built, over
    // a rule.
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 20.0;
        about_logo(ui, about::shade_angle(elapsed), about::shadow_x(elapsed));
        ui.vertical(|ui| {
            // Bold, at the headings' size.
            let size = egui::TextStyle::Heading.resolve(ui.style()).size;
            ui.label(RichText::new("About Arch Hiero").font(fonts::bold(size)));
            ui.add_space(6.0);
            egui::Grid::new("about-version")
                .num_columns(2)
                .spacing([16.0, 6.0])
                .show(ui, |ui| {
                    for (name, value) in [
                        ("Version", env!("CARGO_PKG_VERSION").to_owned()),
                        ("Built", date(env!("ARCH_HIERO_BUILT"))),
                    ] {
                        ui.label(RichText::new(name).weak());
                        ui.label(value);
                        ui.end_row();
                    }
                });
        });
    });
    // The light keeps turning until it's done.
    if elapsed < 2.5 {
        ui.ctx().request_repaint();
    }
    ui.add_space(16.0);
    let rule = palette(ui).border;
    let width = ui.available_width();
    let (line, _) = ui.allocate_exact_size(egui::vec2(width, 1.0), egui::Sense::hover());
    ui.painter().hline(
        line.x_range(),
        line.center().y,
        egui::Stroke::new(1.0, rule),
    );
    ui.add_space(4.0);
    heading(ui, "Settings");
    let settings = about::Settings {
        theme: app.theme,
        accent_brightness: app.accent_brightness,
        background_brightness: app.background_brightness,
        grid: grid_mode(ui.ctx()),
        panels: panels(ui.ctx()),
        new_type: app.new_type,
    };
    rows(ui, "about-settings", &settings.rows());
    heading(ui, "Storage");
    let files = about::stored(
        &app.databases.path,
        app.list.len(),
        zoom_memory::count(ui.ctx()),
    );
    rows(
        ui,
        "about-storage",
        &[
            ("Diagrams", app.list.len().to_string()),
            ("Storage used", about::summary(&files)),
        ],
    );
    ui.add_space(6.0);
    let toggle = if *details {
        "Hide Details"
    } else {
        "Show Details"
    };
    if ui.link(toggle).clicked() {
        *details = !*details;
    }
    if *details {
        ui.add_space(4.0);
        egui::Grid::new("about-files")
            .num_columns(3)
            .spacing([16.0, 6.0])
            .striped(true)
            .show(ui, |ui| {
                for heading in ["File", "Stored", "Size"] {
                    ui.label(RichText::new(heading).weak());
                }
                ui.end_row();
                for file in &files {
                    ui.label(RichText::new(&file.name).monospace())
                        .on_hover_text(file.path.display().to_string());
                    ui.label(&file.holds);
                    ui.label(about::format_bytes(file.bytes));
                    ui.end_row();
                }
            });
    }
    ui.add_space(12.0);
    if *confirming {
        ui.label(error_text(
            ui,
            "This will delete every diagram in this database, with its history, and reset all \
             settings for Arch Hiero. This can’t be undone.",
        ));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if page_button(ui, "Cancel", false).clicked() {
                *confirming = false;
            }
            if danger_button(ui, "Clear All Data").clicked() {
                choice = AboutChoice::Clear;
            }
        });
    } else {
        ui.horizontal(|ui| {
            if danger_button(ui, "Clear All Data").clicked() {
                *confirming = true;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if page_button(ui, "Close", true).clicked() {
                    choice = AboutChoice::Close;
                }
            });
        });
    }
    choice
}

/// The logo as the app's icon, 96 points square: white lettering on a black tile, lit from
/// `angle` degrees, as a CSS gradient's, with a sheen over it, a light edge on top, a dark one
/// below, and shadows under it, falling `shadow_x` points to the right, opposite the light.
fn about_logo(ui: &mut Ui, angle: f64, shadow_x: f64) {
    const SIZE: f32 = 96.0;
    const RADIUS: f32 = 22.0;
    const STEPS: u32 = 32;
    let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(SIZE), egui::Sense::hover());
    let painter = ui.painter();
    #[expect(clippy::cast_possible_truncation, reason = "a few points")]
    let shadow_x = shadow_x as f32;
    // The shadows: a wide one and a close one, as the prototype's x 10px 20px and
    // 0.35x 3px 5px. The rect moves rather than the offset, which is whole points only, so
    // they glide.
    for (x, y, blur, alpha) in [(1.0, 10.0, 20, 128), (0.35, 3.0, 5, 97)] {
        painter.add(
            egui::Shadow {
                offset: [0, 0],
                blur,
                spread: 0,
                color: Color32::from_black_alpha(alpha),
            }
            .as_shape(rect.translate(egui::vec2(shadow_x * x, y)), RADIUS),
        );
    }
    // The tile, a mesh fine enough to carry the gradient's stops, its corners pulled in to
    // their curves.
    let stops = [
        (0.0, Color32::from_rgb(0x35, 0x3c, 0x46)),
        (0.46, Color32::from_rgb(0x14, 0x17, 0x1c)),
        (1.0, Color32::from_rgb(0x04, 0x05, 0x07)),
    ];
    let shade = |t: f32| {
        let i = usize::from(t > stops[1].0);
        let (a, b) = (stops[i], stops[i + 1]);
        let u = ((t - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
        let base = a.1.lerp_to_gamma(b.1, u);
        // The sheen: white at 16%, gone halfway along.
        let sheen = (0.16 * (1.0 - t / 0.52)).max(0.0);
        base.lerp_to_gamma(Color32::WHITE, sheen)
    };
    let inside = |p: egui::Pos2| {
        let local = p - rect.min;
        let cx = local.x.clamp(RADIUS, SIZE - RADIUS);
        let cy = local.y.clamp(RADIUS, SIZE - RADIUS);
        let from = egui::vec2(local.x - cx, local.y - cy);
        if from.length() > RADIUS {
            rect.min + egui::vec2(cx, cy) + from.normalized() * RADIUS
        } else {
            p
        }
    };
    let mut mesh = egui::Mesh::default();
    #[expect(clippy::cast_precision_loss, reason = "a few steps")]
    for row in 0..=STEPS {
        for column in 0..=STEPS {
            let at = rect.min + egui::vec2(column as f32, row as f32) * (SIZE / STEPS as f32);
            let at = inside(at);
            let local = at - rect.min;
            #[expect(clippy::cast_possible_truncation, reason = "a fraction")]
            let t = crate::about::gradient_at(
                angle,
                f64::from(SIZE),
                f64::from(SIZE),
                f64::from(local.x),
                f64::from(local.y),
            ) as f32;
            mesh.colored_vertex(at, shade(t));
        }
    }
    for row in 0..STEPS {
        for column in 0..STEPS {
            let i = row * (STEPS + 1) + column;
            mesh.add_triangle(i, i + 1, i + STEPS + 1);
            mesh.add_triangle(i + 1, i + STEPS + 2, i + STEPS + 1);
        }
    }
    painter.add(mesh);
    // A dark edge below, and a light one on top, then the tile's edge, which smooths its
    // curves.
    let edge = rect.shrink(0.5);
    painter.rect_stroke(
        edge.translate(egui::vec2(shadow_x * 0.25, -1.5))
            .intersect(rect),
        RADIUS,
        egui::Stroke::new(2.0, Color32::from_black_alpha(140)),
        egui::StrokeKind::Inside,
    );
    painter.rect_stroke(
        edge.translate(egui::vec2(shadow_x * -0.15, 1.0))
            .intersect(rect),
        RADIUS,
        egui::Stroke::new(1.0, Color32::from_white_alpha(66)),
        egui::StrokeKind::Inside,
    );
    painter.rect_stroke(
        rect,
        RADIUS,
        egui::Stroke::new(1.0, Color32::from_white_alpha(41)),
        egui::StrokeKind::Inside,
    );
    // The lettering, with a shadow under it, away from the light.
    let logo = egui::Rect::from_center_size(rect.center(), egui::vec2(78.0, 51.0));
    let texture = logo_texture(ui.ctx());
    let image = egui::Image::new(&texture);
    image
        .clone()
        .tint(Color32::from_black_alpha(160))
        .paint_at(ui, logo.translate(egui::vec2(shadow_x * 0.35, 2.0)));
    image.tint(Color32::WHITE).paint_at(ui, logo);
}

/// The ArchHiero lettering, decoded once and kept in egui's memory.
fn logo_texture(ctx: &egui::Context) -> egui::TextureHandle {
    let id = egui::Id::unique("hiero-app.logo");
    if let Some(texture) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return texture;
    }
    let image = image::load_from_memory(include_bytes!("../assets/logo.png"))
        .expect("the bundled logo is a valid PNG")
        .to_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    let texture = ctx.load_texture(
        "arch-hiero-logo",
        egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw()),
        egui::TextureOptions::LINEAR,
    );
    ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
    texture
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

/// The margin egui's central panel keeps around a page.
const PAGE_MARGIN: f32 = 8.0;

/// Shows `add` indented to line up with the logo's lettering, so nothing on a page starts left
/// of it.
pub fn under_logo<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .inner_margin(egui::Margin {
            left: CONTENT_INSET,
            ..Default::default()
        })
        .show(ui, add)
        .inner
}

/// A table's header row, in bold. The caller ends the row.
fn column_headers(ui: &mut Ui, headers: &[&str]) {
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
fn sort_header(ui: &mut Ui, header: &str, sort: Option<ListSort>) -> egui::Response {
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

/// How much larger the diagram list's text is than the body's, in points: a little, as the
/// prototype's list is 0.875 of its page's text.
const LIST_TEXT_GROWTH: f32 = 0.5;

/// The diagram list's gap between rows, and under its headings, tighter than other tables', as
/// the prototype's 0.375rem and 0.4375rem cell padding.
const LIST_ROW_GAP: f32 = 12.0;
const LIST_HEADING_GAP: f32 = 14.0;

/// How far the list's buttons are raised from the middle of their row, to look level with its
/// text.
const LIST_BUTTON_RAISE: f32 = 1.0;

/// The room between a page's table, such as the diagram list, and the scroll bar on its right.
const TABLE_SCROLL_GAP: f32 = 16.0;

/// The header is one row, centred in it: the logo, a divider, the page's title over its
/// description, and the controls on the right. How tall the header is, its rule aside, and how
/// tall the row is.
const HEADER_HEIGHT: f32 = 52.0;
const HEADER_ROW: f32 = 34.0;
/// The room above and below the row.
#[expect(clippy::cast_possible_truncation, reason = "a few points")]
const HEADER_MARGIN: i8 = ((HEADER_HEIGHT - HEADER_ROW) / 2.0) as i8;

/// How big the logo is drawn: 0.86 of its image's 53 × 35.
const LOGO_SIZE: egui::Vec2 = egui::vec2(46.0, 30.0);
/// The gap either side of the divider after the logo, and how tall the divider is.
const DIVIDER_GAP: f32 = 14.0;
const DIVIDER_HEIGHT: f32 = 28.0;

/// The size of the page's title, and of its description under it.
const TITLE_SIZE: f32 = 15.0;
const DESCRIPTION_SIZE: f32 = 12.0;
/// How far a title with no description under it is lowered, to the row's middle.
const TITLE_ALONE_DROP: f32 = 7.0;
/// How far a title with a description under it is raised, and the gap left between them, so the
/// status beside the title clears the description.
const TITLE_RAISE: f32 = 3.0;
const DESCRIPTION_GAP: f32 = 3.0;

/// How tall the theme and brightness pickers on the right are, and how big their icons are.
const HEADER_CONTROL: f32 = 28.0;
const HEADER_ICON: f32 = 15.0;

/// On macOS, where the logo starts: past the window's close, minimise, and zoom buttons, which
/// the system centres down the header (see `window_buttons`), their right edge 77 points in,
/// with room after them. Full screen, they're hidden, and the logo starts where the pages'
/// content does.
#[cfg(target_os = "macos")]
const WINDOW_BUTTONS_ROOM: f32 = 94.0;

/// The header's empty parts as the window's title bar: dragging them moves the window, and
/// double-clicking them zooms it, as macOS's own title bar does.
#[cfg(target_os = "macos")]
fn title_bar(ui: &Ui) {
    // The whole header, its margins too.
    let rect = ui.max_rect();
    let margin = f32::from(HEADER_MARGIN);
    let rect = egui::Rect::from_min_max(
        rect.min - egui::vec2(8.0, margin),
        rect.max + egui::vec2(8.0, margin),
    );
    let bar = ui.interact(
        rect,
        ui.scope_id().with("title-bar"),
        egui::Sense::click_and_drag(),
    );
    if bar.double_clicked() {
        let zoomed = ui.input(|i| i.viewport().maximized.unwrap_or(false));
        ui.ctx()
            .send_viewport_cmd(egui::ViewportCommand::Maximized(!zoomed));
    } else if bar.drag_started() {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
}

/// How far the diagram list's text is inset from its frame's left side.
const LIST_INSET: f32 = 12.0;

/// The room between the diagram list's frame and the version under it, as the prototype's
/// 0.25rem.
const LIST_FRAME_GAP: f32 = 4.0;

/// The least the diagram list's frame is high, as the prototype's 12rem.
const LIST_FRAME_MIN_HEIGHT: f32 = 192.0;

/// A diagram's button in the list, such as Edit: smaller than the page's buttons, such as Add
/// Diagram, so each row stays close to the height of its text, as the prototype's 0.75rem text
/// in 0.1875rem by 0.5rem padding.
fn list_button(ui: &mut Ui, text: &str) -> egui::Response {
    accent_button(ui, text, false, egui::vec2(8.0, 3.0), 12.0)
}

/// The vertical gap between a table's rows, with a rule drawn across its middle.
const ROW_GAP: f32 = 20.0;

/// The width of the button that shows or hides a diagram's sub diagrams.
pub(crate) const TREE_TOGGLE: f32 = 16.0;
/// How far each level of sub diagrams is indented.
pub(crate) const TREE_INDENT: f32 = 20.0;

/// A boxed + that shows a diagram's sub diagrams, or a boxed − that hides them.
fn expand_toggle(ui: &mut Ui, expanded: bool, name: &str) -> egui::Response {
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
struct GridLook {
    /// Its rows shaded.
    shaded: bool,
    /// It has no headings row of its own, its headings drawn over it, so its first row is shaded
    /// and gets no rule above it.
    headless: bool,
    /// How far across its shading and rules reach, if not just the grid's width.
    across: Option<egui::Rangef>,
    /// The gap between its rows, if not [`ROW_GAP`].
    row_gap: Option<f32>,
}

/// A [`ruled_grid`] whose rows under its first, the headings, are shaded when `shaded`, as the
/// prototype's diagram list, and the History page's too: from top to bottom, the odd ones from a little toward the surface
/// to the page, and the even ones from a little toward the rules' colour to less so.
fn ruled_grid_with(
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

/// A status's colours, as the type pills': green for a release, yellow for a draft.
const fn status_tone(status: Status) -> TypeTone {
    if status.saved {
        TypeTone::Green
    } else {
        TypeTone::Yellow
    }
}

impl App {
    /// The page's title for the top bar, with a description under it: the diagram's name and
    /// description in the editor, the diagram's history, and Diagrams on the list. Other pages
    /// have their own heading.
    fn page_heading(&self) -> Option<(String, Option<String>)> {
        match &self.page {
            Page::List => Some(("Diagrams".to_owned(), None)),
            Page::Editor(id) => Some(
                self.open
                    .as_ref()
                    .filter(|o| o.record.meta.id == *id)
                    .map_or_else(
                        || ("Diagram".to_owned(), None),
                        |o| {
                            let meta = &o.record.meta;
                            (meta.name.clone(), meta.description.clone())
                        },
                    ),
            ),
            Page::History(id) => Some((format!("History of {}", self.diagram_name(id)), None)),
            Page::Details(id) => Some((format!("Settings of {}", self.diagram_name(id)), None)),
            Page::New => None,
        }
    }

    /// The type of the diagram a page is about, such as "Conceptual diagram", shown in the
    /// header beside the theme picker: on the diagram's page and its Settings.
    fn page_type_label(&self) -> Option<(String, TypeTone)> {
        let (Page::Editor(id) | Page::Details(id)) = &self.page else {
            return None;
        };
        self.open
            .as_ref()
            .filter(|o| o.record.meta.id == *id)
            .map(|o| {
                (
                    format!("{} diagram", o.record.type_label()),
                    TypeTone::of(o.record.meta.diagram_type),
                )
            })
    }

    /// A diagram's name, from the list or the open diagram.
    fn diagram_name(&self, id: &DiagramId) -> String {
        self.list
            .iter()
            .find(|s| s.meta.id == *id)
            .map(|s| s.meta.name.clone())
            .or_else(|| self.open.as_ref().map(|o| o.record.meta.name.clone()))
            .unwrap_or_default()
    }

    /// Goes straight to the list of diagrams, leaving every page before it behind.
    fn go_to_list(&mut self) {
        if !matches!(self.page, Page::List) {
            self.flush_save();
            self.back.clear();
            self.page = Page::List;
            self.refresh_list();
        }
    }

    /// The header across the top: navy in both themes, with an orange rule under it, as the
    /// prototype's brand header. Its logo and text are light, and its links take the accent's
    /// dark-theme shade, which reads on it.
    pub fn top_bar(&mut self, ui: &mut Ui) {
        let dark = ui.visuals().dark_mode;
        let header = HeaderColors::new(dark, hiero_editor::theme::accent_shades(ui.ctx()).1);
        // The page's own look, for the pickers' menus, and the header's: the dark theme's,
        // with its text colours.
        let page_visuals = ui.visuals().clone();
        let mut header_visuals = ui.ctx().style_of(egui::Theme::Dark).visuals.clone();
        header_visuals.panel_fill = header.background;
        header_visuals.widgets.noninteractive.fg_stroke.color = header.text;
        header_visuals.widgets.inactive.fg_stroke.color = header.text;
        header_visuals.widgets.active.fg_stroke.color = header.text;
        header_visuals.weak_text_color = Some(header.text_muted);
        header_visuals.hyperlink_color = header.accent;
        // The row centred in the header, and the rule's width more below; the sides as egui has
        // them, which the logo's inset allows for.
        #[expect(clippy::cast_possible_truncation, reason = "a few points")]
        let frame = egui::Frame::side_top_panel(ui.style())
            .fill(header.background)
            .stroke(egui::Stroke::NONE)
            .inner_margin(egui::Margin {
                left: 8,
                right: 8,
                top: HEADER_MARGIN,
                bottom: HEADER_MARGIN + HEADER_RULE_WIDTH as i8,
            });
        let shown = egui::Panel::top("top-bar")
            .frame(frame)
            .show_separator_line(false)
            .show(ui, |ui| {
                *ui.visuals_mut() = header_visuals;
                // The window's title bar is the header's, on macOS: dragging its empty parts
                // moves the window, and double-clicking them zooms it. Under everything in it,
                // which takes clicks first.
                #[cfg(target_os = "macos")]
                title_bar(ui);
                // The faint grid behind what's in it, once that's laid out.
                let grid = ui.painter().add(egui::Shape::Noop);
                ui.horizontal(|ui| {
                    ui.set_min_height(HEADER_ROW);
                    // White on transparent, light on the navy in either theme.
                    let tint = Color32::WHITE;
                    // Moved in so its lettering, about 1 point into the image, lines up with the
                    // pages' content, CONTENT_INSET in from the edge; on macOS, past the window's
                    // buttons, unless they're hidden in full screen.
                    let inset = f32::from(CONTENT_INSET) - 1.0;
                    #[cfg(target_os = "macos")]
                    let inset = if ui.input(|i| i.viewport().fullscreen.unwrap_or(false)) {
                        inset
                    } else {
                        WINDOW_BUTTONS_ROOM - 8.0
                    };
                    ui.add_space(inset);
                    let (place, logo) = ui.allocate_exact_size(LOGO_SIZE, egui::Sense::click());
                    egui::Image::new(&logo_texture(ui.ctx()))
                        .tint(tint)
                        .paint_at(ui, place);
                    let logo = logo.on_hover_cursor(egui::CursorIcon::PointingHand);
                    logo.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::Role::Link,
                            true,
                            "ArchHiero, go to diagrams",
                        )
                    });
                    if logo.clicked() {
                        self.go_to_list();
                    }
                    if let Some((title, description)) = self.page_heading() {
                        // In the editor and the history, the diagram's version tag goes
                        // next to its name.
                        let status = match &self.page {
                            Page::Editor(id) | Page::History(id) => self.status_of(id),
                            _ => None,
                        };
                        // A divider between the logo and the title.
                        ui.add_space(DIVIDER_GAP - ui.spacing().item_spacing.x);
                        let (line, _) = ui.allocate_exact_size(
                            egui::vec2(1.0, DIVIDER_HEIGHT),
                            egui::Sense::hover(),
                        );
                        ui.painter().rect_filled(line, 0.0, header.control_border);
                        ui.add_space(DIVIDER_GAP - ui.spacing().item_spacing.x);
                        // The title on one line with the description under it, each cut short when
                        // there isn't room. The description's full text shows on hover.
                        let room = (ui.available_width() - 260.0).max(120.0);
                        // In the editor, the diagrams the open one was reached through come
                        // before its name, from the list on: "Diagrams / Sales / Payments".
                        let path: Vec<(Option<usize>, String)> = match &self.page {
                            Page::Editor(id) => std::iter::once((None, "Diagrams".to_owned()))
                                .chain(trail(&self.back, id).into_iter().map(|(at, id)| {
                                    let name =
                                        self.list.iter().find(|s| s.meta.id == id).map_or_else(
                                            || "Diagram".to_owned(),
                                            |s| s.meta.name.clone(),
                                        );
                                    (Some(at), name)
                                }))
                                .collect(),
                            _ => Vec::new(),
                        };
                        // After the name, what of the diagram is being edited, such as a C4
                        // model's view.
                        let section = match &self.page {
                            Page::Editor(_) => {
                                self.open.as_ref().and_then(|o| o.editor.section_title())
                            }
                            _ => None,
                        };
                        let mut jump: Option<Option<usize>> = None;
                        ui.allocate_ui(egui::vec2(room, HEADER_ROW), |ui| {
                            ui.vertical(|ui| {
                                // No gap between the lines, so both fit in the row.
                                ui.spacing_mut().item_spacing.y = 0.0;
                                // A title alone is centred in the row; one with a description
                                // fills it, the description under the title.
                                let description = description.filter(|d| !d.is_empty());
                                ui.add_space(if description.is_none() {
                                    TITLE_ALONE_DROP
                                } else {
                                    -TITLE_RAISE
                                });
                                let title = RichText::new(title)
                                    .font(fonts::bold(TITLE_SIZE))
                                    .color(ui.visuals().strong_text_color());
                                ui.horizontal(|ui| {
                                    // Leave room for the badge, about 90 points wide.
                                    let badge_room = if status.is_some() { 90.0 } else { 0.0 };
                                    ui.scope(|ui| {
                                        ui.set_max_width(ui.available_width() - badge_room);
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        for (at, name) in &path {
                                            let short = abbreviate(name, NAME_MAX);
                                            let link = ui.add(egui::Link::new(
                                                RichText::new(&short).font(fonts::bold(TITLE_SIZE)),
                                            ));
                                            let link = if short == *name {
                                                link
                                            } else {
                                                link.on_hover_text(name)
                                            };
                                            if link.clicked() {
                                                jump = Some(*at);
                                            }
                                            ui.label(RichText::new("/").size(TITLE_SIZE).weak());
                                        }
                                        ui.add(egui::Label::new(title).truncate());
                                        if let Some(section) = &section {
                                            ui.label(RichText::new("/").size(TITLE_SIZE).weak());
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(section)
                                                        .font(fonts::bold(TITLE_SIZE))
                                                        .color(ui.visuals().strong_text_color()),
                                                )
                                                .truncate(),
                                            );
                                        }
                                    });
                                    if let Some(status) = status {
                                        // Drawn as the type on the right of the header is, but
                                        // no taller than the title, so the header keeps its
                                        // height.
                                        let line = ui.min_rect().height();
                                        type_pill_in_line(
                                            ui,
                                            &status.label(),
                                            status_tone(status)
                                                .on_header(dark, self.accent_brightness.of(dark)),
                                            egui::vec2(9.0, 2.0),
                                            hiero_core::text::Weight::Bold,
                                            line,
                                        );
                                    }
                                });
                                if let Some(description) = description {
                                    ui.add_space(DESCRIPTION_GAP);
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&description)
                                                .size(DESCRIPTION_SIZE)
                                                .weak(),
                                        )
                                        .truncate(),
                                    )
                                    .on_hover_text(description);
                                }
                            });
                        });
                        match jump {
                            Some(Some(at)) => self.go_back_to(at),
                            Some(None) => self.go_to_list(),
                            None => {}
                        }
                    }
                    // The theme picker, then the brightness picker, at the end of the bar, in
                    // the header's colours, their menus in the page's; centred on the logo, in
                    // the row's middle.
                    let row = ui.available_rect_before_wrap();
                    let builder = egui::UiBuilder::new()
                        .max_rect(egui::Rect::from_x_y_ranges(row.x_range(), place.y_range()))
                        .layout(Layout::right_to_left(Align::Center));
                    ui.scope_builder(builder, |ui| {
                        let header_visuals = std::mem::replace(ui.visuals_mut(), page_visuals);
                        match brightness_picker(
                            ui,
                            self.accent_brightness,
                            self.background_brightness,
                            &header,
                        ) {
                            Some(BrightnessChange::Foreground(brightness)) => {
                                self.accent_brightness = brightness;
                                set_accent_brightness(ui.ctx(), brightness);
                            }
                            Some(BrightnessChange::Background(brightness)) => {
                                self.background_brightness = brightness;
                                set_background_brightness(ui.ctx(), brightness);
                            }
                            None => {}
                        }
                        if let Some(theme) = theme_picker(ui, self.theme, &header) {
                            self.theme = theme;
                            ui.ctx().set_theme(theme);
                        }
                        *ui.visuals_mut() = header_visuals;
                        // The diagram's type, beside the theme picker, in its colour.
                        if let Some((label, tone)) = self.page_type_label() {
                            ui.add_space(8.0);
                            type_pill(
                                ui,
                                &label,
                                tone.on_header(dark, self.accent_brightness.of(dark)),
                                egui::vec2(9.0, 3.0),
                                hiero_core::text::Weight::Bold,
                            );
                        }
                    });
                });
                grid
            });
        let rect = shown.response.rect;
        let painter = ui
            .ctx()
            .layer_painter(shown.response.layer_id)
            .with_clip_rect(rect);
        // The grid in burnt orange, brighter or darker with the foreground's brightness.
        let foregrounds = hiero_editor::theme::foregrounds(ui.ctx());
        let foreground = if dark { foregrounds.1 } else { foregrounds.0 };
        let line = crate::brand::grid::line_color(dark, &foreground);
        let dot = crate::brand::grid::dot_color(dark, line);
        painter.set(
            shown.inner,
            egui::Shape::Vec(crate::brand::grid::shapes(rect, line, dot)),
        );
        // The orange rule along its bottom.
        painter.rect_filled(
            egui::Rect::from_min_max(
                egui::pos2(rect.left(), rect.bottom() - HEADER_RULE_WIDTH),
                rect.max,
            ),
            0.0,
            crate::brand::header_rule(dark),
        );
    }

    // The list of diagrams

    /// The app's version and build date, small in the home page's bottom-right corner, which
    /// opens the About dialog. Shown before the page's central panel, so the list stops above
    /// it.
    pub fn version_bar(&mut self, ui: &mut Ui) {
        let fill = ui.visuals().panel_fill;
        egui::Panel::bottom("version")
            .resizable(false)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(fill)
                    .inner_margin(egui::Margin::symmetric(12, 6)),
            )
            .show(ui, |ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if version_button(ui).clicked() {
                        self.dialog = Some(Dialog::About {
                            details: false,
                            confirming: false,
                            opened: None,
                        });
                    }
                });
            });
    }

    pub fn list_page(&mut self, ui: &mut Ui) {
        // The top bar shows the title, Diagrams.
        ui.horizontal(|ui| {
            if page_button(ui, "Add Diagram", true).clicked() {
                self.form = DetailsForm {
                    diagram_type: Some(self.new_type),
                    focus_name: true,
                    ..DetailsForm::default()
                };
                self.go(Page::New);
            }
            if page_button(ui, "Import Diagram", false).clicked() {
                self.import();
            }
            // Only while there are none, so the samples aren't added twice.
            if self.list.is_empty() && page_button(ui, "Load Samples", false).clicked() {
                self.load_samples();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.database_menu(ui);
            });
        });
        ui.add_space(8.0);
        if self.list.is_empty() {
            ui.label("No diagrams have been added yet.");
            return;
        }
        let mut rows = self.list.clone();
        if let Some(sort) = self.list_sort {
            sort.sort(&mut rows);
        }
        // Framed as a diagram's canvas is, filling the window down to just above the version,
        // its headings staying put while its rows scroll under them.
        let height = (ui.available_height() - LIST_FRAME_GAP).max(LIST_FRAME_MIN_HEIGHT);
        let columns_id = ui.scope_id().with("diagram-columns");
        let columns: Option<[f32; 5]> = ui.data(|d| d.get_temp(columns_id));
        let mut placed = [0.0_f32; 5];
        egui::Frame::new()
            .stroke(egui::Stroke::new(1.0, palette(ui).border))
            .corner_radius(6.0)
            .fill(ui.visuals().panel_fill)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_height(height - 2.0);
                // The list's text a little larger than the body's, so it reads at a glance.
                for style in [egui::TextStyle::Body, egui::TextStyle::Small] {
                    if let Some(font) = ui.style_mut().text_styles.get_mut(&style) {
                        font.size += LIST_TEXT_GROWTH;
                    }
                }
                let size = egui::TextStyle::Body.resolve(ui.style()).size;
                // Each column at least as wide as its heading, with room for the sort arrow.
                let headings: [f32; 4] = Column::ALL.map(|(_, header)| {
                    ui.painter()
                        .layout_no_wrap(format!("{header} ↓"), fonts::bold(size), Color32::WHITE)
                        .size()
                        .x
                });
                // The headings, where the columns under them were last drawn.
                let inner = ui.max_rect();
                let left = inner.left() + LIST_INSET;
                let heading_height = size + LIST_HEADING_GAP;
                let (bar, _) = ui.allocate_exact_size(
                    egui::vec2(inner.width(), heading_height),
                    egui::Sense::hover(),
                );
                let at = columns.unwrap_or([0.0, 320.0, 560.0, 740.0, 900.0]);
                for (i, (column, header)) in Column::ALL.into_iter().enumerate() {
                    let cell = egui::Rect::from_min_max(
                        egui::pos2(left + at[i], bar.top()),
                        egui::pos2(bar.right(), bar.bottom()),
                    );
                    let sorted = self.list_sort.filter(|s| s.column == column);
                    let clicked = ui
                        .scope_builder(
                            egui::UiBuilder::new()
                                .max_rect(cell)
                                .layout(Layout::left_to_right(Align::Center)),
                            |ui| sort_header(ui, header, sorted).clicked(),
                        )
                        .inner;
                    if clicked {
                        self.list_sort = Some(ListSort::clicked(self.list_sort, column));
                    }
                }
                ui.painter().hline(
                    bar.x_range(),
                    bar.bottom(),
                    egui::Stroke::new(1.0, palette(ui).border),
                );
                ui.add_space(-ui.spacing().item_spacing.y);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        // The rows' shading reaches the frame's sides; their text is inset,
                        // clear of the scroll bar on the right.
                        let across = ui.max_rect().x_range();
                        ui.add_space(LIST_ROW_GAP / 2.0);
                        egui::Frame::new()
                            .inner_margin(egui::Margin {
                                left: LIST_INSET as i8,
                                right: TABLE_SCROLL_GAP as i8,
                                ..egui::Margin::ZERO
                            })
                            .show(ui, |ui| {
                                let origin = ui.cursor().min.x;
                                let look = GridLook {
                                    shaded: true,
                                    headless: true,
                                    across: Some(across),
                                    row_gap: Some(LIST_ROW_GAP),
                                };
                                ruled_grid_with(ui, "diagrams", 5, look, |ui, end_row| {
                                    self.list_rows(
                                        ui,
                                        &rows,
                                        size,
                                        headings,
                                        origin,
                                        &mut placed,
                                        end_row,
                                    );
                                });
                            });
                        ui.add_space(LIST_ROW_GAP / 2.0);
                    });
            });
        if columns != Some(placed) {
            ui.data_mut(|d| d.insert_temp(columns_id, placed));
            ui.ctx().request_repaint();
        }
    }

    /// The diagram list's rows, each cell at least as wide as its column's heading in
    /// `headings`. Where the columns start, from `origin`, goes in `placed`, for the headings.
    fn list_rows(
        &mut self,
        ui: &mut Ui,
        rows: &[hiero_store::Summary],
        size: f32,
        headings: [f32; 4],
        origin: f32,
        placed: &mut [f32; 5],
        end_row: &mut dyn FnMut(&mut Ui),
    ) {
        let tree = tree_rows(rows, &self.expanded);
        // Without sub diagrams anywhere, the list is flat: no boxes.
        let nested = tree.iter().any(|r| r.has_children);
        for (n, tree_row) in tree.into_iter().enumerate() {
            let row = &rows[tree_row.index];
            let id = row.meta.id.clone();
            let mut column = 0;
            let mut start = |ui: &Ui| {
                if n == 0 {
                    placed[column] = ui.cursor().min.x - origin;
                }
                column += 1;
            };
            // In regular type, as the prototype's 400 weight.
            let name = RichText::new(&row.meta.name)
                .font(fonts::font_id(size, hiero_core::text::Weight::Regular))
                .color(palette(ui).accent);
            start(ui);
            ui.horizontal(|ui| {
                ui.set_min_width(headings[0]);
                // Sub diagrams are indented under the diagram they belong to.
                ui.add_space(tree_row.depth as f32 * TREE_INDENT);
                if tree_row.has_children {
                    if expand_toggle(ui, tree_row.expanded, &row.meta.name).clicked()
                        && !self.expanded.remove(&id)
                    {
                        self.expanded.insert(id.clone());
                    }
                } else if nested {
                    leaf_marker(ui);
                }
                if ui.link(name).on_hover_text("View").clicked() {
                    self.open_diagram(&id, true);
                }
            });
            let dark = ui.visuals().dark_mode;
            let brightness = self.accent_brightness.of(dark);
            start(ui);
            ui.horizontal(|ui| {
                ui.set_min_width(headings[1]);
                list_pill(
                    ui,
                    &row.type_label(),
                    TypeTone::of(row.meta.diagram_type).on_page(dark, brightness),
                    hiero_core::text::Weight::SemiBold,
                );
            });
            start(ui);
            ui.horizontal(|ui| {
                ui.set_min_width(headings[2]);
                ui.label(date(&row.meta.updated_at));
            });
            // Drawn as the type is, so the two match.
            start(ui);
            ui.horizontal(|ui| {
                ui.set_min_width(headings[3]);
                list_pill(
                    ui,
                    &row.status.label(),
                    status_tone(row.status).on_page(dark, brightness),
                    hiero_core::text::Weight::SemiBold,
                );
            });
            // Raised a little: centred on the row, they look low beside its text, whose letters
            // sit high in their line. At the right, as the last column takes the rest of the
            // width, so the list fills it.
            start(ui);
            ui.vertical(|ui| {
                ui.add_space(-LIST_BUTTON_RAISE);
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    if list_button(ui, "Delete").clicked() {
                        self.ask_delete(&id);
                    }
                    if list_button(ui, "Export").clicked() {
                        self.export(&id, None, ExportFormat::Zip);
                    }
                    if list_button(ui, "History").clicked() {
                        self.go(Page::History(id.clone()));
                    }
                    if list_button(ui, "Edit").clicked() {
                        self.open_diagram(&id, false);
                    }
                });
            });
            end_row(ui);
        }
    }

    /// The database in use, with a menu to switch to a recent one, open or create another, or
    /// go back to the default.
    fn database_menu(&mut self, ui: &mut Ui) {
        enum Choice {
            Use(PathBuf),
            Open,
            New,
            Forget(Vec<PathBuf>),
        }
        let default = hiero_store::default_path();
        let current = self.databases.path.clone();
        let mut choice = None;
        let button = ui.menu_button(format!("Database: {}", database_name(&current)), |ui| {
            ui.label(RichText::new("Recent databases").weak());
            let mut missing = Vec::new();
            for path in &self.databases.locations.recent {
                let found = path.exists();
                if !found {
                    missing.push(path.clone());
                }
                let mut name = database_name(path);
                if Some(path) == default.as_ref() {
                    name.push_str(" (default)");
                }
                let folder = path.parent().map(display_folder).unwrap_or_default();
                let button = egui::Button::new(name)
                    .right_text(RichText::new(folder).weak())
                    .selected(*path == current);
                let item = ui
                    .add_enabled(found && *path != current, button)
                    .on_hover_text(path.display().to_string())
                    .on_disabled_hover_text(if found {
                        format!("In use: {}", path.display())
                    } else {
                        format!("Not found: {}", path.display())
                    });
                if item.clicked() {
                    choice = Some(Choice::Use(path.clone()));
                }
            }
            ui.separator();
            if ui.button("Open Database…").clicked() {
                choice = Some(Choice::Open);
            }
            if ui.button("New Database…").clicked() {
                choice = Some(Choice::New);
            }
            if let Some(default) = default.as_ref().filter(|d| **d != current)
                && ui.button("Use Default Database").clicked()
            {
                choice = Some(Choice::Use(default.clone()));
            }
            if !missing.is_empty() && ui.button("Forget Missing Databases").clicked() {
                choice = Some(Choice::Forget(missing));
            }
        });
        button
            .response
            .on_hover_text(format!("Diagrams are kept in {}", current.display()));
        let ctx = ui.ctx().clone();
        match choice {
            Some(Choice::Use(path)) => self.use_database(&path, &ctx),
            Some(Choice::Open) => self.open_database(&ctx),
            Some(Choice::New) => self.new_database(&ctx),
            Some(Choice::Forget(paths)) => self.forget_databases(&paths),
            None => {}
        }
    }

    // Add diagram and Settings

    fn details_fields(&mut self, ui: &mut Ui, adding: bool) -> bool {
        const FIELD_GAP: f32 = 14.0;
        let tried = self.form.tried;
        form_style(ui);
        let mut hint = egui::text::LayoutJob::default();
        let weak = egui::TextFormat::simple(
            egui::TextStyle::Body.resolve(ui.style()),
            ui.visuals().weak_text_color(),
        );
        hint.append("Fields marked ", 0.0, weak.clone());
        hint.append(
            "*",
            0.0,
            egui::TextFormat {
                color: palette(ui).error,
                ..weak.clone()
            },
        );
        hint.append(" are required.", 0.0, weak);
        ui.label(hint);
        ui.add_space(FIELD_GAP);
        field_label(ui, "Name", true);
        let name = ui.add(egui::TextEdit::singleline(&mut self.form.name).desired_width(420.0));
        // The cursor starts in the Name field on the Add diagram page.
        if std::mem::take(&mut self.form.focus_name) {
            name.request_focus();
        }
        let name_ok = validate_name(&self.form.name);
        if let (true, Err(message)) = (tried, name_ok) {
            ui.label(error_text(ui, message));
        }
        ui.add_space(FIELD_GAP);
        field_label(ui, "Type", adding);
        if adding {
            let selected = self
                .form
                .diagram_type
                .map_or("Select a diagram type", DiagramTypeId::label);
            let before = self.form.diagram_type;
            egui::ComboBox::from_id_salt("diagram-type")
                .selected_text(selected)
                .width(420.0)
                .show_ui(ui, |ui| {
                    for t in DiagramTypeId::by_label() {
                        ui.selectable_value(&mut self.form.diagram_type, Some(t), t.label());
                    }
                });
            // Another type starts at its first sub type.
            if self.form.diagram_type != before {
                self.form.subtype = None;
            }
            if tried && self.form.diagram_type.is_none() {
                ui.label(error_text(ui, "Select a diagram type."));
            }
        } else {
            ui.label(
                RichText::new(self.form.diagram_type.map_or("", DiagramTypeId::label)).strong(),
            );
        }
        // The kind of diagram within its type, such as a C4 diagram's level, which names it.
        let subtypes = self
            .form
            .diagram_type
            .map_or(&[][..], DiagramTypeId::subtypes);
        if let Some(first) = subtypes.first() {
            ui.add_space(FIELD_GAP);
            field_label(ui, "Sub type", false);
            let mut chosen = self
                .form
                .subtype
                .clone()
                .unwrap_or_else(|| first.id.to_owned());
            ui.horizontal(|ui| {
                for s in subtypes {
                    ui.radio_value(&mut chosen, s.id.to_owned(), s.label);
                }
            });
            self.form.subtype = Some(chosen);
        }
        ui.add_space(FIELD_GAP);
        field_label(ui, "Description", false);
        ui.add(
            egui::TextEdit::multiline(&mut self.form.description)
                .desired_width(420.0)
                .desired_rows(4),
        );
        let description_ok = validate_description(&self.form.description);
        if let Err(message) = description_ok {
            ui.label(error_text(ui, message));
        }
        name_ok.is_ok() && description_ok.is_ok() && self.form.diagram_type.is_some()
    }

    pub fn new_page(&mut self, ui: &mut Ui) {
        ui.heading(RichText::new("Add diagram").font(fonts::bold(26.0)));
        if let Some((from, element)) = &self.form.opened_from
            && let Some(open) = self.open.as_ref().filter(|o| o.record.meta.id == *from)
            && let Some(label) = open
                .record
                .content
                .elements
                .iter()
                .find(|e| e.id == *element)
                .map(|e| e.label.clone())
        {
            ui.label(format!(
                "It will be a sub diagram of {}, and “{label}” will open it.",
                open.record.meta.name
            ));
        }
        ui.add_space(8.0);
        let valid = self.details_fields(ui, true);
        if let Some(error) = &self.form.error {
            ui.label(error_text(ui, error));
        }
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if page_button(ui, "Add Diagram", true).clicked() {
                self.form.tried = true;
                if valid {
                    self.create();
                }
            }
            if page_button(ui, "Cancel", false).clicked() {
                self.go_back();
            }
        });
    }

    pub fn details_page(&mut self, ui: &mut Ui, id: &DiagramId) {
        let Some(open) = self.open.as_ref().filter(|o| o.record.meta.id == *id) else {
            ui.label("This diagram doesn't exist. It may have been deleted.");
            return;
        };
        let meta = open.record.meta.clone();
        // Back, above every tab, where the diagram's page has its Back: it keeps what's changed
        // here with the diagram's other changes, which Save on the diagram saves.
        if page_button(ui, "Back", false)
            .on_hover_text("Go back to the diagram, keeping the changes until you save it")
            .clicked()
        {
            self.leave_settings();
            if !matches!(self.page, Page::Details(_)) {
                return;
            }
        }
        if let Some(error) = &self.form.error {
            ui.label(error_text(ui, error));
        }
        ui.add_space(12.0);
        // The page's sections, one at a time, chosen from the list on the left, drawn as the
        // diagram's Elements panel's items are.
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(150.0);
                for tab in DetailsTab::ALL {
                    if !tab.applies_to(meta.diagram_type) {
                        continue;
                    }
                    let chosen = self.form.tab == tab;
                    let response = choice_button(ui, tab.label(), 32.0, chosen);
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(egui::Role::Tab, true, chosen, tab.label())
                    });
                    if response.clicked() {
                        self.form.tab = tab;
                    }
                }
            });
            ui.add_space(20.0);
            ui.vertical(|ui| {
                egui::ScrollArea::vertical().show(ui, |ui| match self.form.tab {
                    DetailsTab::Details => {
                        ui.heading(RichText::new("Details").font(fonts::bold(18.0)));
                        ui.add_space(4.0);
                        self.details_fields(ui, false);
                    }
                    DetailsTab::Appearance => self.appearance_tab(ui, &meta),
                    DetailsTab::SubDiagrams => {
                        ui.heading(RichText::new("Sub Diagrams").font(fonts::bold(18.0)));
                        self.sub_diagrams_section(ui, id);
                    }
                    DetailsTab::Tags => self.tags_tab(ui),
                    DetailsTab::Scenes => self.scenes_tab(ui),
                    DetailsTab::Structurizr => self.structurizr_tab(ui),
                    DetailsTab::About => {
                        ui.heading(RichText::new("About").font(fonts::bold(18.0)));
                        ui.add_space(4.0);
                        ruled_grid(ui, "about", 2, |ui, end_row| {
                            ui.label(RichText::new("Created").strong());
                            ui.label(date(&meta.created_at));
                            end_row(ui);
                            ui.label(RichText::new("Last updated").strong());
                            ui.label(date(&meta.updated_at));
                            end_row(ui);
                        });
                    }
                });
            });
        });
    }

    /// The diagram's appearance: its line thickness and colours.
    fn appearance_tab(&mut self, ui: &mut Ui, meta: &hiero_core::model::DiagramMeta) {
        ui.heading(RichText::new("Appearance").font(fonts::bold(18.0)));
        ui.add_space(4.0);
        form_style(ui);
        let ops = hiero_registry::ops(meta.diagram_type);
        if let Some(weight) = &mut self.form.line_weight {
            ui.add_space(10.0);
            field_label(ui, "Line thickness", false);
            ui.horizontal(|ui| {
                for option in LineWeight::ALL {
                    ui.radio_value(weight, option, option.label());
                }
            });
            let arrows = meta.diagram_type.arrow_noun().many_capitalized();
            ui.label(
                RichText::new(format!(
                    "The lines of elements. {arrows} keep their own thickness."
                ))
                .weak(),
            );
        }
        if matches!(
            meta.diagram_type,
            hiero_core::model::DiagramTypeId::C4 | hiero_core::model::DiagramTypeId::C4Model
        ) {
            self.compact_field(ui);
        }
        if meta.diagram_type == hiero_core::model::DiagramTypeId::Archimate {
            ui.add_space(14.0);
            field_label(ui, "Domain letters", false);
            ui.label(
                RichText::new(
                    "Shows each element's domain in its top-left corner: M, S, C, B, A, T, or I.",
                )
                .weak(),
            );
            ui.checkbox(&mut self.form.domain_letters, "Show domain letters");
        }
        if let Some(shown) = &mut self.form.entity_attributes {
            ui.add_space(14.0);
            field_label(ui, "Entity attributes", false);
            ui.label(
                RichText::new("Lists each entity's attributes inside it, under its name.").weak(),
            );
            ui.checkbox(shown, "Show entity attributes");
        }
        if !ops.color_fields().is_empty() {
            ui.add_space(14.0);
            field_label(ui, "Colors", false);
            // A conceptual diagram's colours can start from a scheme.
            if meta.diagram_type == hiero_core::model::DiagramTypeId::Conceptual {
                scheme_picker(ui, &mut self.form.colors);
                ui.add_space(8.0);
            }
            if ui.visuals().dark_mode {
                ui.label(
                    RichText::new(
                        "Shown as the dark canvas draws them. The picker sets the light colors they come from.",
                    )
                    .weak(),
                );
                ui.add_space(4.0);
            }
            let defaults = ops.default_colors();
            for (key, label) in ops.color_fields() {
                let current = self
                    .form
                    .colors
                    .get(*key)
                    .or_else(|| defaults.get(*key))
                    .cloned()
                    .unwrap_or_default();
                ui.horizontal(|ui| {
                    if let Some(color) = color_swatch(ui, key, label, &current) {
                        self.form.colors.insert((*key).to_owned(), color);
                    }
                    ui.label(*label);
                });
            }
            if ui.link("Use the default colors").clicked() {
                self.form.colors.clear();
            }
        }
    }

    /// The diagram's own sub diagrams, each of which can be removed, with its own: deleted when
    /// the changes are saved, and until then marked so, with Undo to keep it.
    fn sub_diagrams_section(&mut self, ui: &mut Ui, id: &DiagramId) {
        let children = match self.store.children(id) {
            Ok(children) => children,
            Err(e) => {
                ui.add_space(14.0);
                ui.label(error_text(
                    ui,
                    &format!("The sub diagrams couldn't be loaded. {e}"),
                ));
                return;
            }
        };
        if children.is_empty() {
            ui.label("This diagram has no sub diagrams.");
            return;
        }
        ui.label(
            RichText::new(
                "Removing one deletes it, with its own sub diagrams, when the changes are saved. Elements that open it are then left with no link.",
            )
            .weak(),
        );
        ui.add_space(4.0);
        let mut remove = None;
        let mut keep = None;
        ruled_grid(ui, "sub-diagrams", 2, |ui, end_row| {
            for (child, name) in &children {
                let removal = self.form.removed.iter().find(|r| r.id == *child);
                match removal {
                    Some(removal) => {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(name).weak().strikethrough());
                            let own = match removal.sub_diagrams {
                                0 => String::new(),
                                1 => ", with its sub diagram".to_owned(),
                                n => format!(", with its {n} sub diagrams"),
                            };
                            ui.label(
                                RichText::new(format!("Deleted when you save{own}"))
                                    .weak()
                                    .small(),
                            );
                        });
                        if row_button(ui, "Undo")
                            .on_hover_text(format!("Keep {name}"))
                            .clicked()
                        {
                            keep = Some(child.clone());
                        }
                    }
                    None => {
                        ui.label(name);
                        if row_button(ui, "Remove").clicked() {
                            remove = Some((child.clone(), name.clone()));
                        }
                    }
                }
                end_row(ui);
            }
        });
        if let Some((child, name)) = remove {
            let sub_diagrams = self.store.sub_diagrams(&child).map_or(0, |s| s.len());
            self.form.removed.push(crate::app::RemovedSubDiagram {
                id: child,
                name,
                sub_diagrams,
            });
        }
        if let Some(child) = keep {
            self.form.removed.retain(|r| r.id != child);
        }
    }

    // The editor

    pub fn editor_page(&mut self, ui: &mut Ui, id: &DiagramId) {
        if self.open.as_ref().is_none_or(|o| o.record.meta.id != *id) {
            under_logo(ui, |ui| {
                ui.label("This diagram doesn't exist. It may have been deleted.");
                if ui.link("Back to diagrams").clicked() {
                    self.page = Page::List;
                }
            });
            return;
        }
        self.track_editing();
        // A C4 model lists the diagrams under it, such as the snapshots taken of it.
        let snapshots = crate::c4_model::snapshots::snapshot_rows(&self.list, id);
        if let Some(model) = self.open.as_mut().and_then(|o| {
            o.editor
                .as_any_mut()
                .and_then(|a| a.downcast_mut::<crate::c4_model::ModelEditor>())
        }) {
            model.set_snapshots(snapshots);
        }
        let (can_undo, can_redo) = (self.can_undo(), self.can_redo());
        let mut action: Option<&'static str> = None;
        let mut restyle = None;
        if let Some(open) = &mut self.open {
            // The diagram opens at the zoom it was last drawn at.
            // A diagram with no zoom of its own yet is zoomed out to fit, if it's viewed.
            if !std::mem::replace(&mut open.zoom_restored, true) && !open.editor.keeps_own_zoom() {
                match zoom_memory::remembered(ui.ctx(), id) {
                    Some(percent) => open.editor.set_zoom_percent(percent),
                    None => open.editor.fit_when_first_viewed(),
                }
            }
            // The top bar shows the name, description, and status.
            under_logo(ui, |ui| {
                ui.horizontal(|ui| {
                    // While viewing: Back, the way out; Edit; Export; and History. While editing:
                    // Save and Cancel, the way back to viewing, then Settings, Undo, and Redo.
                    let viewing = open.editor.viewing();
                    if viewing {
                        if page_button(ui, "Back", true).clicked() {
                            action = Some("back");
                        }
                        if page_button(ui, "Edit", false)
                            .on_hover_text("Change the diagram")
                            .clicked()
                        {
                            action = Some("edit");
                        }
                        if page_button(ui, "Export", false)
                            .on_hover_text("Export this diagram as a zip file")
                            .clicked()
                        {
                            action = Some("zip");
                        }
                        if page_button(ui, "History", false).clicked() {
                            action = Some("history");
                        }
                        // A C4 model's views, as they're drawn now, saved as diagrams of their own.
                        if open.record.meta.diagram_type == hiero_core::model::DiagramTypeId::C4Model
                            && open.editor.has_content()
                            && page_button(ui, "Snapshot", false)
                                .on_hover_text("Save each of the model's views, as it's drawn now, as a C4 diagram under the model")
                                .clicked()
                        {
                            action = Some("snapshot");
                        }
                    } else {
                        if page_button(ui, "Save", true)
                            .on_hover_text("Keep the changes as a version, and go back to viewing")
                            .clicked()
                        {
                            action = Some("save_edit");
                        }
                        if page_button(ui, "Cancel", false)
                            .on_hover_text("Undo the changes, and go back to viewing")
                            .clicked()
                        {
                            action = Some("cancel_edit");
                        }
                        if page_button(ui, "Settings", false).clicked() {
                            action = Some("details");
                        }
                        let undo = ui.add_enabled_ui(can_undo, |ui| page_button(ui, "Undo", false));
                        if undo.inner.on_hover_text("Cmd+Z").clicked() {
                            action = Some("undo");
                        }
                        let redo = ui.add_enabled_ui(can_redo, |ui| page_button(ui, "Redo", false));
                        if redo.inner.on_hover_text("Shift+Cmd+Z").clicked() {
                            action = Some("redo");
                        }
                        if open.editor.can_lay_out()
                            && page_button(ui, "Auto Arrange", false)
                                .on_hover_text(
                                    "Arrange the elements again, so relationships run one way and cross less",
                                )
                                .clicked()
                        {
                            action = Some("lay_out");
                        }
                    }
                    open.editor.toolbar_ui(ui);
                    // On the right the downloads, then how the canvas is shown: the grid, while
                    // editing, the help, and the zoom; and the diagram's type between.
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let diagram_type = open.record.meta.diagram_type;
                        let attributes = crate::app::shown_entity_attributes(open);
                        let record = &open.record;
                        let look = || crate::app::diagram_look(record, attributes);
                        if let Some(export) = view_controls(
                            ui,
                            open.editor.as_mut(),
                            diagram_type,
                            &look,
                            attributes,
                            &mut restyle,
                        ) {
                            action = Some(export);
                        }
                    });
                });
            });
            ui.add_space(5.0);
            // The line under the toolbar runs from edge to edge of the window, past the page's
            // margin, as the canvas under it does.
            let line = ui.separator();
            let y = line.rect.center().y;
            let x = line.rect.x_range();
            let edges = egui::Rangef::new(x.min - PAGE_MARGIN, x.max + PAGE_MARGIN);
            ui.painter().with_clip_rect(ui.ctx().content_rect()).hline(
                edges,
                y,
                ui.visuals().widgets.noninteractive.bg_stroke,
            );
            // The palette, canvas, and properties fill the window to its left, right, and bottom
            // edges and meet the toolbar's line, past the page's margin, so no strip of the page
            // shows around the canvas.
            let mut rect = ui.available_rect_before_wrap();
            rect.min.y = line.rect.center().y + 0.5;
            rect.min.x -= PAGE_MARGIN;
            rect.max += egui::vec2(PAGE_MARGIN, PAGE_MARGIN);
            // The legend shown while viewing names the version an export now would.
            open.editor.set_legend_version(&open.status.version_text());
            ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                ui.set_clip_rect(rect);
                open.editor.ui(ui);
            });
            // Remembered for the next time it's opened, unless a scene's camera set it.
            if !open.editor.keeps_own_zoom()
                && let Some(percent) = open.editor.zoom_to_remember()
            {
                zoom_memory::remember(ui.ctx(), id, percent);
            }
        }
        if let Some(restyle) = restyle {
            self.restyle(restyle);
        }
        match action {
            // Back a step within the diagram first, such as to the view a link was followed
            // from in a C4 model.
            Some("back") => {
                if !self.open.as_mut().is_some_and(|o| o.editor.go_back()) {
                    self.go_back();
                }
            }
            Some("details") => self.start_details(),
            Some("drawio") => self.export(id, None, ExportFormat::Drawio),
            Some("structurizr_dsl") => self.export(id, None, ExportFormat::StructurizrDsl),
            Some("structurizr_json") => self.export(id, None, ExportFormat::StructurizrJson),
            Some("svg") => self.export(id, None, ExportFormat::Svg),
            Some("zip") => self.export(id, None, ExportFormat::Zip),
            Some("sequence_dsl") => self.export(id, None, ExportFormat::SequenceDsl),
            Some("history") => self.go(Page::History(id.clone())),
            Some("snapshot") => self.take_snapshot(),
            Some("undo") => self.undo(),
            Some("redo") => self.redo(),
            Some("lay_out") => {
                if let Some(open) = &mut self.open {
                    open.editor.lay_out_again();
                }
            }
            Some("edit") => self.start_editing(),
            Some("save_edit") => self.save_editing(),
            Some("cancel_edit") => self.cancel_editing(),
            _ => {}
        }
    }

    /// Opens the open diagram's Settings, which are part of editing it: opened while viewing,
    /// editing starts.
    pub fn start_details(&mut self) {
        let from_viewing = self.open.as_ref().is_some_and(|o| o.editor.viewing());
        if from_viewing {
            self.start_editing();
        }
        let Some(open) = &self.open else {
            return;
        };
        let meta = &open.record.meta;
        self.form = DetailsForm {
            name: meta.name.clone(),
            diagram_type: Some(meta.diagram_type),
            description: meta.description.clone().unwrap_or_default(),
            colors: open.record.colors.clone(),
            line_weight: Some(open.record.line_weight()),
            subtype: Some(open.record.subtype().to_owned()).filter(|s| !s.is_empty()),
            starting: None,
            tried: false,
            error: None,
            opened_from: None,
            focus_name: false,
            tab: DetailsTab::Details,
            tags: TagsForm {
                tags: open.record.tags.clone(),
                scenes: open.record.scenes.clone(),
                ..TagsForm::default()
            },
            c4: crate::structurizr_tab::C4Form::of(&open.record),
            domain_letters: open.record.fields.get(crate::app::DOMAIN_LETTERS)
                == Some(&serde_json::Value::Bool(true)),
            entity_attributes: crate::app::has_entity_attributes(&open.record).then(|| {
                open.record.fields.get(crate::app::SHOW_ENTITY_ATTRIBUTES)
                    == Some(&serde_json::Value::Bool(true))
            }),
            removed: open.removals.clone(),
            from_viewing,
        };
        // A C4 model's Compact and line thickness are its workspace's.
        if meta.diagram_type == hiero_core::model::DiagramTypeId::C4Model {
            let workspace = hiero_registry::c4_model::workspace_of(&open.record);
            let display = hiero_core::structurizr::model::display::display_of(&workspace);
            self.form.line_weight = Some(display.line_weight);
            self.form.c4.compact = display.compact;
        }
        let id = meta.id.clone();
        self.go(Page::Details(id));
    }

    pub fn ask_save_version(&mut self) {
        let before = self
            .open
            .as_ref()
            .map(|o| hiero_core::history::DiagramSnapshot::of(&o.record));
        if !self.apply_typed() {
            return;
        }
        let Some(open) = &self.open else {
            return;
        };
        // What's just been applied isn't in the status yet.
        let applied =
            before.is_some_and(|b| b != hiero_core::history::DiagramSnapshot::of(&open.record));
        if open.status.saved && !applied {
            return;
        }
        let next = self.next_version(&open.record.meta.id);
        self.dialog = Some(Dialog::SaveVersion {
            description: String::new(),
            next,
            then_view: false,
        });
    }

    // History

    pub fn history_page(&mut self, ui: &mut Ui, id: &DiagramId) {
        // The top bar shows the title and status.
        if page_button(ui, "Back", true).clicked() {
            self.go_back();
        }
        ui.add_space(8.0);
        let status = self.status_of(id);
        let versions = match self.store.list_versions(id) {
            Ok(v) => v,
            Err(e) => {
                ui.label(error_text(ui, &e.to_string()));
                return;
            }
        };
        if versions.is_empty() {
            ui.label("There are no saved versions.");
            return;
        }
        let unsaved = status.is_some_and(|s| !s.saved);
        // A sequence diagram's versions can be downloaded as DSL too.
        let sequence = self.open.as_ref().is_some_and(|o| {
            o.record.meta.id == *id
                && o.record.meta.diagram_type == hiero_core::model::DiagramTypeId::Sequence
        });
        ui.add_space(6.0);
        // As wide as the window, its rows reaching across it, clear of the scroll bar.
        egui::ScrollArea::vertical()
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.set_max_width(ui.available_width() - TABLE_SCROLL_GAP);
                let look = GridLook {
                    shaded: true,
                    ..GridLook::default()
                };
                ruled_grid_with(ui, "versions", 4, look, |ui, end_row| {
                    column_headers(ui, &["Version", "Saved", "Description", ""]);
                    end_row(ui);
                    for v in versions {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("v{}", v.version)).strong());
                            if v.matches_current {
                                ui.label(RichText::new("matches current").italics().weak());
                            }
                        });
                        ui.label(date(&v.saved_at));
                        ui.label(v.description.clone().unwrap_or_else(|| "–".into()));
                        // At the right, as the last column takes the rest of the width, so the
                        // table fills it; laid out from the right, so last first.
                        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                            if row_button(ui, "Delete").clicked() {
                                self.dialog = Some(Dialog::DeleteVersion {
                                    id: id.clone(),
                                    version: v.version,
                                });
                            }
                            let export = row_button(ui, "Export");
                            egui::Popup::menu(&export).show(|ui| {
                                for format in [
                                    ExportFormat::Zip,
                                    ExportFormat::Svg,
                                    ExportFormat::Drawio,
                                    ExportFormat::SequenceDsl,
                                ]
                                .into_iter()
                                .filter(|f| *f != ExportFormat::SequenceDsl || sequence)
                                {
                                    if ui.button(format.label()).clicked() {
                                        self.export(id, Some(v.version), format);
                                        ui.close();
                                    }
                                }
                            });
                            if !v.matches_current && row_button(ui, "Revert").clicked() {
                                let next = self.next_version(id);
                                self.dialog = Some(Dialog::Revert {
                                    id: id.clone(),
                                    version: v.version,
                                    unsaved,
                                    next,
                                    save_description: String::new(),
                                    description: format!("Reverted to v{}", v.version),
                                });
                            }
                        });
                        end_row(ui);
                    }
                });
            });
    }

    // Dialogs

    pub fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(dialog) = self.dialog.take() else {
            return;
        };
        let mut keep = true;
        let mut next: Option<Action> = None;
        let mut dialog = dialog;
        // Roomy, and set off from the page by the inputs' stronger border.
        let style = ctx.global_style();
        let colors = if style.visuals.dark_mode {
            hiero_editor::theme::DARK
        } else {
            hiero_editor::theme::LIGHT
        };
        let frame = egui::Frame::popup(&style)
            .inner_margin(24)
            .stroke(egui::Stroke::new(2.0, colors.input_border))
            // As the prototype's 0 12px 32px at 35% black.
            .shadow(egui::Shadow {
                offset: [0, 12],
                blur: 32,
                spread: 0,
                color: Color32::from_black_alpha(89),
            });
        let modal = egui::Modal::new(egui::Id::unique("dialog"))
            .frame(frame)
            .show(ctx, |ui| {
            ui.set_width(420.0);
            match &mut dialog {
                Dialog::DeleteDiagram {
                    id,
                    name,
                    sub_diagrams,
                } => {
                    ui.heading("Delete diagram?");
                    ui.label(match sub_diagrams {
                        0 => format!("“{name}”, everything on it, and its history will be deleted. This can’t be undone."),
                        1 => format!("“{name}” and its sub diagram, everything on them, and their history will be deleted. This can’t be undone."),
                        n => format!("“{name}” and its {n} sub diagrams, everything on them, and their history will be deleted. This can’t be undone."),
                    });
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if page_button(ui, "Cancel", false).clicked() {
                            keep = false;
                        }
                        if danger_button(ui, "Delete").clicked() {
                            let (id, name) = (id.clone(), name.clone());
                            next = Some(Box::new(move |app| app.delete(&id, &name)));
                            keep = false;
                        }
                    });
                }
                Dialog::SaveVersion {
                    description,
                    next: number,
                    then_view,
                } => {
                    ui.heading(format!("Save version {number}"));
                    ui.label("Description (optional)");
                    let edit = ui.add(
                        egui::TextEdit::singleline(description)
                            .hint_text("Such as “Before the network redesign”")
                            .desired_width(f32::INFINITY),
                    );
                    if !edit.has_focus() && !ui.memory(|m| m.has_focus(edit.id)) {
                        edit.request_focus();
                    }
                    let valid = validate_version_description(description);
                    if let Err(message) = valid {
                        ui.label(error_text(ui, message));
                    }
                    let enter = ui.input(|i| i.key_pressed(Key::Enter));
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if (page_button(ui, "Save version", true).clicked() || enter) && valid.is_ok() {
                            let text = description.clone();
                            let then_view = *then_view;
                            next = Some(Box::new(move |app| app.save_version_then(&text, then_view)));
                            keep = false;
                        }
                        // From Save, ending editing without a version: the changes are kept,
                        // as every change is, and the diagram stays a Draft.
                        if *then_view
                            && page_button(ui, "Save as Draft", false)
                                .on_hover_text("Keep the changes without adding a version to the history yet, and go back to viewing")
                                .clicked()
                        {
                            next = Some(Box::new(App::save_as_draft));
                            keep = false;
                        }
                        if page_button(ui, "Cancel", false).clicked() {
                            keep = false;
                        }
                    });
                }
                Dialog::Revert {
                    id,
                    version,
                    unsaved,
                    next: number,
                    save_description,
                    description,
                } => {
                    ui.heading(format!("Revert to v{version}?"));
                    ui.label(format!("This records the content of v{version} as v{}.", if *unsaved { *number + 1 } else { *number }));
                    if *unsaved {
                        ui.label("Your current changes haven't been saved as a version. You can bring them back with Undo until you quit the app, or save them first.");
                        ui.label("Description for the save (optional)");
                        ui.add(egui::TextEdit::singleline(save_description).desired_width(f32::INFINITY));
                    }
                    ui.label("Description of the reverted version");
                    ui.add(egui::TextEdit::singleline(description).desired_width(f32::INFINITY));
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if page_button(ui, "Cancel", false).clicked() {
                            keep = false;
                        }
                        if *unsaved && page_button(ui, &format!("Save as v{number} first"), false).clicked() {
                            let (id, version, save, text) =
                                (id.clone(), *version, save_description.clone(), description.clone());
                            next = Some(Box::new(move |app| {
                                app.save_unsaved(&id, &save);
                                app.revert(&id, version, &text);
                            }));
                            keep = false;
                        }
                        if page_button(ui, "Revert", true).clicked() {
                            let (id, version, text) = (id.clone(), *version, description.clone());
                            next = Some(Box::new(move |app| app.revert(&id, version, &text)));
                            keep = false;
                        }
                    });
                }
                Dialog::StructurizrImport(form) => {
                    ui.set_width(560.0);
                    match form.ui(ui, &self.store) {
                        crate::structurizr_import::ImportChoice::Open => {}
                        crate::structurizr_import::ImportChoice::Cancel => keep = false,
                        crate::structurizr_import::ImportChoice::Import {
                            files,
                            report,
                            file_name,
                        } => {
                            next = Some(Box::new(move |app| {
                                app.import_files(*files, &file_name, &report);
                            }));
                            keep = false;
                        }
                    }
                }
                Dialog::About {
                    details,
                    confirming,
                    opened,
                } => {
                    let now = ui.input(|i| i.time);
                    let elapsed = now - *opened.get_or_insert(now);
                    match about_dialog(ui, self, details, confirming, elapsed) {
                        AboutChoice::Stay => {}
                        AboutChoice::Close => keep = false,
                        AboutChoice::Clear => {
                            let ctx = ui.ctx().clone();
                            next = Some(Box::new(move |app| app.clear_all_data(&ctx)));
                            keep = false;
                        }
                    }
                }
                Dialog::DeleteVersion { id, version } => {
                    ui.heading(format!("Delete v{version}?"));
                    ui.label("This can’t be undone.");
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if page_button(ui, "Cancel", false).clicked() {
                            keep = false;
                        }
                        if danger_button(ui, "Delete").clicked() {
                            let (id, version) = (id.clone(), *version);
                            next = Some(Box::new(move |app| app.delete_version(&id, version)));
                            keep = false;
                        }
                    });
                }
            }
        });
        if modal.should_close() {
            keep = false;
        }
        if keep {
            self.dialog = Some(dialog);
        }
        if let Some(action) = next {
            action(self);
        }
    }

    /// Saves a diagram that's Unsaved as a version, whether or not it's open.
    pub fn save_unsaved(&mut self, id: &DiagramId, description: &str) {
        if self.open.as_ref().is_some_and(|o| o.record.meta.id == *id) {
            self.save_version(description);
            return;
        }
        let Ok(Some(record)) = self.store.get(id) else {
            return;
        };
        let description = Some(description.trim().to_owned()).filter(|d| !d.is_empty());
        if let Err(e) = self
            .worker
            .call(|reply| crate::worker::Request::SaveVersion {
                diagram: record.diagram,
                expected: record.revision,
                description,
                reply,
            })
        {
            self.outcome = Some(Outcome::error(format!(
                "The version couldn't be saved. {e}"
            )));
        }
    }

    /// Cmd+S, Cmd+Z, and Shift+Cmd+Z (or Ctrl+Y), unless typing in a field or viewing.
    pub fn shortcuts(&mut self, ctx: &egui::Context) {
        if !matches!(self.page, Page::Editor(_))
            || self.dialog.is_some()
            || self.open.as_ref().is_some_and(|o| o.editor.viewing())
        {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::S)) {
            self.ask_save_version();
        }
        // A text field undoes its own typing; any other focus, such as the canvas's, doesn't
        // take the keys.
        if ctx.text_edit_focused() {
            return;
        }
        let (redo, undo) = ctx.input_mut(|i| {
            let redo = i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z)
                || i.consume_key(Modifiers::CTRL, Key::Y);
            let undo = i.consume_key(Modifiers::COMMAND, Key::Z);
            (redo, undo)
        });
        if redo {
            self.redo();
        } else if undo {
            self.undo();
        }
    }
}

/// Four overlapping dots, a scheme's key colours, from `left` along the middle of `y`.
fn scheme_dots(ui: &Ui, left: f32, y: f32, colors: &[String]) {
    let painter = ui.painter();
    let ring = ui.visuals().extreme_bg_color;
    for (i, color) in colors.iter().enumerate() {
        #[expect(clippy::cast_precision_loss, reason = "four dots")]
        let center = egui::pos2(left + 8.0 + i as f32 * 12.0, y);
        painter.circle(
            center,
            8.0,
            shown_color(ui, color),
            egui::Stroke::new(1.5, ring),
        );
    }
}

/// The Scheme dropdown above a conceptual diagram's colours: the scheme they are, or Custom
/// once one has been changed by hand, with their four key colours, dropping down the schemes,
/// each with its name and key colours. Picking one sets every colour to it.
fn scheme_picker(ui: &mut Ui, colors: &mut std::collections::BTreeMap<String, String>) {
    use hiero_core::color_schemes::{
        DIAGRAM_COLOR_SCHEMES, SCHEME_KEY_COLORS, colors_with, scheme_of,
    };
    let all = colors_with(colors);
    let current = scheme_of(&all);
    let dots: Vec<String> = SCHEME_KEY_COLORS
        .iter()
        .map(|key| all.get(*key).cloned().unwrap_or_default())
        .collect();
    ui.label(RichText::new("Scheme").strong());
    let mut picked = None;
    let combo = ui.horizontal(|ui| {
        let response = egui::ComboBox::from_id_salt("color-scheme")
            .width(240.0)
            .selected_text(current.map_or("Custom", |s| s.name))
            .show_ui(ui, |ui| {
                for scheme in &DIAGRAM_COLOR_SCHEMES {
                    let chosen = current.is_some_and(|c| c.id == scheme.id);
                    let (rect, row) =
                        ui.allocate_exact_size(egui::vec2(240.0, 30.0), egui::Sense::click());
                    row.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::Role::RadioButton,
                            true,
                            chosen,
                            scheme.name,
                        )
                    });
                    let visuals = ui.visuals();
                    if row.hovered() || row.has_focus() {
                        ui.painter()
                            .rect_filled(rect, 4, visuals.widgets.hovered.weak_bg_fill);
                    }
                    if chosen {
                        ui.painter().rect_stroke(
                            rect.shrink(1.0),
                            4,
                            egui::Stroke::new(2.0, visuals.text_color()),
                            egui::StrokeKind::Inside,
                        );
                    }
                    ui.painter().text(
                        egui::pos2(rect.left() + 10.0, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        scheme.name,
                        egui::TextStyle::Body.resolve(ui.style()),
                        visuals.text_color(),
                    );
                    let keys: Vec<String> = scheme
                        .key_colors()
                        .iter()
                        .map(|c| (*c).to_owned())
                        .collect();
                    scheme_dots(ui, rect.right() - 60.0, rect.center().y, &keys);
                    if row.clicked() {
                        picked = Some(scheme);
                    }
                }
            });
        // The colours in use, beside the name.
        let rect = response.response.rect;
        let (space, _) =
            ui.allocate_exact_size(egui::vec2(56.0, rect.height()), egui::Sense::hover());
        scheme_dots(ui, space.left(), rect.center().y, &dots);
        response.response
    });
    combo.inner.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::ComboBox,
            true,
            format!("Scheme: {}", current.map_or("Custom", |s| s.name)),
        )
    });
    if let Some(scheme) = picked {
        *colors = scheme.colors();
    }
}

#[cfg(test)]
mod tests {
    use egui::{Event, Id, Key, Modifiers, PointerButton, Pos2, RawInput};

    #[test]
    fn the_moon_stays_inside_its_icon_wherever_it_lands() {
        // The window's width moves the theme picker by fractions of a pixel; at none of them
        // may the outline's tessellation spike out of the icon.
        let scale = 18.0 / 24.0;
        let stroke = egui::Stroke::new(2.0 * scale, egui::Color32::WHITE);
        for pixels_per_point in [1.0, 2.0] {
            for step in 0..64 {
                #[expect(clippy::cast_precision_loss, reason = "small counts")]
                let offset = step as f32 / 64.0;
                let center = egui::pos2(1000.0 + offset * 3.0, 30.0 + offset);
                let mut tessellator = egui::epaint::Tessellator::new(
                    pixels_per_point,
                    egui::epaint::TessellationOptions::default(),
                    [1, 1],
                    Vec::new(),
                );
                let mut mesh = egui::epaint::Mesh::default();
                for arc in super::crescent(center, scale) {
                    tessellator.tessellate_shape(egui::Shape::line(arc, stroke), &mut mesh);
                }
                let bounds = egui::Rect::from_center_size(center, egui::vec2(18.0, 18.0));
                for vertex in &mesh.vertices {
                    assert!(
                        bounds.contains(vertex.pos),
                        "a vertex at {:?} is outside the moon's icon around {center:?}",
                        vertex.pos
                    );
                }
            }
        }
    }

    use super::{BrightnessChange, brightness_picker, steps_text};
    use hiero_editor::theme::Brightness;

    /// The brightness picker in a window, driven by input a frame at a time.
    struct Window {
        ctx: egui::Context,
        foreground: Brightness,
        background: Brightness,
        toggle: Id,
    }

    impl Window {
        /// Tabs to the picker's button, with both brightnesses as designed.
        fn new() -> Self {
            let mut w = Self {
                ctx: egui::Context::default(),
                foreground: Brightness::default(),
                background: Brightness::default(),
                toggle: Id::NULL,
            };
            w.frame(vec![]);
            w.key(Key::Tab);
            w.toggle = w.focused().unwrap();
            w
        }

        fn frame(&mut self, events: Vec<Event>) {
            let input = RawInput {
                events,
                ..RawInput::default()
            };
            let (foreground, background, mut changed) = (self.foreground, self.background, None);
            self.ctx
                .run_ui(input, |ui| {
                    let header = crate::brand::HeaderColors::new(false, egui::Color32::WHITE);
                    changed = brightness_picker(ui, foreground, background, &header);
                })
                .textures_delta
                .clear();
            match changed {
                Some(BrightnessChange::Foreground(b)) => self.foreground = b,
                Some(BrightnessChange::Background(b)) => self.background = b,
                None => {}
            }
        }

        fn key(&mut self, key: Key) {
            let press = |pressed| Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            };
            self.frame(vec![press(true)]);
            self.frame(vec![press(false)]);
            self.frame(vec![]);
        }

        fn click(&mut self, id: Id) {
            let pos: Pos2 = self.ctx.read_response(id).unwrap().rect.center();
            let press = |pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            self.frame(vec![Event::PointerMoved(pos)]);
            self.frame(vec![press(true)]);
            self.frame(vec![press(false)]);
            self.frame(vec![]);
        }

        fn popup(&self) -> Id {
            egui::Popup::default_response_id(&self.ctx.read_response(self.toggle).unwrap())
        }

        fn is_open(&self) -> bool {
            egui::Popup::is_id_open(&self.ctx, self.popup())
        }

        fn focused(&self) -> Option<Id> {
            self.ctx.memory(egui::Memory::focused)
        }
    }

    #[test]
    fn opens_on_the_foreground_slider_and_closes_on_escape() {
        let mut w = Window::new();
        assert!(!w.is_open());
        w.click(w.toggle);
        assert!(w.is_open());
        // Focus goes to the first slider, so the arrow keys move it.
        let slider = w.focused().unwrap();
        assert_ne!(slider, w.toggle);
        w.key(Key::ArrowUp);
        // In the theme showing, egui's dark one.
        assert_eq!(w.foreground, Brightness { light: 0, dark: 1 });
        assert_eq!(w.background, Brightness::default());
        assert!(w.is_open());

        w.key(Key::Escape);
        assert!(!w.is_open());
        assert_eq!(w.focused(), Some(w.toggle));
    }

    #[test]
    fn closes_on_a_click_elsewhere() {
        let mut w = Window::new();
        w.click(w.toggle);
        assert!(w.is_open());
        let far = Pos2::new(700.0, 500.0);
        for pressed in [true, false] {
            w.frame(vec![Event::PointerButton {
                pos: far,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }]);
        }
        w.frame(vec![]);
        assert!(!w.is_open());
        assert_eq!(w.foreground, Brightness::default());
    }

    #[test]
    fn says_a_brightness_in_words() {
        assert_eq!(steps_text(0), "As designed");
        assert_eq!(steps_text(1), "1 step lighter");
        assert_eq!(steps_text(-3), "3 steps darker");
    }
}
