//! The toolbar's formatting controls, shown while editing for what's selected, before the
//! downloads: an element's text alignment, font size, and colour, as its type offers them, and
//! an arrow's line style, with its type's dropdowns and toggles. Each is used at once, as one
//! undo step.

use std::collections::BTreeMap;

use egui::{Color32, RichText, Ui};
use hiero_core::arrow_path::Routing;
use hiero_core::model::{ArrowPayload, LineWeight};
use hiero_editor::DiagramEditor;
use hiero_editor::formatting::{ArrowMenu, ColorChoice, Format, Formatting, TextAlign};
use hiero_editor::theme::palette;
use hiero_editor::widgets::PreviewGroup;
use hiero_editor::widgets::shown_color;

use crate::pages::{CHEVRON, chevron, quiet_button};

/// The size of an icon button, and of the dropdowns' height.
const BUTTON: egui::Vec2 = egui::vec2(28.0, 24.0);
/// The gap between a group's buttons, and between groups, as the prototype's 0.125rem and
/// 0.375rem.
const GAP: f32 = 2.0;
const GROUP_GAP: f32 = 6.0;
/// The room either side of a dropdown's contents, and between them.
const DROPDOWN_PADDING: f32 = 6.0;
const DROPDOWN_GAP: f32 = 4.0;
/// The font size dropdown's text size, and a colour swatch's size.
const FONT: f32 = 13.0;
const SWATCH: f32 = 14.0;
/// The divider after the controls: its margins either side.
const DIVIDER_MARGIN: f32 = 2.0;

/// What the font size dropdown shows, such as "16 px".
fn size_text(size: u32) -> String {
    format!("{size} px")
}

fn font_size_width(ui: &Ui, size: u32) -> f32 {
    let text = ui
        .painter()
        .layout_no_wrap(
            size_text(size),
            egui::FontId::proportional(FONT),
            Color32::PLACEHOLDER,
        )
        .size()
        .x;
    2.0 * DROPDOWN_PADDING + text + DROPDOWN_GAP + CHEVRON
}

const COLOR_WIDTH: f32 = 2.0 * DROPDOWN_PADDING + SWATCH + DROPDOWN_GAP + CHEVRON;

/// How wide the controls for `formatting` are, with the divider after them; nothing when
/// there are none.
pub fn width(ui: &Ui, formatting: &Formatting) -> f32 {
    if formatting.is_empty() {
        return 0.0;
    }
    let element = &formatting.element;
    let three = 3.0 * BUTTON.x + 2.0 * GAP;
    let groups = [
        element.align.map(|_| three),
        formatting.routing.map(|_| three),
        element
            .font_size
            .as_ref()
            .map(|(size, _)| font_size_width(ui, *size)),
        element.color.as_ref().map(|_| COLOR_WIDTH),
        element.symbol.map(|_| BUTTON.x),
        formatting.arrow.bidirectional.map(|_| BUTTON.x),
        formatting.arrow.payload.map(|_| PAYLOAD_WIDTH),
    ];
    let shown: Vec<f32> = groups
        .into_iter()
        .flatten()
        .chain(formatting.arrow.menus.iter().map(|_| ARROW_MENU_WIDTH))
        .collect();
    // Each group, a gap after each (item spacing), the divider and its margins.
    shown.iter().sum::<f32>()
        + shown.len() as f32 * (GROUP_GAP + GAP)
        + 1.0
        + 2.0 * DIVIDER_MARGIN
        + GAP
}

