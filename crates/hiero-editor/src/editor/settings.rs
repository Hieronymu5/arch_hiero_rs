//! Persisted editor preferences (`GridMode`, `Panels`), diagram requests/changes, the
//! diagram details form, and sidebar/canvas chrome helpers.

use std::collections::BTreeMap;

use egui::{Color32, Id, RichText, Ui};
use hiero_core::icon_packs::IconPack;
use hiero_core::model::{DiagramId, ElementId};
use hiero_core::stored::StoredContent;

use crate::widgets::{self, text_field};

/// Something about the diagrams elements open that the editor asks the app to do.
#[derive(Debug, Clone, PartialEq)]
pub enum DiagramRequest {
    /// Create a diagram for the element to open, named after it.
    Add { element: ElementId, name: String },
    /// Open a diagram, to view or to edit.
    Open { diagram: DiagramId, viewing: bool },
    /// Open the diagram's Settings on its Tags, where tags are added, renamed, and deleted.
    EditTags,
}

/// A change the editor made, for the app to save and add to the undo history.
#[derive(Debug, Clone)]
pub struct Change {
    /// The content before the change.
    pub before: StoredContent,
    /// Changes with the same group in a row are undone together, such as typing in a field.
    pub group: Option<String>,
    /// For an editor that keeps the diagram's own fields, such as a C4 model's workspace: the
    /// fields before the change. None when they didn't change.
    pub fields: Option<BTreeMap<String, serde_json::Value>>,
}

/// The diagram's name, description, and icon packs as changed in its properties, with nothing
/// selected: what they are now, and the field changed, so typing in one is undone in one step.
#[derive(Debug, Clone, PartialEq)]
pub struct DetailsEdit {
    pub name: String,
    pub description: Option<String>,
    /// The icon packs ticked, when it was those that changed.
    pub icon_packs: Option<Vec<IconPack>>,
    pub group: String,
}

/// The diagram's Name and Description, shown in its properties while editing with nothing
/// selected, typed into at once as Settings' are; what's typed while it isn't valid stays in
/// the field, saying why, and isn't used. `packs` are the icon packs it has, for a type that can
/// have them, to tick others. `salt` keeps the fields apart from others.
pub fn diagram_details_form(
    ui: &mut Ui,
    salt: Id,
    name: &str,
    description: Option<&str>,
    packs: Option<&[IconPack]>,
) -> Option<DetailsEdit> {
    use hiero_core::model::{validate_description, validate_name};
    ui.label(RichText::new("Diagram").weak());
    let name_id = salt.with("diagram-name");
    let description_id = salt.with("diagram-description");
    // A field not being typed in shows the diagram as it is, such as after an undo.
    for id in [name_id, description_id] {
        if !ui.memory(|m| m.has_focus(id.with("edit"))) {
            widgets::reset_field(ui, id);
        }
    }
    let mut edit = None;
    if let Some(typed) = text_field(ui, name_id, "Name", name, false, |t| {
        validate_name(t).map_err(str::to_owned)
    }) {
        edit = Some(DetailsEdit {
            name: typed.trim().to_owned(),
            description: description.map(str::to_owned),
            icon_packs: None,
            group: "diagram-name".into(),
        });
    }
    let current = description.unwrap_or_default();
    if let Some(typed) = text_field(ui, description_id, "Description", current, true, |t| {
        validate_description(t).map_err(str::to_owned)
    }) {
        edit = Some(DetailsEdit {
            name: name.to_owned(),
            description: Some(typed.trim().to_owned()).filter(|d| !d.is_empty()),
            icon_packs: None,
            group: "diagram-description".into(),
        });
    }
    if let Some(packs) = packs {
        let mut ticked = packs.to_vec();
        widgets::label(ui, "Icon packs", false);
        if widgets::icon_packs_field(ui, &mut ticked) {
            let ids: Vec<&str> = ticked.iter().map(|p| p.id()).collect();
            edit = Some(DetailsEdit {
                name: name.to_owned(),
                description: description.map(str::to_owned),
                // Each tick is undone by itself.
                group: format!("diagram-icon-packs:{}", ids.join(",")),
                icon_packs: Some(ticked),
            });
        }
    }
    edit.filter(|e| {
        e.name != name || e.description.as_deref() != description || e.icon_packs.is_some()
    })
}

