//! An icon chosen from a file, and shown.

use egui::{Id, RichText, Ui};
use hiero_core::icon::{ICON_MAX, is_svg_name, svg_icon};

use super::{error_color, label as field_label};

/// Asks for an image file, and gives it as a data URI, or why it can't be an icon; nothing when
/// none is chosen.
pub fn choose_icon() -> Option<Result<String, String>> {
    let path = rfd::FileDialog::new()
        .add_filter("Images", &["png", "jpg", "jpeg", "gif", "webp", "svg"])
        .pick_file()?;
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let mime = match extension.as_str() {
        "png" => "png",
        "jpg" | "jpeg" => "jpeg",
        "gif" => "gif",
        "webp" => "webp",
        "svg" => "svg+xml",
        _ => return Some(Err("Choose a PNG, JPEG, GIF, WebP, or SVG image.".into())),
    };
    let Ok(bytes) = std::fs::read(&path) else {
        return Some(Err("That image couldn't be read.".into()));
    };
    let uri = format!(
        "data:image/{mime};base64,{}",
        hiero_core::base64::encode(&bytes)
    );
    Some(if uri.len() > ICON_MAX {
        Err("That image is too big for an icon: choose a smaller one.".into())
    } else {
        Ok(uri)
    })
}

/// The icon in the data URI `uri`, `size` points across, in proportion; a dash when it can't
/// be read. Each icon is read once.
pub fn icon_preview(ui: &mut Ui, uri: &str, size: f32) -> egui::Response {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    uri.hash(&mut hasher);
    let id = Id::unique("icon-preview").with(hasher.finish());
    let texture = ui
        .data(|d| d.get_temp::<Option<egui::TextureHandle>>(id))
        .unwrap_or_else(|| {
            let handle = crate::paint::decode_icon(uri).map(|image| {
                ui.ctx()
                    .load_texture("icon-preview", image, egui::TextureOptions::LINEAR)
            });
            ui.data_mut(|d| d.insert_temp(id, handle.clone()));
            handle
        });
    match texture {
        Some(texture) => {
            ui.add(egui::Image::new(&texture).fit_to_exact_size(egui::vec2(size, size)))
        }
        None => ui.label("—"),
    }
}

/// An icon to upload, as a style's: what it is, or a dash when there's none, and, when
/// `editable`, Upload… and Clear, with why a file can't be one under them. Made for a grid's
/// cell. `name` says whose
/// icon it is, for screen readers. Returns the icon chosen, or `Some(None)` when it's cleared.
pub fn icon_field(
    ui: &mut Ui,
    id: Id,
    current: Option<&str>,
    editable: bool,
    name: &str,
) -> Option<Option<String>> {
    // Alone, what's shown sits in the middle of its row, as a grid's cells do.
    if !editable {
        match current {
            Some(uri) => {
                icon_preview(ui, uri, ICON_PREVIEW).on_hover_text(format!("Icon for {name}"));
            }
            None => {
                ui.label("—");
            }
        }
        return None;
    }
    let problem_id = id.with("icon-problem");
    let problem = ui.data(|d| d.get_temp::<String>(problem_id));
    let mut changed = None;
    let mut controls = |ui: &mut Ui| {
        if let Some(uri) = current {
            icon_preview(ui, uri, ICON_PREVIEW).on_hover_text(format!("Icon for {name}"));
        }
        let upload = crate::theme::row_button(ui, "Upload…")
            .on_hover_text("A PNG, JPEG, GIF, WebP, or SVG image");
        upload.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Upload icon for {name}"))
        });
        if upload.clicked() {
            match choose_icon() {
                Some(Ok(uri)) => {
                    changed = Some(Some(uri));
                    ui.data_mut(|d| d.remove::<String>(problem_id));
                }
                Some(Err(problem)) => {
                    ui.data_mut(|d| d.insert_temp(problem_id, problem));
                }
                None => {}
            }
        }
        if current.is_some() {
            let clear = crate::theme::row_button(ui, "Clear").on_hover_text("Remove the icon");
            clear.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::Role::Button,
                    true,
                    format!("Remove icon for {name}"),
                )
            });
            if clear.clicked() {
                changed = Some(None);
                ui.data_mut(|d| d.remove::<String>(problem_id));
            }
        }
    };
    match problem {
        Some(problem) => {
            ui.vertical(|ui| {
                ui.horizontal(&mut controls);
                ui.label(RichText::new(problem).color(error_color(ui)).small());
            });
        }
        // One cell, laid out as the grid's are.
        None => {
            ui.scope(&mut controls);
        }
    }
    changed
}