/// Shows the controls for `formatting`, with a divider after them, using any clicked on
/// `editor`.
pub fn show(ui: &mut Ui, editor: &mut dyn DiagramEditor, formatting: &Formatting) {
    if formatting.is_empty() {
        return;
    }
    let mut used = None;
    let element = &formatting.element;
    if let Some(current) = element.align {
        for align in TextAlign::ALL {
            let button = quiet_button(
                ui,
                BUTTON,
                align.label(),
                true,
                Some(align == current),
                |p, c, col| align_icon(p, c, col, align),
            );
            if button.on_hover_text(align.label()).clicked() {
                used = Some(Format::Align(align));
            }
        }
        ui.add_space(GROUP_GAP);
    }
    // An arrow's own dropdowns and toggles, such as an ArchiMate relationship's kind or a
    // conceptual arrow's payload, before how it runs.
    for menu in &formatting.arrow.menus {
        if let Some(value) = arrow_menu(ui, menu) {
            used = Some(Format::ArrowMenu(menu.id, value));
        }
        ui.add_space(GROUP_GAP);
    }
    if let Some(on) = formatting.arrow.bidirectional {
        let button = quiet_button(ui, BUTTON, "Bi-directional", true, Some(on), |p, c, col| {
            lines(
                p,
                c,
                col,
                &[
                    &[(4.0, 10.0), (16.0, 10.0)],
                    &[(7.5, 6.5), (4.0, 10.0), (7.5, 13.5)],
                    &[(12.5, 6.5), (16.0, 10.0), (12.5, 13.5)],
                ],
            );
        });
        if button.on_hover_text("Bi-directional").clicked() {
            used = Some(Format::Bidirectional(!on));
        }
        ui.add_space(GROUP_GAP);
    }
    if let Some(current) = formatting.arrow.payload {
        if let Some(payload) = payload_menu(ui, current) {
            used = Some(Format::Payload(payload));
        }
        ui.add_space(GROUP_GAP);
    }
    if let Some(current) = formatting.routing {
        for routing in Routing::ALL {
            let name = format!("{} line", routing.label());
            let button = quiet_button(
                ui,
                BUTTON,
                &name,
                true,
                Some(routing == current),
                |p, c, col| routing_icon(p, c, col, routing),
            );
            if button.on_hover_text(routing.label()).clicked() {
                used = Some(Format::Routing(routing));
            }
        }
        ui.add_space(GROUP_GAP);
    }
    if let Some((current, options)) = &element.font_size {
        if let Some(size) = font_size_menu(ui, *current, options) {
            used = Some(Format::FontSize(size));
        }
        ui.add_space(GROUP_GAP);
    }
    if let Some((current, options)) = &element.color {
        if let Some(color) = color_menu(ui, current, options) {
            used = Some(Format::Color(color));
        }
        ui.add_space(GROUP_GAP);
    }
    if let Some((on, icon)) = element.symbol {
        let button = quiet_button(
            ui,
            BUTTON,
            "Display as symbol",
            true,
            Some(on),
            |p, c, col| symbol_icon(p, c, col, icon),
        );
        if button.on_hover_text("Display as symbol").clicked() {
            used = Some(Format::Symbol(!on));
        }
        ui.add_space(GROUP_GAP);
    }
    divider(ui);
    if let Some(format) = used {
        editor.apply_format(&format);
    }
}

/// An arrow dropdown's preview: its line shorter than the menu's, at the prototype's scale,
/// with its ends' shapes kept their size, so the button is narrow.
const ARROW_LENGTH: f64 = 28.0;
const ARROW_ZOOM: f32 = 36.0 / 44.0;
#[expect(clippy::cast_possible_truncation, reason = "28 units")]
const ARROW_PREVIEW: f32 = ARROW_LENGTH as f32 * ARROW_ZOOM;
const ARROW_MENU_WIDTH: f32 = 2.0 * DROPDOWN_PADDING + ARROW_PREVIEW + DROPDOWN_GAP + CHEVRON;