/// What's on the editing sidebar, kept in from its right edge as from its left, where the
/// sidebar itself has no margin, so a scroll bar runs in that gap rather than over the fields.
/// A page drawing the properties in the slot [`super::Editor::ui_beside`] gives it uses this too.
pub fn sidebar_content<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .inner_margin(egui::Margin {
            right: crate::theme::CONTENT_INSET + 8,
            ..Default::default()
        })
        .show(ui, add)
        .inner
}

/// The padlock beside the sidebar's tabs, as the prototype's 1.75rem button: closed and shaded
/// while `locked`, so selecting doesn't turn the tabs.
pub(super) fn lock_button(ui: &mut Ui, locked: bool) -> egui::Response {
    let (label, hint) = if locked {
        (
            "Sidebar tab locked \u{2014} click to allow auto-switching",
            "Tab locked: stays on the current tab when selecting elements (click to unlock)",
        )
    } else {
        (
            "Sidebar tab unlocked \u{2014} click to lock current tab",
            "Auto-switch tabs when selecting elements (click to lock current tab)",
        )
    };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, locked, label));
    let colors = crate::theme::palette(ui);
    let painter = ui.painter();
    let color = if response.hovered() || locked {
        painter.rect_filled(
            rect,
            egui::CornerRadius::same(8),
            colors.accent.gamma_multiply(0.12),
        );
        colors.accent
    } else {
        colors.text_muted
    };
    if response.has_focus() {
        painter.rect_stroke(
            rect,
            egui::CornerRadius::same(8),
            egui::Stroke::new(2.0, colors.accent),
            egui::StrokeKind::Inside,
        );
    }
    lock_icon(painter, rect.center(), color, locked);
    response.on_hover_text(hint)
}

/// Paints the prototype's 16px padlock: its shackle closed into the body, or swung open.
fn lock_icon(painter: &egui::Painter, center: egui::Pos2, color: egui::Color32, closed: bool) {
    let at = |x: f32, y: f32| center + egui::vec2(x - 8.0, y - 8.0);
    let stroke = egui::Stroke::new(1.5, color);
    painter.rect_stroke(
        egui::Rect::from_min_max(at(3.5, 7.75), at(12.5, 14.0)),
        1.5,
        stroke,
        egui::StrokeKind::Middle,
    );
    // The shackle rises from the body's left, over an arc of radius 2.5: back down into the
    // body when closed, or ending short, up and to the right, when open.
    let (top, end) = if closed {
        (5.0, std::f32::consts::TAU)
    } else {
        (4.75, 334.1_f32.to_radians())
    };
    let start = std::f32::consts::PI;
    let steps = 12;
    let mut points = vec![at(5.5, 7.75)];
    for i in 0..=steps {
        #[expect(clippy::cast_precision_loss, reason = "a dozen steps")]
        let angle = start + (end - start) * i as f32 / steps as f32;
        points.push(at(8.0 + 2.5 * angle.cos(), top + 2.5 * angle.sin()));
    }
    if closed {
        points.push(at(10.5, 7.75));
    }
    painter.add(egui::Shape::line(points, stroke));
}

/// The zoom, as a percentage, at or below which the diagram is shown zoomed out, where a type
/// may draw it simpler, as C4 draws it compact (see [`hiero_core::engine::Engine::set_zoomed_out`]).
pub const ZOOMED_OUT_PERCENT: u32 = 50;

/// How big a palette entry's symbol is, square.
pub(super) const PALETTE_ICON: f32 = 16.0;

/// Whether the canvas is dark: it follows the app's theme. Exports stay light.
pub(super) fn dark_canvas(ctx: &egui::Context) -> bool {
    ctx.theme() == egui::Theme::Dark
}

/// The paper's colour, and the colour of the canvas around it.
pub(super) fn paper_colors(dark: bool) -> (Color32, Color32) {
    if dark {
        let [r, g, b] = hiero_core::dark::PAPER;
        // A little darker than the paper, as the light theme's grey is.
        (Color32::from_rgb(r, g, b), Color32::from_gray(0x0a))
    } else {
        (Color32::WHITE, Color32::from_gray(232))
    }
}

