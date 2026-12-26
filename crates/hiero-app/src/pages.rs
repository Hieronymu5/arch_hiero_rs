//! The app's pages: the list of diagrams, the Add diagram form and a diagram's Settings, the editor
//! with its toolbar, and a diagram's history; and the dialogs over them.

use std::path::{Path, PathBuf};

use egui::{Align, Color32, Key, Layout, Modifiers, RichText, Ui};
use hiero_core::history::validate_version_description;
use hiero_core::model::{
    DiagramId, DiagramTypeId, LineWeight, validate_description, validate_name,
};
use hiero_editor::fonts;
use hiero_editor::theme::{
    CONTENT_INSET, accent_button, choice_button, danger_button, field_label, form_style,
    page_button, palette, row_button, set_accent_brightness, set_background_brightness,
};
use hiero_editor::widgets::{color_swatch, shown_color};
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

use about::{AboutChoice, about_dialog, logo_texture, version_button};
use grid::{GridLook, column_headers, expand_toggle, ruled_grid_with, sort_header};
#[allow(unused_imports, reason = "used by submodules and tests")]
pub(crate) use grid::{TREE_INDENT, TREE_TOGGLE, leaf_marker, ruled_grid, tree_toggle};
#[allow(
    unused_imports,
    reason = "crescent and steps_text used by pages::tests"
)]
use theme_picker::{BrightnessChange, brightness_picker, crescent, steps_text, theme_picker};
use view_controls::view_controls;
pub(crate) use view_controls::{CHEVRON, chevron, quiet_button};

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

mod about;
mod details;
mod editor_page;
mod grid;
mod history;
mod list;
mod theme_picker;
mod view_controls;

#[cfg(test)]
mod tests;