/// An arrow's dropdown, such as an ArchiMate relationship's kind: the arrow as it's drawn and
/// a chevron, listing the choices, each drawn small, under their headings. Returns the value
/// of the one chosen.
fn arrow_menu(ui: &mut Ui, menu: &ArrowMenu) -> Option<String> {
    let menu_id = egui::Id::unique("hiero-app.arrow-menu").with(menu.id);
    let open = egui::Popup::is_id_open(ui.ctx(), menu_id);
    let current = menu
        .options
        .iter()
        .find(|o| o.value == menu.value)
        .map_or(menu.value.as_str(), |o| o.label.as_str());
    let title = format!("{}: {current}", menu.title);
    let button = quiet_button(
        ui,
        egui::vec2(ARROW_MENU_WIDTH, BUTTON.y),
        &format!("{title}. Choose another"),
        true,
        Some(open),
        |p, c, col| {
            let left = c.x - ARROW_MENU_WIDTH / 2.0 + DROPDOWN_PADDING;
            hiero_editor::paint::paint_line_preview(
                p,
                egui::pos2(left, c.y),
                ARROW_ZOOM,
                ARROW_LENGTH,
                &menu.preview,
                col,
            );
            chevron(
                p,
                egui::pos2(left + ARROW_PREVIEW + DROPDOWN_GAP + CHEVRON / 2.0, c.y),
                col,
            );
        },
    )
    .on_hover_text(&title);
    // The choices under their headings, in order.
    let mut groups: Vec<PreviewGroup<'_, String>> = Vec::new();
    for option in &menu.options {
        let entry = (
            option.value.clone(),
            option.label.clone(),
            option.preview.clone(),
        );
        match groups.last_mut() {
            Some((group, entries)) if *group == option.group => entries.push(entry),
            _ => groups.push((option.group, vec![entry])),
        }
    }
    let mut chosen = None;
    egui::Popup::menu(&button)
        .id(menu_id)
        .align(egui::RectAlign::BOTTOM_START)
        .show(|ui| {
            if groups.len() == 1 {
                hiero_editor::widgets::menu_heading(ui, &menu.title);
            }
            // At least as wide as the prototype's 14rem.
            chosen = hiero_editor::widgets::preview_options(ui, &menu.value, &groups, 224.0);
        });
    chosen
}

const PAYLOAD_WIDTH: f32 = 2.0 * DROPDOWN_PADDING + ICON + DROPDOWN_GAP + CHEVRON;

/// A payload's icon on the prototype's 20-unit grid, `size` across, its top left at
/// `top_left`: an envelope, a page with its corner folded, or, for none, a paperclip on the
/// button and a crossed-out circle in the menu.
fn payload_icon(
    painter: &egui::Painter,
    top_left: egui::Pos2,
    size: f32,
    color: Color32,
    payload: ArrowPayload,
    in_menu: bool,
) {
    use hiero_core::geometry::{Point, Rect};
    use hiero_core::scene::{Node, Paint};
    let [r, g, b, _] = color.to_srgba_unmultiplied();
    let paint = Paint::stroke(format!("#{r:02x}{g:02x}{b:02x}"), 1.6);
    let path = |d: &str| Node::Path {
        d: d.to_owned(),
        paint: paint.clone(),
    };
    let nodes = match payload {
        ArrowPayload::Email => vec![
            Node::Rect {
                rect: Rect::new(2.5, 4.5, 15.0, 11.0),
                rx: 1.5,
                paint: paint.clone(),
            },
            path("M3 5.5 L10 10.75 L17 5.5"),
        ],
        ArrowPayload::File => vec![
            path("M5 2.5 H11.5 L15.5 6.5 V17.5 H5 Z"),
            path("M11.5 2.5 V6.5 H15.5"),
        ],
        ArrowPayload::None if in_menu => vec![
            Node::Circle {
                center: Point::new(10.0, 10.0),
                r: 6.5,
                paint: paint.clone(),
            },
            path("M5.5 14.5 L14.5 5.5"),
        ],
        ArrowPayload::None => vec![path(
            "M13.5 6.2 L7.8 11.9 A1.8 1.8 0 0 0 10.35 14.45 L16.45 8.35 \
             A3.2 3.2 0 0 0 11.95 3.85 L5.65 10.15 A4.6 4.6 0 0 0 12.15 16.65 L17.55 11.25",
        )],
    };
    hiero_editor::paint::paint_icon(painter, top_left, size / 20.0, &nodes);
}