/// How the canvas's grid is drawn while editing: one setting for every diagram, kept between
/// runs. Elements snap to the grid however it's drawn.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum GridMode {
    None,
    #[default]
    Dots,
    Lines,
}

impl GridMode {
    /// The mode the Grid button goes to next: dots, then lines, then none, then dots.
    pub fn next(self) -> Self {
        match self {
            Self::None => Self::Dots,
            Self::Dots => Self::Lines,
            Self::Lines => Self::None,
        }
    }

    /// Its name, such as "Dots".
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Dots => "Dots",
            Self::Lines => "Lines",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Dots => "dots",
            Self::Lines => "lines",
        }
    }
}

/// Where the grid's mode is kept, and where whether it was shown was kept before it had modes.
fn grid_mode_id() -> Id {
    Id::unique("hiero-editor.grid-mode")
}

pub(super) fn grid_shown_id() -> Id {
    Id::unique("hiero-editor.show-grid")
}

/// How the grid is drawn: as last chosen, or none if it was hidden before it had modes, or
/// dots.
pub fn grid_mode(ctx: &egui::Context) -> GridMode {
    ctx.data_mut(|d| {
        match d.get_persisted::<String>(grid_mode_id()).as_deref() {
            Some("none") => Some(GridMode::None),
            Some("lines") => Some(GridMode::Lines),
            Some(_) => Some(GridMode::Dots),
            None => None,
        }
        .or_else(|| {
            (d.get_persisted::<bool>(grid_shown_id()) == Some(false)).then_some(GridMode::None)
        })
        .unwrap_or_default()
    })
}

/// Draws the grid as `mode`, for every diagram.
pub fn set_grid_mode(ctx: &egui::Context, mode: GridMode) {
    ctx.data_mut(|d| {
        d.insert_persisted(grid_mode_id(), mode.key().to_owned());
        d.remove::<bool>(grid_shown_id());
    });
}

/// How the Elements and Properties show while editing: one setting for every diagram, kept
/// between runs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Panels {
    /// The Elements always on the left and the Properties always on the right, with no tabs;
    /// otherwise on two tabs of the sidebar.
    pub docked: bool,
    /// On tabs, staying on the one chosen whatever is selected; otherwise turning to the
    /// Properties when something is selected and back to the Elements when nothing is.
    pub locked: bool,
}

impl Panels {
    /// Its name, as the About dialog lists it, such as "Docked right".
    pub fn label(self) -> &'static str {
        if self.docked {
            "Docked right"
        } else if self.locked {
            "Tabbed (locked)"
        } else {
            "Tabbed (auto-switch)"
        }
    }
}

fn panels_docked_id() -> Id {
    Id::unique("hiero-editor.properties-docked")
}

fn side_tab_locked_id() -> Id {
    Id::unique("hiero-editor.side-tab-locked")
}

/// Where the three layouts the Properties panel button once went through were kept.
pub(super) fn legacy_panel_mode_id() -> Id {
    Id::unique("hiero-editor.properties-panel")
}

/// How the Elements and Properties show: as last chosen, or tabbed, turning by themselves.
pub fn panels(ctx: &egui::Context) -> Panels {
    ctx.data_mut(|d| {
        let legacy = d.get_persisted::<String>(legacy_panel_mode_id());
        Panels {
            docked: d
                .get_persisted::<bool>(panels_docked_id())
                .unwrap_or(legacy.as_deref() == Some("docked")),
            locked: d
                .get_persisted::<bool>(side_tab_locked_id())
                .unwrap_or(legacy.as_deref() == Some("tabbed-manual")),
        }
    })
}

/// Shows the Elements and Properties as `panels`, for every diagram.
pub fn set_panels(ctx: &egui::Context, panels: Panels) {
    ctx.data_mut(|d| {
        d.insert_persisted(panels_docked_id(), panels.docked);
        d.insert_persisted(side_tab_locked_id(), panels.locked);
        d.remove::<String>(legacy_panel_mode_id());
    });
}

/// Clears what's typed in a field, such as after a change from elsewhere.
pub fn forget_field(ui: &Ui, id: Id) {
    widgets::reset_field(ui, id);
}
