//! The version button, the About dialog, and the bundled Arch Hiero logo.

use egui::{Align, Color32, Layout, RichText, Ui};
use hiero_editor::editor::{grid_mode, panels};
use hiero_editor::fonts;
use hiero_editor::theme::{danger_button, page_button, palette};

use super::error_text;
use crate::app::App;
use crate::format::date;
use crate::zoom_memory;

/// The version and build date, at 12pt and muted, as a button: in the accent and underlined
/// while hovered.
pub(super) fn version_button(ui: &mut Ui) -> egui::Response {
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
pub(super) enum AboutChoice {
    Stay,
    Close,
    Clear,
}

/// The About dialog: the version and build date, the settings in use, and what's kept on this
/// computer, the files listed with Show Details; then Clear All Data, which asks to be sure,
/// and Close.
pub(super) fn about_dialog(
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
pub(super) fn logo_texture(ctx: &egui::Context) -> egui::TextureHandle {
    let id = egui::Id::unique("hiero-app.logo");
    if let Some(texture) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return texture;
    }
    let image = image::load_from_memory(include_bytes!("../../assets/logo.png"))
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