/// How many points across an icon is shown in a form.
const ICON_PREVIEW: f32 = 24.0;

/// An icon set by dropping an SVG file anywhere on the panel it's in: the icon, and Clear, or
/// what to do when there's none, with why a file can't be one under it. Returns the icon
/// dropped, or `Some(None)` when it's cleared.
pub fn svg_drop_field(
    ui: &mut Ui,
    id: Id,
    label: &str,
    current: Option<&str>,
) -> Option<Option<String>> {
    let problem_id = id.with("icon-problem");
    let mut changed = None;
    // The part of the panel that shows, above, beside, and below the field.
    let panel = ui.clip_rect();
    let (over, files) = ui.input(|i| {
        let over = i.pointer.latest_pos().is_some_and(|p| panel.contains(p));
        let hovering = over && !i.raw.hovered_files.is_empty();
        let dropped = over.then(|| i.raw.dropped_files.clone());
        (hovering, dropped.unwrap_or_default())
    });
    if let Some(file) = files.first() {
        match read_svg(file.as_ref()) {
            Ok(icon) => {
                changed = Some(Some(icon));
                ui.data_mut(|d| d.remove::<String>(problem_id));
            }
            Err(problem) => {
                ui.data_mut(|d| d.insert_temp(problem_id, problem));
            }
        }
    }
    field_label(ui, label, false);
    let colors = crate::theme::palette(ui);
    let frame = egui::Frame::new().inner_margin(8).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let Some(uri) = current else {
            // Wraps, so it never widens the panel.
            ui.label(RichText::new("Drop an .svg file here to set a custom icon").weak());
            return;
        };
        ui.horizontal(|ui| {
            // As tall as Clear, so the icon and its name are level with it.
            ui.set_min_height(28.0);
            icon_preview(ui, uri, DROP_PREVIEW);
            ui.label(RichText::new("Custom icon").weak());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let clear = crate::theme::row_button(ui, "Clear").on_hover_text("Remove the icon");
                if clear.clicked() {
                    changed = Some(None);
                    ui.data_mut(|d| d.remove::<String>(problem_id));
                }
            });
        });
    });
    let rect = frame.response.rect;
    let border = if over { colors.accent } else { colors.border };
    if over {
        ui.painter()
            .rect_filled(rect, 6.0, colors.accent.gamma_multiply(0.1));
    }
    ui.painter().extend(egui::Shape::dashed_line(
        &[
            rect.left_top(),
            rect.right_top(),
            rect.right_bottom(),
            rect.left_bottom(),
            rect.left_top(),
        ],
        egui::Stroke::new(1.0, border),
        4.0,
        3.0,
    ));
    if let Some(problem) = ui.data(|d| d.get_temp::<String>(problem_id)) {
        ui.label(RichText::new(problem).color(error_color(ui)).small());
    }
    changed
}

/// The SVG file dropped, as an icon, or why it can't be one.
fn read_svg(file: &dyn egui::DroppedFile) -> Result<String, String> {
    if !is_svg_name(&file.path().to_string_lossy()) {
        return Err("Only SVG files can be dropped as icons.".into());
    }
    let bytes = file
        .bytes()
        .map_err(|_| "That file couldn't be read.".to_owned())?;
    svg_icon(&String::from_utf8_lossy(&bytes))
}

/// How many points across a dropped icon is shown in its field.
const DROP_PREVIEW: f32 = 20.0;
