//! The top bar's theme and brightness pickers, and their icons.

use egui::{Color32, Key, Ui};
use hiero_editor::theme::{BRIGHTNESS_STEPS, Brightness, palette};

use crate::brand::HeaderColors;

/// How tall the theme and brightness pickers on the right are, and how big their icons are.
const HEADER_CONTROL: f32 = 28.0;
const HEADER_ICON: f32 = 15.0;

/// The prototype's theme picker: a monitor, a sun, and a moon in a bordered group, on the
/// header's colours, with the chosen one filled with its accent. Returns the theme clicked, if
/// any.
pub(super) fn theme_picker(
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
pub(super) fn brightness_picker(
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
pub(super) enum BrightnessChange {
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
pub(super) fn steps_text(steps: i8) -> String {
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
pub(super) fn crescent(center: egui::Pos2, scale: f32) -> [Vec<egui::Pos2>; 2] {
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
