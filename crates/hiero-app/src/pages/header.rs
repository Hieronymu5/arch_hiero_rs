//! The header across the top of every page: the logo, the page's title, the theme and
//! brightness pickers, and on macOS the window's title bar.

use egui::{Align, Color32, Layout, RichText, Ui};
use hiero_core::model::DiagramId;
use hiero_editor::fonts;
use hiero_editor::theme::{CONTENT_INSET, set_accent_brightness, set_background_brightness};
use hiero_store::Status;

use super::about::logo_texture;
use super::status_tone;
use super::theme_picker::{BrightnessChange, brightness_picker, theme_picker};
use crate::app::{App, Page};
use crate::brand::{
    HEADER_RULE_WIDTH, HeaderColors, PillColors, TypeTone, type_pill, type_pill_in_line,
};
use crate::trail::{NAME_MAX, abbreviate, trail};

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

/// The gap kept between the title and the controls on the right.
const CONTROLS_GAP: f32 = 16.0;
/// How wide the controls are taken to be before they're first drawn.
const CONTROLS_WIDTH: f32 = 260.0;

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

/// The header's visuals: the dark theme's, with its own background and text colours.
fn header_visuals(ctx: &egui::Context, header: &HeaderColors) -> egui::Visuals {
    let mut visuals = ctx.style_of(egui::Theme::Dark).visuals.clone();
    visuals.panel_fill = header.background;
    visuals.widgets.noninteractive.fg_stroke.color = header.text;
    visuals.widgets.inactive.fg_stroke.color = header.text;
    visuals.widgets.active.fg_stroke.color = header.text;
    visuals.weak_text_color = Some(header.text_muted);
    visuals.hyperlink_color = header.accent;
    visuals
}

/// The logo, at the start of the header's row, a link to the list of diagrams.
fn logo(ui: &mut Ui) -> egui::Response {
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
        egui::WidgetInfo::labeled(egui::Role::Link, true, "ArchHiero, go to diagrams")
    });
    logo
}