/// The payload dropdown: what the arrow carries, shaded when it carries something, and a
/// chevron, listing None, E-mail, and File, each with its icon. The one chosen, if it's
/// another.
fn payload_menu(ui: &mut Ui, current: ArrowPayload) -> Option<ArrowPayload> {
    let menu_id = egui::Id::unique("hiero-app.payload-menu");
    let open = egui::Popup::is_id_open(ui.ctx(), menu_id);
    let title = format!("Payload: {}", current.label());
    let button = quiet_button(
        ui,
        egui::vec2(PAYLOAD_WIDTH, BUTTON.y),
        &format!("{title}. Choose another"),
        true,
        Some(open || !current.is_none()),
        |p, c, col| {
            let left = c.x - PAYLOAD_WIDTH / 2.0 + DROPDOWN_PADDING;
            payload_icon(
                p,
                egui::pos2(left, c.y - ICON / 2.0),
                ICON,
                col,
                current,
                false,
            );
            chevron(
                p,
                egui::pos2(left + ICON + DROPDOWN_GAP + CHEVRON / 2.0, c.y),
                col,
            );
        },
    )
    .on_hover_text(&title);
    let mut chosen = None;
    egui::Popup::menu(&button)
        .id(menu_id)
        .align(egui::RectAlign::BOTTOM_START)
        .show(|ui| {
            ui.set_min_width(152.0);
            hiero_editor::widgets::menu_heading(ui, "Payload");
            for payload in ArrowPayload::ALL {
                let is_current = payload == current;
                let text = menu_text(ui, is_current, &format!("      {}", payload.label()));
                let button = ui.button(text);
                // Its icon over the room left for it, after the tick.
                let color = if is_current {
                    palette(ui).accent
                } else {
                    ui.visuals().text_color()
                };
                let top_left = egui::pos2(button.rect.left() + 22.0, button.rect.center().y - 8.0);
                payload_icon(ui.painter(), top_left, 16.0, color, payload, true);
                if button.clicked() && !is_current {
                    chosen = Some(payload);
                }
            }
        });
    chosen
}

/// The diagram's own look, offered while editing with nothing selected: its line thickness,
/// and a conceptual diagram's colours, every one by key, to switch between its schemes.
#[derive(Debug, Clone, PartialEq)]
pub struct DiagramLook {
    pub line_weight: LineWeight,
    pub colors: Option<BTreeMap<String, String>>,
    /// Whether an ArchiMate diagram shows its elements' domain letters; None for another type.
    pub domain_letters: Option<bool>,
    /// Whether a conceptual diagram shows its entities' attributes, while one has any; None
    /// otherwise.
    pub entity_attributes: Option<bool>,
}

/// A change to the diagram's look from the toolbar.
#[derive(Debug, Clone, PartialEq)]
pub enum Restyle {
    LineWeight(LineWeight),
    /// Every colour, as a scheme sets them.
    Colors(BTreeMap<String, String>),
    /// An ArchiMate diagram's domain letters shown or hidden.
    DomainLetters(bool),
    /// A conceptual diagram's entities' attributes shown or hidden: for the diagram while it's
    /// edited, and only for now while it's viewed.
    EntityAttributes(bool),
}

/// A colour scheme dot's size, and how far along each next one is, overlapping the last.
const DOT: f32 = 14.0;
const DOT_STEP: f32 = 10.0;
const DOTS_WIDTH: f32 = DOT + 3.0 * DOT_STEP;
const SCHEME_WIDTH: f32 = 2.0 * DROPDOWN_PADDING + DOTS_WIDTH + DROPDOWN_GAP + CHEVRON;
const WEIGHT_WIDTH: f32 = 2.0 * DROPDOWN_PADDING + ICON + DROPDOWN_GAP + CHEVRON;

/// How wide the controls for `look` are, with the divider after them.
pub fn look_width(look: &DiagramLook) -> f32 {
    let scheme = if look.colors.is_some() {
        SCHEME_WIDTH + GROUP_GAP + GAP
    } else {
        0.0
    };
    let letters = if look.domain_letters.is_some() {
        BUTTON.x + GROUP_GAP + GAP
    } else {
        0.0
    };
    let attributes = if look.entity_attributes.is_some() {
        BUTTON.x + GROUP_GAP + GAP
    } else {
        0.0
    };
    scheme
        + letters
        + attributes
        + WEIGHT_WIDTH
        + GROUP_GAP
        + GAP
        + 1.0
        + 2.0 * DIVIDER_MARGIN
        + GAP
}

