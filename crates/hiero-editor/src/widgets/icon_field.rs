//! An icon chosen from a file, and shown.

use egui::{Id, RichText, Ui};

use super::error_color;

/// The longest an icon's data URI can be.
pub const ICON_MAX: usize = 60_000;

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