/// Paints the header's ground over `rect`: a faint grid in burnt orange, brighter or darker with
/// the foreground's brightness, in the place `behind` kept for it under what's in the header,
/// and the orange rule along its bottom.
fn paint_ground(
    painter: &egui::Painter,
    rect: egui::Rect,
    behind: egui::layers::ShapeIdx,
    dark: bool,
) {
    let foregrounds = hiero_editor::theme::foregrounds(painter.ctx());
    let foreground = if dark { foregrounds.1 } else { foregrounds.0 };
    let line = crate::brand::grid::line_color(dark, &foreground);
    let dot = crate::brand::grid::dot_color(dark, line);
    painter.set(
        behind,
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

/// The slash between the names in the title.
fn slash(ui: &mut Ui) {
    ui.label(RichText::new("/").size(TITLE_SIZE).weak());
}

/// `text` on one line, cut short when there isn't room, with all of it, `full`, in a tooltip
/// then. egui's own tooltip for a cut label keeps the header's light text colour, which is hard
/// to read on the light theme's tooltips.
fn cut_short(ui: &mut Ui, text: RichText, full: &str) {
    let whole = egui::WidgetText::from(text.clone()).into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        f32::INFINITY,
        egui::TextStyle::Body,
    );
    let is_cut = whole.size().x > ui.available_width();
    let label = ui.add(
        egui::Label::new(text)
            .truncate()
            .show_tooltip_when_elided(false),
    );
    if is_cut {
        label.on_hover_text(full);
    }
}

/// Where the width of the controls on the right is kept from the last frame, for the title
/// before them to leave room.
fn controls_width_id() -> egui::Id {
    egui::Id::unique("header-controls-width")
}

/// What's in the title's place in the header.
struct Title {
    /// The diagrams the open one was reached through, which come before its name, from the list
    /// on: "Diagrams / Sales / Payments".
    path: Vec<(Jump, String)>,
    /// The page's own name.
    name: String,
    /// What of the diagram is being edited, such as a C4 model's view, after its name.
    section: Option<String>,
    /// The diagram's status, whose version tag goes next to its name.
    status: Option<Status>,
    description: Option<String>,
}

/// Where a name before the title goes to.
#[derive(Clone, Copy)]
enum Jump {
    /// The list of diagrams.
    List,
    /// The page this far back.
    Back(usize),
}

impl Title {
    /// The names, each cut short when there isn't room. Returns where a clicked one goes.
    fn names(&self, ui: &mut Ui) -> Option<Jump> {
        let mut jump = None;
        let strong = |ui: &Ui, text: &str| {
            RichText::new(text)
                .font(fonts::bold(TITLE_SIZE))
                .color(ui.visuals().strong_text_color())
        };
        for (to, name) in &self.path {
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
                jump = Some(*to);
            }
            slash(ui);
        }
        cut_short(ui, strong(ui, &self.name), &self.name);
        if let Some(section) = &self.section {
            slash(ui);
            cut_short(ui, strong(ui, section), section);
        }
        jump
    }

    /// The names on one line, with the status after them in the colours `tone` gives it, and
    /// the description under it.
    fn show(&self, ui: &mut Ui, tone: impl Fn(Status) -> PillColors) -> Option<Jump> {
        // No gap between the lines, so both fit in the row.
        ui.spacing_mut().item_spacing.y = 0.0;
        // A title alone is centred in the row; one with a description fills it, the
        // description under the title.
        let description = self.description.as_ref().filter(|d| !d.is_empty());
        ui.add_space(if description.is_none() {
            TITLE_ALONE_DROP
        } else {
            -TITLE_RAISE
        });
        let jump = ui
            .horizontal(|ui| {
                // Leave room for the badge, about 90 points wide.
                let badge_room = if self.status.is_some() { 90.0 } else { 0.0 };
                let jump = ui
                    .scope(|ui| {
                        ui.set_max_width(ui.available_width() - badge_room);
                        ui.spacing_mut().item_spacing.x = 6.0;
                        self.names(ui)
                    })
                    .inner;
                if let Some(status) = self.status {
                    // Drawn as the type on the right of the header is, but no taller than the
                    // title, so the header keeps its height.
                    let line = ui.min_rect().height();
                    type_pill_in_line(
                        ui,
                        &status.label(),
                        tone(status),
                        egui::vec2(9.0, 2.0),
                        hiero_core::text::Weight::Bold,
                        line,
                    );
                }
                jump
            })
            .inner;
        if let Some(description) = description {
            ui.add_space(DESCRIPTION_GAP);
            let text = RichText::new(description).size(DESCRIPTION_SIZE).weak();
            cut_short(ui, text, description);
        }
        jump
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

    /// What the title shows, on a page that has one.
    fn title(&self) -> Option<Title> {
        let (name, description) = self.page_heading()?;
        let mut shown = Title {
            path: Vec::new(),
            name,
            section: None,
            status: None,
            description,
        };
        if let Page::Editor(id) | Page::History(id) = &self.page {
            shown.status = self.status_of(id);
        }
        if let Page::Editor(id) = &self.page {
            shown.path.push((Jump::List, "Diagrams".to_owned()));
            for (at, id) in trail(&self.back, id) {
                let name = self
                    .list
                    .iter()
                    .find(|s| s.meta.id == id)
                    .map_or_else(|| "Diagram".to_owned(), |s| s.meta.name.clone());
                shown.path.push((Jump::Back(at), name));
            }
            shown.section = self.open.as_ref().and_then(|o| o.editor.section_title());
        }
        Some(shown)
    }

    /// The header across the top: navy in both themes, with an orange rule under it, as the
    /// prototype's brand header. Its logo and text are light, and its links take the accent's
    /// dark-theme shade, which reads on it.
    pub fn top_bar(&mut self, ui: &mut Ui) {
        let dark = ui.visuals().dark_mode;
        let header = HeaderColors::new(dark, hiero_editor::theme::accent_shades(ui.ctx()).1);
        // The page's own look, for the pickers' menus.
        let page_visuals = ui.visuals().clone();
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
                *ui.visuals_mut() = header_visuals(ui.ctx(), &header);
                // The window's title bar is the header's, on macOS: dragging its empty parts
                // moves the window, and double-clicking them zooms it. Under everything in it,
                // which takes clicks first.
                #[cfg(target_os = "macos")]
                title_bar(ui);
                // The faint grid behind what's in it, once that's laid out.
                let behind = ui.painter().add(egui::Shape::Noop);
                ui.horizontal(|ui| {
                    ui.set_min_height(HEADER_ROW);
                    let logo = logo(ui);
                    if logo.clicked() {
                        self.go_to_list();
                    }
                    if let Some(title) = self.title() {
                        self.title_ui(ui, &title, &header, dark);
                    }
                    self.header_controls(ui, logo.rect, page_visuals, &header, dark);
                });
                behind
            });
        let rect = shown.response.rect;
        let painter = ui
            .ctx()
            .layer_painter(shown.response.layer_id)
            .with_clip_rect(rect);
        paint_ground(&painter, rect, shown.inner, dark);
    }

    /// A divider after the logo, then the page's title.
    fn title_ui(&mut self, ui: &mut Ui, title: &Title, header: &HeaderColors, dark: bool) {
        ui.add_space(DIVIDER_GAP - ui.spacing().item_spacing.x);
        let (line, _) =
            ui.allocate_exact_size(egui::vec2(1.0, DIVIDER_HEIGHT), egui::Sense::hover());
        ui.painter().rect_filled(line, 0.0, header.control_border);
        ui.add_space(DIVIDER_GAP - ui.spacing().item_spacing.x);
        let controls = ui
            .data(|d| d.get_temp(controls_width_id()))
            .unwrap_or(CONTROLS_WIDTH);
        let room = (ui.available_width() - controls - CONTROLS_GAP).max(120.0);
        let brightness = self.accent_brightness.of(dark);
        let jump = ui
            .allocate_ui(egui::vec2(room, HEADER_ROW), |ui| {
                ui.vertical(|ui| {
                    title.show(ui, |status| status_tone(status).on_header(dark, brightness))
                })
                .inner
            })
            .inner;
        match jump {
            Some(Jump::Back(at)) => self.go_back_to(at),
            Some(Jump::List) => self.go_to_list(),
            None => {}
        }
    }

    /// At the end of the bar, level with the logo, `place`: the theme picker, then the
    /// brightness picker, in the header's colours, their menus in the page's; and beside them
    /// the diagram's type.
    fn header_controls(
        &mut self,
        ui: &mut Ui,
        place: egui::Rect,
        page_visuals: egui::Visuals,
        header: &HeaderColors,
        dark: bool,
    ) {
        let row = ui.available_rect_before_wrap();
        let builder = egui::UiBuilder::new()
            .max_rect(egui::Rect::from_x_y_ranges(row.x_range(), place.y_range()))
            .layout(Layout::right_to_left(Align::Center));
        let drawn = ui.scope_builder(builder, |ui| {
            let header_visuals = std::mem::replace(ui.visuals_mut(), page_visuals);
            match brightness_picker(
                ui,
                self.accent_brightness,
                self.background_brightness,
                header,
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
            if let Some(theme) = theme_picker(ui, self.theme, header) {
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
        // The title before them left room for the width they had: lay the header out again when
        // that changed, such as on opening a diagram of another type.
        let width = drawn.response.rect.width();
        let before: Option<f32> = ui.data(|d| d.get_temp(controls_width_id()));
        if before.is_none_or(|before| (before - width).abs() > 0.5) {
            ui.data_mut(|d| d.insert_temp(controls_width_id(), width));
            ui.ctx()
                .request_discard("the header's controls changed width");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How many times `text` is drawn in full while the pointer rests on it, cut to `width`.
    fn times_shown_on_hover(text: &str, width: f32) -> usize {
        fn count(shape: &egui::Shape, text: &str) -> usize {
            match shape {
                egui::Shape::Text(t) => usize::from(t.galley.text() == text && !t.galley.elided),
                egui::Shape::Vec(shapes) => shapes.iter().map(|s| count(s, text)).sum(),
                _ => 0,
            }
        }
        let ctx = egui::Context::default();
        let mut shown = 0;
        for frame in 0..20 {
            let mut input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1000.0, 600.0),
                )),
                time: Some(f64::from(frame) * 0.2),
                ..Default::default()
            };
            if frame == 1 {
                input
                    .events
                    .push(egui::Event::PointerMoved(egui::pos2(20.0, 6.0)));
            }
            let mut output = ctx.run_ui(input, |ui| {
                ui.set_max_width(width);
                cut_short(ui, RichText::new(text), text);
            });
            output.textures_delta.clear();
            shown = output.shapes.iter().map(|s| count(&s.shape, text)).sum();
        }
        shown
    }

    #[test]
    fn a_cut_text_shows_in_one_tooltip_and_a_whole_one_in_none() {
        let text = "Who uses the app, its modules, and what it stores";
        assert_eq!(times_shown_on_hover(text, 100.0), 1, "only the tooltip");
        assert_eq!(times_shown_on_hover(text, 900.0), 1, "only the label");
    }
}