/// Shows the controls for `look`, a conceptual diagram's colour scheme, then the line
/// thickness, with a divider after them, returning what was chosen.
pub fn show_look(ui: &mut Ui, look: &DiagramLook) -> Option<Restyle> {
    let mut chosen = None;
    if let Some(colors) = &look.colors {
        if let Some(scheme) = scheme_menu(ui, colors) {
            chosen = Some(Restyle::Colors(scheme));
        }
        ui.add_space(GROUP_GAP);
    }
    if let Some(shown) = look.domain_letters {
        let button = quiet_button(
            ui,
            BUTTON,
            "Domain Letters",
            true,
            Some(shown),
            |p, c, col| {
                // A letter in a box's corner, as on an element.
                let r = egui::Rect::from_center_size(c, egui::vec2(16.0, 13.0));
                p.rect_stroke(
                    r,
                    1.0,
                    egui::Stroke::new(1.2, col),
                    egui::StrokeKind::Middle,
                );
                p.text(
                    r.left_top() + egui::vec2(2.0, 0.5),
                    egui::Align2::LEFT_TOP,
                    "B",
                    egui::FontId::proportional(8.5),
                    col,
                );
            },
        );
        if button
            .on_hover_text("Domain Letters: M, S, C, B, A, T, I in elements' corners")
            .clicked()
        {
            chosen = Some(Restyle::DomainLetters(!shown));
        }
        ui.add_space(GROUP_GAP);
    }
    if let Some(shown) = look.entity_attributes {
        if let Some(restyle) = entity_attributes_button(ui, shown) {
            chosen = Some(restyle);
        }
        ui.add_space(GROUP_GAP);
    }
    if let Some(weight) = line_weight_menu(ui, look.line_weight) {
        chosen = Some(Restyle::LineWeight(weight));
    }
    ui.add_space(GROUP_GAP);
    divider(ui);
    chosen
}

/// A divider between a group of controls and the downloads.
fn divider(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(1.0 + 2.0 * DIVIDER_MARGIN, BUTTON.y),
        egui::Sense::hover(),
    );
    ui.painter().vline(
        rect.center().x,
        egui::Rangef::new(rect.center().y - 10.0, rect.center().y + 10.0),
        egui::Stroke::new(1.0, palette(ui).border),
    );
}

/// A scheme's four key colours, each a dot overlapping the last, ringed in `ring`, from `left`.
fn scheme_dots(painter: &egui::Painter, left: f32, y: f32, colors: &[Color32], ring: Color32) {
    for (i, color) in colors.iter().enumerate() {
        #[expect(clippy::cast_precision_loss, reason = "four dots")]
        let center = egui::pos2(left + DOT / 2.0 + i as f32 * DOT_STEP, y);
        painter.circle(center, DOT / 2.0, *color, egui::Stroke::new(1.5, ring));
        painter.circle_stroke(
            center,
            DOT / 2.0 - 0.75,
            egui::Stroke::new(1.0, Color32::from_black_alpha(51)),
        );
    }
}

/// The colour scheme dropdown: the four key colours of the scheme the diagram is, and a
/// chevron, listing the schemes, each with its name and colours. Every colour of the one
/// chosen, unless it's the one already.
fn scheme_menu(ui: &mut Ui, colors: &BTreeMap<String, String>) -> Option<BTreeMap<String, String>> {
    use hiero_core::color_schemes::{DIAGRAM_COLOR_SCHEMES, SCHEME_KEY_COLORS, scheme_of};
    let menu_id = egui::Id::unique("hiero-app.color-scheme-menu");
    let open = egui::Popup::is_id_open(ui.ctx(), menu_id);
    let current = scheme_of(colors);
    let name = current.map_or("Custom", |s| s.name);
    let dots: Vec<Color32> = SCHEME_KEY_COLORS
        .iter()
        .map(|key| shown_color(ui, colors.get(*key).map_or("", String::as_str)))
        .collect();
    let ring = ui.visuals().panel_fill;
    let button = quiet_button(
        ui,
        egui::vec2(SCHEME_WIDTH, BUTTON.y),
        &format!("Color scheme: {name}. Choose another"),
        true,
        Some(open),
        |p, c, col| {
            let left = c.x - SCHEME_WIDTH / 2.0 + DROPDOWN_PADDING;
            scheme_dots(p, left, c.y, &dots, ring);
            chevron(
                p,
                egui::pos2(left + DOTS_WIDTH + DROPDOWN_GAP + CHEVRON / 2.0, c.y),
                col,
            );
        },
    )
    .on_hover_text(format!("Color scheme: {name}"));
    let mut chosen = None;
    egui::Popup::menu(&button)
        .id(menu_id)
        .align(egui::RectAlign::BOTTOM_END)
        .show(|ui| {
            // As wide as the prototype's 17rem, so long names wrap less.
            ui.set_min_width(272.0);
            hiero_editor::widgets::menu_heading(ui, "Color scheme");
            let ring = ui.visuals().window_fill;
            for scheme in &DIAGRAM_COLOR_SCHEMES {
                let is_current = current.is_some_and(|c| c.id == scheme.id);
                let button = ui.button(menu_text(ui, is_current, scheme.name));
                let keys: Vec<Color32> = scheme
                    .key_colors()
                    .iter()
                    .map(|c| shown_color(ui, c))
                    .collect();
                let left = button.rect.right() - DROPDOWN_PADDING - DOTS_WIDTH;
                scheme_dots(ui.painter(), left, button.rect.center().y, &keys, ring);
                if button.clicked() && !is_current {
                    chosen = Some(scheme.colors());
                }
            }
        });
    chosen
}

/// Three lines, thin to thick, down the icon.
fn line_weight_icon(painter: &egui::Painter, center: egui::Pos2, color: Color32) {
    let scale = ICON / 20.0;
    for (y, width) in [(5.0, 1.0), (10.0, 2.0), (15.0, 3.0)] {
        let at = |x: f32| center + egui::vec2(x - 10.0, y - 10.0) * scale;
        painter.line_segment([at(3.0), at(17.0)], egui::Stroke::new(width * scale, color));
    }
}

/// The line thickness dropdown: its icon and a chevron, listing Thin, Medium, and Thick, each
/// with a line that thick.
fn line_weight_menu(ui: &mut Ui, current: LineWeight) -> Option<LineWeight> {
    let menu_id = egui::Id::unique("hiero-app.line-weight-menu");
    let open = egui::Popup::is_id_open(ui.ctx(), menu_id);
    let button = quiet_button(
        ui,
        egui::vec2(WEIGHT_WIDTH, BUTTON.y),
        &format!("Line thickness: {}. Choose another", current.label()),
        true,
        Some(open),
        |p, c, col| {
            let left = c.x - WEIGHT_WIDTH / 2.0 + DROPDOWN_PADDING;
            line_weight_icon(p, egui::pos2(left + ICON / 2.0, c.y), col);
            chevron(
                p,
                egui::pos2(left + ICON + DROPDOWN_GAP + CHEVRON / 2.0, c.y),
                col,
            );
        },
    )
    .on_hover_text(format!("Line thickness: {}", current.label()));
    let mut chosen = None;
    egui::Popup::menu(&button)
        .id(menu_id)
        .align(egui::RectAlign::BOTTOM_END)
        .show(|ui| {
            ui.set_min_width(152.0);
            hiero_editor::widgets::menu_heading(ui, "Line thickness");
            for weight in LineWeight::ALL {
                let is_current = weight == current;
                let text = menu_text(ui, is_current, &format!("       {}", weight.label()));
                let button = ui.button(text);
                // A line that thick over the room left for it, after the tick.
                let color = if is_current {
                    palette(ui).accent
                } else {
                    ui.visuals().text_color()
                };
                let y = button.rect.center().y;
                let left = button.rect.left() + 22.0;
                #[expect(clippy::cast_possible_truncation, reason = "1 to 2 points")]
                let width = weight.width() as f32;
                ui.painter().line_segment(
                    [egui::pos2(left, y), egui::pos2(left + 16.0, y)],
                    egui::Stroke::new(width, color),
                );
                if button.clicked() && !is_current {
                    chosen = Some(weight);
                }
            }
        });
    chosen
}

/// The font size dropdown: the size and a chevron, listing the sizes to choose from.
fn font_size_menu(ui: &mut Ui, current: u32, options: &[(u32, String)]) -> Option<u32> {
    let menu_id = egui::Id::unique("hiero-app.font-size-menu");
    let open = egui::Popup::is_id_open(ui.ctx(), menu_id);
    let width = font_size_width(ui, current);
    let text = size_text(current);
    let button = quiet_button(
        ui,
        egui::vec2(width, BUTTON.y),
        &format!("Font size: {current} px. Choose another"),
        true,
        Some(open),
        |p, c, col| {
            let left = c.x - width / 2.0 + DROPDOWN_PADDING;
            let shown = p.text(
                egui::pos2(left, c.y),
                egui::Align2::LEFT_CENTER,
                &text,
                egui::FontId::proportional(FONT),
                col,
            );
            chevron(
                p,
                egui::pos2(shown.right() + DROPDOWN_GAP + CHEVRON / 2.0, c.y),
                col,
            );
        },
    )
    .on_hover_text("Font size");
    let mut chosen = None;
    egui::Popup::menu(&button)
        .id(menu_id)
        .align(egui::RectAlign::BOTTOM_END)
        .show(|ui| {
            hiero_editor::widgets::menu_heading(ui, "Font size");
            for (size, label) in options {
                if ui.button(menu_text(ui, *size == current, label)).clicked() {
                    chosen = Some(*size);
                }
            }
        });
    chosen.filter(|size| *size != current)
}

/// The colour dropdown: a swatch of the current colour and a chevron, listing the colours to
/// choose from, each with its swatch.
fn color_menu(ui: &mut Ui, current: &str, options: &[ColorChoice]) -> Option<String> {
    let menu_id = egui::Id::unique("hiero-app.color-menu");
    let open = egui::Popup::is_id_open(ui.ctx(), menu_id);
    let active = options
        .iter()
        .find(|o| o.value == current)
        .or(options.first())?;
    let (fill, border) = (
        shown_color(ui, &active.fill),
        shown_color(ui, &active.border),
    );
    let button = quiet_button(
        ui,
        egui::vec2(COLOR_WIDTH, BUTTON.y),
        &format!("Color: {}. Choose another", active.label),
        true,
        Some(open),
        |p, c, col| {
            let left = c.x - COLOR_WIDTH / 2.0 + DROPDOWN_PADDING;
            let swatch = egui::Rect::from_min_size(
                egui::pos2(left, c.y - SWATCH / 2.0),
                egui::Vec2::splat(SWATCH),
            );
            p.rect(
                swatch,
                4,
                fill,
                egui::Stroke::new(1.5, border),
                egui::StrokeKind::Inside,
            );
            chevron(
                p,
                egui::pos2(swatch.right() + DROPDOWN_GAP + CHEVRON / 2.0, c.y),
                col,
            );
        },
    )
    .on_hover_text("Color");
    let mut chosen = None;
    egui::Popup::menu(&button)
        .id(menu_id)
        .align(egui::RectAlign::BOTTOM_END)
        .show(|ui| {
            hiero_editor::widgets::menu_heading(ui, "Color");
            for option in options {
                let is_current = option.value == active.value;
                let clicked = ui
                    .horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let button = ui.button(menu_text(
                            ui,
                            is_current,
                            &format!("      {}", option.label),
                        ));
                        // The swatch over the room left for it, after the tick.
                        let at = button.rect.left_center() + egui::vec2(30.0, 0.0);
                        let swatch = egui::Rect::from_center_size(at, egui::Vec2::splat(SWATCH));
                        ui.painter().rect(
                            swatch,
                            4,
                            shown_color(ui, &option.fill),
                            egui::Stroke::new(1.5, shown_color(ui, &option.border)),
                            egui::StrokeKind::Inside,
                        );
                        button.clicked()
                    })
                    .inner;
                if clicked {
                    chosen = Some(option.value.clone());
                }
            }
        });
    chosen.filter(|c| c != current)
}

/// A menu item's text: ticked and in the accent when it's the current one.
fn menu_text(ui: &Ui, current: bool, label: &str) -> RichText {
    let text = RichText::new(format!("{}  {label}", if current { "✓" } else { "   " }));
    if current {
        text.color(palette(ui).accent).strong()
    } else {
        text
    }
}

/// The prototype's 18px icons are drawn on a 20-unit grid.
const ICON: f32 = 18.0;

/// Paints lines through `points` on the 20-unit grid, around `center`.
fn lines(painter: &egui::Painter, center: egui::Pos2, color: Color32, paths: &[&[(f32, f32)]]) {
    let scale = ICON / 20.0;
    let stroke = egui::Stroke::new(1.8 * scale, color);
    for path in paths {
        let points = path
            .iter()
            .map(|&(x, y)| center + egui::vec2(x - 10.0, y - 10.0) * scale)
            .collect();
        painter.add(egui::Shape::line(points, stroke));
    }
}

/// An ArchiMate kind's corner symbol, in the button's colour.
fn symbol_icon(
    painter: &egui::Painter,
    center: egui::Pos2,
    color: Color32,
    icon: hiero_core::archimate::ArchimateIcon,
) {
    let [r, g, b, _] = color.to_srgba_unmultiplied();
    let stroke = format!("#{r:02x}{g:02x}{b:02x}");
    let nodes = hiero_core::archimate::palette_icon(
        hiero_core::archimate::ArchimateShape::Square,
        Some(icon),
        "none",
        &stroke,
    );
    let zoom = ICON / 16.0;
    hiero_editor::paint::paint_icon(painter, center - egui::vec2(8.0, 8.0) * zoom, zoom, &nodes);
}

/// Three lines, lined up on the left, the middle, or the right.
fn align_icon(painter: &egui::Painter, center: egui::Pos2, color: Color32, align: TextAlign) {
    let rows: [(f32, f32); 3] = match align {
        TextAlign::Left => [(3.0, 17.0), (3.0, 12.0), (3.0, 15.0)],
        TextAlign::Center => [(3.0, 17.0), (5.5, 14.5), (4.0, 16.0)],
        TextAlign::Right => [(3.0, 17.0), (8.0, 17.0), (5.0, 17.0)],
    };
    let [a, b, c] = rows;
    lines(
        painter,
        center,
        color,
        &[
            &[(a.0, 5.0), (a.1, 5.0)],
            &[(b.0, 10.0), (b.1, 10.0)],
            &[(c.0, 15.0), (c.1, 15.0)],
        ],
    );
}

/// An arrow drawn straight, elbowed, or curved, up to the right.
fn routing_icon(painter: &egui::Painter, center: egui::Pos2, color: Color32, routing: Routing) {
    let head: &[(f32, f32)] = &[(13.5, 2.0), (16.5, 4.5), (13.5, 7.0)];
    match routing {
        Routing::Straight => lines(
            painter,
            center,
            color,
            &[
                &[(3.5, 16.5), (16.0, 4.0)],
                &[(11.0, 4.0), (16.0, 4.0), (16.0, 9.0)],
            ],
        ),
        Routing::Elbow => lines(
            painter,
            center,
            color,
            &[
                &[
                    (3.5, 15.5),
                    (8.5, 15.5),
                    (9.56, 15.06),
                    (10.0, 14.0),
                    (10.0, 6.0),
                    (10.44, 4.94),
                    (11.5, 4.5),
                    (16.5, 4.5),
                ],
                head,
            ],
        ),
        Routing::Curved => {
            // The cubic curve from (3.5, 15.5) through (9.5, 15.5) and (10.5, 4.5) to (16.5, 4.5).
            let curve: Vec<(f32, f32)> = (0..=16)
                .map(|i| {
                    let t = i as f32 / 16.0;
                    let u = 1.0 - t;
                    let mix = |a: f32, b: f32, c: f32, d: f32| {
                        u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d
                    };
                    (mix(3.5, 9.5, 10.5, 16.5), mix(15.5, 15.5, 4.5, 4.5))
                })
                .collect();
            lines(painter, center, color, &[&curve, head]);
        }
    }
}

/// The Entity Attributes button, shaded while they're shown: a box with a line under its
/// name and two rows, as an entity showing them. Returns the change when it's clicked.
pub fn entity_attributes_button(ui: &mut Ui, shown: bool) -> Option<Restyle> {
    let button = quiet_button(
        ui,
        BUTTON,
        "Entity Attributes",
        true,
        Some(shown),
        |p, c, col| {
            // The prototype's 20 × 20 icon, at 18 points.
            let at = |x: f32, y: f32| c + egui::vec2((x - 10.0) * 0.9, (y - 10.0) * 0.9);
            let outline = egui::Rect::from_min_max(at(2.5, 3.0), at(17.5, 17.0));
            p.rect_stroke(
                outline,
                1.8,
                egui::Stroke::new(1.4, col),
                egui::StrokeKind::Middle,
            );
            let thin = egui::Stroke::new(1.2, col);
            p.line_segment([at(2.5, 7.5), at(17.5, 7.5)], thin);
            p.line_segment([at(5.5, 10.75), at(14.5, 10.75)], thin);
            p.line_segment([at(5.5, 13.75), at(12.0, 13.75)], thin);
        },
    );
    button
        .on_hover_text("Entity Attributes: show or hide the attributes inside entities")
        .clicked()
        .then_some(Restyle::EntityAttributes(!shown))
}
