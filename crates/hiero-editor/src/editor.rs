//! The diagram editor every diagram type shares: a palette, a zoomable canvas where elements
//! are selected, moved, resized, connected, and removed with the pointer or the keyboard, and
//! a properties panel each type fills in. Changes are reported to the app, which saves them
//! and keeps their undo history.

use std::borrow::Cow;
use std::collections::BTreeMap;

use egui::{Align2, Color32, CursorIcon, Id, Key, Pos2, RichText, Sense, Stroke, Ui, Vec2};
use hiero_core::arrow_path::{
    ANCHOR_MARGIN, ArrowRoute, BEND_SNAP, BaseRoute, Bendable, ConnectionAnchor, Routing,
    constrain_elbow_vertex, drop_overlapping_vertex, is_near_rect_perimeter,
    position_along_polyline, prune_invalid_elbow_vertices, snap_anchor_on_rect, snap_vertex,
    vertex_insert_index, with_inserted_vertex, with_moved_vertex, without_vertex,
};
use hiero_core::clipboard::Clip;
use hiero_core::engine::{
    ArrowEnd, Conn, Corner, DiagramType, Dir, El, Engine, LabelPart, Laid, Placement,
    validate_label,
};
use hiero_core::geometry::{GRID, Point, Rect, Size};
use hiero_core::layout::viewed_area;
use hiero_core::legend::{LegendBeside, Stamp};
use hiero_core::look::{ArrowText, HOVER_EXTRA_WIDTH, link_mark, link_mark_corner};
use hiero_core::model::{ColorScheme, ConnectionId, DiagramId, ElementId, KindInfo, LineWeight};
use hiero_core::perspectives::Perspective;
use hiero_core::scene::{Node, Scene, first_text_color, outlines};
use hiero_core::stored::{ContentError, StoredContent};

use crate::formatting::{ArrowFormatting, ElementFormatting, Format, Formatting};
use crate::paint::{PaintCache, Transform, color, paint_nodes, paint_scene_hiding, world_line};
use crate::theme::{
    page_button, palette, palette_button, palette_button_with_room, selection_color,
};
use crate::view::{View, ZOOM_DEFAULT, ZOOM_MAX, ZOOM_MIN, ZOOM_STEP};
use crate::widgets::{self, PROPERTIES_ITEM_SIZE, heading, properties_heading, select, text_field};

mod canvas;
mod inline;
mod keyboard;
mod layout;
mod perspective;
mod pointer;
mod tags;

/// An arrow as drawn, for selecting it with the pointer.
#[derive(Debug, Clone, PartialEq)]
pub struct ArrowLine {
    pub id: ConnectionId,
    pub from: Point,
    pub to: Point,
    /// Boxes on the arrow, such as its connector, which select it too.
    pub boxes: Vec<Rect>,
    /// Its labels that can be dragged along it, such as a C4 relationship's caption, each by
    /// which it is.
    pub labels: Vec<(LabelPart, Rect)>,
    /// For an arrow that can be bent through corners: its line, to drag them on.
    pub bend: Option<Bend>,
}

/// An arrow's line that can be bent through corners, and the arrow whose corners they are,
/// which for a physical arrow drawn on the line of one back the other way is that one.
#[derive(Debug, Clone, PartialEq)]
pub struct Bend {
    pub id: ConnectionId,
    pub line: Bendable,
}

impl ArrowLine {
    /// Points along the line, from its start to its end.
    pub fn points(&self) -> Vec<Point> {
        self.bend.as_ref().map_or_else(
            || vec![self.from, self.to],
            |b| b.line.geometry.polyline.clone(),
        )
    }

    /// Whether the screen point `pos` is on the line or one of its boxes, `world` being where
    /// it is on the canvas.
    fn hit(&self, pos: Pos2, world: Point, xf: &Transform) -> bool {
        self.boxes.iter().any(|b| b.contains_point(world))
            || self
                .points()
                .windows(2)
                .any(|w| distance_to_segment(pos, xf.pos(w[0]), xf.pos(w[1])) <= 6.0)
    }
}

/// How far from a corner's middle, in screen points, a press picks it up.
const VERTEX_TARGET: f32 = 10.0;
/// The radius of the dot drawn on each corner of a selected arrow.
const VERTEX_DOT: f32 = 5.5;
/// How far from an end of the selected arrow, in screen points, a press picks it up to move it
/// onto another element, and the radius of the dot drawn there.
const END_TARGET: f32 = 10.0;
const END_DOT: f32 = 5.5;

/// An arrow being slid: where the pointer pressed it, where it is now, and the offset
/// `slide_offset` gave for there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Slide<'a> {
    pub id: &'a ConnectionId,
    pub start: Point,
    pub pointer: Point,
    pub offset: f64,
}

/// An entry the palette offers past the type's kinds of element, such as a sequence diagram's
/// note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaletteExtra {
    pub label: &'static str,
    /// Said when the pointer is over it.
    pub hover: &'static str,
    pub enabled: bool,
    /// The colour of the stripe down its button's left side, as on the light canvas, if any.
    pub color: Option<&'static str>,
}

/// What a diagram type adds to the shared editor: how it's drawn, and its properties.
pub trait DiagramView: DiagramType {
    /// The editor's instructions.
    const HELP: &'static str;

    /// The diagram drawn from `layout`, with an arrow being slid at `slide`'s offset.
    fn scene(eng: &Engine<Self>, layout: &[Laid<Self>], slide: Option<Slide<'_>>) -> Scene;

    /// The arrows as drawn.
    fn arrow_lines(
        _eng: &Engine<Self>,
        _layout: &[Laid<Self>],
        _slide: Option<Slide<'_>>,
    ) -> Vec<ArrowLine> {
        Vec::new()
    }

    /// The names of the perspectives the diagram's elements have, such as "Security", in the
    /// order first met: while viewing, one can be chosen to show each element's value.
    fn perspectives(_eng: &Engine<Self>) -> Vec<String> {
        Vec::new()
    }

    /// The perspective `name` of `element`, whose badge it shows; nothing when it hasn't the
    /// perspective; `None` too for an element that isn't faded without one, such as a
    /// boundary.
    fn perspective_of(_element: &Laid<Self>, _name: &str) -> Option<Option<Perspective>> {
        None
    }

    /// The area an element is drawn in, for its selection outline and for picking it with the
    /// pointer. A figure's reaches down to the end of its name, which may go below its area.
    fn drawn_rect(_eng: &Engine<Self>, element: &Laid<Self>) -> Rect {
        element.rect
    }

    /// Where the mark that says an element opens a diagram goes: its top-left corner. It's
    /// usually just inside the element's top-right corner.
    fn link_mark_at(_eng: &Engine<Self>, element: &Laid<Self>) -> Point {
        link_mark_corner(element.rect)
    }

    /// The corner a perspective's badge is centred on: the element's top-right one, or, for an
    /// element drawn smaller than its area, such as a physical figure, its drawing's.
    fn badge_corner(_eng: &Engine<Self>, element: &Laid<Self>) -> Point {
        Point::new(element.rect.right(), element.rect.y)
    }

    /// Where the round handle for drawing an arrow from an element is centred, when the type
    /// puts it somewhere of its own, such as where a sequence diagram participant's lifeline
    /// starts. Unset puts it just off the element's right side, half way down.
    fn connect_handle_at(_eng: &Engine<Self>, _element: &Laid<Self>) -> Option<Point> {
        None
    }

    /// Where the arrows' texts are drawn, each with its arrow and the text it shows, so
    /// double-clicking one types it in place.
    fn arrow_texts(
        _eng: &Engine<Self>,
        _layout: &[Laid<Self>],
    ) -> Vec<(ConnectionId, ArrowText, Rect)> {
        Vec::new()
    }

    /// The text double-clicking an arrow's line types in place, for a type whose arrows have
    /// text.
    const LINE_TEXT: Option<ArrowText> = None;

    /// Whether the type's arrows draw their text over several lines, so it can be typed in
    /// place with line breaks, Shift+Enter starting a new line.
    const ARROW_TEXT_WRAPS: bool = false;

    /// Whether `arrow`'s text is drawn over several lines: as `ARROW_TEXT_WRAPS` says, unless
    /// the type's arrows differ, as a sequence diagram's notes do from its messages.
    fn arrow_text_wraps(_arrow: &Self::Arrow) -> bool {
        Self::ARROW_TEXT_WRAPS
    }

    /// An arrow's text `field`, empty when it has none.
    fn arrow_text(_arrow: &Self::Arrow, _field: ArrowText) -> String {
        String::new()
    }

    /// The arrow with its text `field` set to `text`, or taken away when `text` is empty.
    fn with_arrow_text(arrow: &Self::Arrow, _field: ArrowText, _text: &str) -> Self::Arrow {
        arrow.clone()
    }

    /// Whether an element is a section, a heading across a stage of the diagram, which a
    /// scene shown scrolls into view.
    fn is_section(_element: &Laid<Self>) -> bool {
        false
    }

    /// The type's fields for the selected element.
    fn element_properties(ui: &mut Ui, cx: &mut PropsCx<'_, Self>, element: &Laid<Self>);

    /// The type's fields for the selected arrow.
    fn arrow_properties(_ui: &mut Ui, _cx: &mut PropsCx<'_, Self>, _connection: &Conn<Self>) {}

    /// Such as "To CRM via API", in the list of an element's arrows.
    fn arrow_title(
        _eng: &Engine<Self>,
        _connection: &Conn<Self>,
        outgoing: bool,
        other: &str,
    ) -> String {
        format!("{} {other}", if outgoing { "To" } else { "From" })
    }

    /// The offset an arrow being slid sideways to `pointer` takes, if arrows can be slid.
    fn slide_offset(_eng: &Engine<Self>, _id: &ConnectionId, _pointer: Point) -> Option<f64> {
        None
    }

    /// Whether the arrow `id` slides every way, as a sequence diagram's note does, rather than
    /// only across its line, for the pointer's look.
    fn slides_freely(_eng: &Engine<Self>, _id: &ConnectionId) -> bool {
        false
    }

    /// Puts a slid arrow where it was let go.
    fn commit_slide(_eng: &mut Engine<Self>, _slide: Slide<'_>) {}

    /// Whether the palette's groups, under the headings `palette_heading` gives, open and close,
    /// starting closed, with a filter above them that opens every group and shows only the
    /// entries it names: for a palette too long to show whole, such as ArchiMate's.
    const PALETTE_COLLAPSIBLE: bool = false;

    /// A symbol to show at the left of `entry`'s palette button in place of its colour's
    /// stripe, as nodes in a 16 px square, such as an ArchiMate element's.
    fn palette_icon(
        _eng: &Engine<Self>,
        _entry: &'static KindInfo<Self::Kind>,
    ) -> Option<Vec<Node>> {
        None
    }

    /// The colour of the stripe down the left side of `entry`'s palette button, as on the light
    /// canvas: the border its elements are drawn with, or for a yellow one, its fill. None
    /// leaves the button plain.
    fn palette_color(_eng: &Engine<Self>, _entry: &'static KindInfo<Self::Kind>) -> Option<String> {
        None
    }

    /// The entries the palette offers past the type's kinds, such as a sequence diagram's note.
    /// Their keys follow the kinds'.
    fn palette_extras(_eng: &Engine<Self>) -> Vec<PaletteExtra> {
        Vec::new()
    }

    /// Adds the palette's extra entry `index`: at `at`, where it was dropped or the pointer was
    /// when its key was pressed, or else where it goes by itself.
    fn add_palette_extra(_eng: &mut Engine<Self>, _index: usize, _at: Option<Point>) {}

    /// Where the moving end of an arrow being dragged onto another element is drawn, for the
    /// pointer at `pointer` and its other end at `anchor`: at the pointer, unless the type's
    /// arrows run one way, as a sequence diagram's messages run across.
    fn reconnect_point(_eng: &Engine<Self>, _anchor: Point, pointer: Point) -> Point {
        pointer
    }

    /// An arrow key while an arrow is selected. Returns whether it was used.
    fn connection_key(_eng: &mut Engine<Self>, _dir: Dir, _shift: bool) -> bool {
        false
    }

    /// The legend shown beside the drawing while viewing, where the exports put it, stamped
    /// with `stamp`, for a type that has one.
    fn legend(_eng: &Engine<Self>, _stamp: Stamp) -> Option<LegendBeside> {
        None
    }

    /// The formatting the toolbar offers for `element` while it's selected alone: its text
    /// alignment, font size, or colour, each for a type and kind that has it.
    fn element_formatting(_eng: &Engine<Self>, _element: &Laid<Self>) -> ElementFormatting {
        ElementFormatting::default()
    }

    /// `element` with `format` used from the toolbar, or None when it doesn't apply.
    fn with_format(
        _eng: &Engine<Self>,
        _element: &Laid<Self>,
        _format: &Format,
    ) -> Option<El<Self>> {
        None
    }

    /// The controls the toolbar shows for the selected arrow `connection`, such as an
    /// ArchiMate relationship's kind, beside its line style.
    fn arrow_formatting(_eng: &Engine<Self>, _connection: &Conn<Self>) -> ArrowFormatting {
        ArrowFormatting::default()
    }

    /// `connection`'s properties with the arrow control `format` used, such as a choice in
    /// one of its dropdowns, or None when it doesn't apply.
    fn with_arrow_format(
        _eng: &Engine<Self>,
        _connection: &Conn<Self>,
        _format: &Format,
    ) -> Option<Self::Arrow> {
        None
    }
}

/// A change to apply from a properties panel.
type Op<T> = Box<dyn FnOnce(&mut Engine<T>)>;

/// Where `end` of the arrow `id`, dragged to `pointer`, goes: onto another element it can go
/// to there, or along the border of `current`, the element it's on, with its box, when the
/// pointer is near it, or neither. Inside `current`, it goes onto another element only when
/// that's drawn over it, such as one inside it, never onto what's underneath.
fn end_drag_place<T: DiagramType>(
    eng: &Engine<T>,
    id: &ConnectionId,
    end: ArrowEnd,
    current: Option<&(ElementId, Rect)>,
    pointer: Point,
) -> (Option<ElementId>, Option<ConnectionAnchor>) {
    let target = eng
        .reconnect_target_at(id, end, pointer)
        .filter(|t| current.is_none_or(|(c, _)| c != t));
    if let Some(target) = target {
        let index = |e: &ElementId| eng.layout().iter().position(|l| l.id() == e);
        let inside = current.is_some_and(|(_, rect)| rect.contains_point(pointer));
        let above = current.is_some_and(|(c, _)| index(&target) > index(c));
        if !inside || above {
            return (Some(target), None);
        }
    }
    match current {
        Some((_, rect)) if is_near_rect_perimeter(*rect, pointer, ANCHOR_MARGIN) => {
            (None, Some(snap_anchor_on_rect(*rect, pointer, BEND_SNAP)))
        }
        _ => (None, None),
    }
}

/// The change that gives the arrow `bend` the line style `routing`: changed to elbowed, it keeps
/// only the corners on its elbowed line.
fn routing_change<T: DiagramType>(
    bend: &Bend,
    routing: Routing,
) -> impl FnOnce(&mut Engine<T>) + 'static {
    let geometry = &bend.line.geometry;
    let vertices = if routing == Routing::Elbow {
        prune_invalid_elbow_vertices(&bend.line.base, &geometry.vertices)
    } else {
        geometry.vertices.clone()
    };
    let id = bend.id.clone();
    let what = format!("set to {}", routing.label().to_lowercase());
    move |eng| eng.set_arrow_corners(&id, routing, vertices, &what)
}

/// What a properties panel works with: the engine to read, and changes to apply after it's
/// drawn, each grouped with the field it came from so typing is undone in one step.
pub struct PropsCx<'a, T: DiagramType> {
    pub eng: &'a Engine<T>,
    ops: Vec<(Option<String>, Op<T>)>,
    salt: Id,
}

impl<T: DiagramView> PropsCx<'_, T> {
    /// The arrow's line style, Straight, Elbowed, or Curved, with a hint on adding corners,
    /// and Reset Route while it has any, for a type whose arrows bend; then where its labels
    /// are along it, for those that can be moved.
    pub fn routing_field(&mut self, ui: &mut Ui, connection: &Conn<T>) {
        let lines = T::arrow_lines(self.eng, self.eng.layout(), None);
        let Some(bend) = lines
            .into_iter()
            .find(|l| l.id == connection.id)
            .and_then(|l| l.bend)
        else {
            return;
        };
        let geometry = &bend.line.geometry;
        let mut routing = geometry.routing;
        widgets::label(ui, "Line style", false);
        let mut changed = false;
        ui.horizontal(|ui| {
            for option in Routing::ALL {
                changed |= ui
                    .radio_value(&mut routing, option, option.label())
                    .changed();
            }
        });
        if changed {
            self.apply(None, routing_change(&bend, routing));
        }
        ui.label(
            RichText::new(
                "Drag a line endpoint along an element’s border to move it, or onto another \
                 element to reconnect. Drag any point on the line to add a corner; double-click \
                 a corner to remove it.",
            )
            .weak()
            .small(),
        );
        if (!geometry.vertices.is_empty() || geometry.pinned)
            && page_button(ui, "Reset route", false).clicked()
        {
            let id = bend.id.clone();
            let routing = geometry.routing;
            self.apply(None, move |eng| {
                eng.set_arrow_route(
                    &id,
                    ArrowRoute {
                        routing,
                        ..ArrowRoute::default()
                    },
                    "route reset",
                );
            });
        }
        self.label_position_fields(ui, connection);
    }

    /// For each of the arrow's labels that can be moved along it, such as its caption, a slider
    /// from its start, 0%, to its end, 100%, with Reset while it's been moved.
    pub fn label_position_fields(&mut self, ui: &mut Ui, connection: &Conn<T>) {
        for label in T::movable_labels(&connection.props) {
            let current = T::label_position(&connection.props, label.part);
            let shown = current.map_or_else(
                || {
                    label
                        .default
                        .map_or_else(|| "Start".to_owned(), |d| format!("{d}%"))
                },
                |p| format!("{p}%"),
            );
            ui.horizontal(|ui| {
                widgets::label(ui, label.name, false);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(&shown).weak());
                });
            });
            let mut value = current.or(label.default).unwrap_or(0);
            let mut reset = false;
            ui.horizontal(|ui| {
                let slider = ui.add(
                    egui::Slider::new(&mut value, 0..=100)
                        .show_value(false)
                        .step_by(1.0),
                );
                slider.widget_info(|| egui::WidgetInfo::slider(true, f64::from(value), label.name));
                if slider.changed() {
                    let id = connection.id.clone();
                    let part = label.part;
                    self.apply(Some(format!("{id}:{}", label.name)), move |eng| {
                        eng.set_label_position(&id, part, Some(value));
                    });
                }
                reset = current.is_some() && page_button(ui, "Reset", false).clicked();
            });
            if reset {
                let id = connection.id.clone();
                let part = label.part;
                self.apply(None, move |eng| eng.set_label_position(&id, part, None));
            }
        }
    }
}

impl<T: DiagramType> PropsCx<'_, T> {
    /// The id of an element's field, so what's typed in it is kept until it's selected again.
    pub fn field_id(&self, element: &ElementId, field: &str) -> Id {
        self.salt.with((element.as_str(), field))
    }

    pub fn arrow_field_id(&self, arrow: &ConnectionId, field: &str) -> Id {
        self.salt.with(("arrow", arrow.as_str(), field))
    }

    /// Applies `change` after the panel is drawn. Changes with the same `group` in a row are
    /// undone together.
    pub fn apply(&mut self, group: Option<String>, change: impl FnOnce(&mut Engine<T>) + 'static) {
        self.ops.push((group, Box::new(change)));
    }

    /// The element's name field. Updates `with` and returns whether it changed.
    pub fn name_field(&self, ui: &mut Ui, element: &Laid<T>, with: &mut El<T>) -> bool {
        match text_field(
            ui,
            self.field_id(element.id(), "label"),
            "Name",
            &element.el.label,
            false,
            validate_label,
        ) {
            Some(label) => {
                with.label = label;
                true
            }
            None => false,
        }
    }

    /// A field for the container the element sits in, when it could sit in any. Returns the
    /// new container when it changed. With `required`, there's no empty choice.
    pub fn parent_field(
        &self,
        ui: &mut Ui,
        element: &Laid<T>,
        required: bool,
    ) -> Option<Option<ElementId>> {
        let label = self.eng.parent_field_label()?;
        let options = self.eng.parent_options();
        select(
            ui,
            self.field_id(element.id(), "parent"),
            &label,
            &element.el.parent_id,
            (!required).then_some("None"),
            &options,
        )
    }

    /// Applies an edited element if it's valid: its fields, and its container when `parent`
    /// says it moved.
    pub fn commit(
        &mut self,
        element: &Laid<T>,
        with: El<T>,
        parent: Option<Option<ElementId>>,
        field: &str,
    ) {
        if T::validate_element(&with).is_err() {
            return;
        }
        let id = element.id().clone();
        let parent = parent.unwrap_or_else(|| element.el.parent_id.clone());
        self.apply(Some(format!("{id}:{field}")), move |eng| {
            T::apply_element(eng, &id, with, parent);
        });
    }
}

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

/// The diagram's name and description typed in its properties, with nothing selected: what
/// they are now, and the field typed in, so typing in one is undone in one step.
#[derive(Debug, Clone, PartialEq)]
pub struct DetailsEdit {
    pub name: String,
    pub description: Option<String>,
    pub group: String,
}

/// The diagram's Name and Description, shown in its properties while editing with nothing
/// selected, typed into at once as Settings' are; what's typed while it isn't valid stays in
/// the field, saying why, and isn't used. `salt` keeps the fields apart from others.
pub fn diagram_details_form(
    ui: &mut Ui,
    salt: Id,
    name: &str,
    description: Option<&str>,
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
            group: "diagram-description".into(),
        });
    }
    edit.filter(|e| e.name != name || e.description.as_deref() != description)
}

/// What's on the editing sidebar, kept in from its right edge as from its left, where the
/// sidebar itself has no margin, so a scroll bar runs in that gap rather than over the fields.
/// A page drawing the properties in the slot [`Editor::ui_beside`] gives it uses this too.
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
fn lock_button(ui: &mut Ui, locked: bool) -> egui::Response {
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

/// Which of the sidebar's tabs shows while editing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SideTab {
    /// The palette, and the tags.
    Elements,
    /// What's selected's properties.
    Properties,
}

/// What the pointer is doing on the canvas.
enum Drag {
    None,
    /// Scrolling the canvas with the right button.
    Pan {
        scroll: Vec2,
        pointer: Pos2,
    },
    /// A selection box drawn from empty canvas, adding to `base` when Shift, Ctrl, or Cmd was
    /// held.
    Select {
        start: Point,
        end: Point,
        base: Vec<ElementId>,
    },
    Move {
        id: ElementId,
        grab: Point,
        group: bool,
        moved: bool,
        placements: Vec<(ElementId, Placement)>,
    },
    Resize {
        id: ElementId,
        corner: Corner,
        start: Point,
        rect: Rect,
    },
    Connect {
        source: ElementId,
        pointer: Point,
    },
    /// An end of the selected arrow being dragged onto another element, its other end at
    /// `anchor`, or along the border of the element it's on, `current` with its box, from
    /// `start`: onto `hover`, or to `edge` on that border, as the pointer is.
    Reconnect {
        id: ConnectionId,
        end: ArrowEnd,
        anchor: Point,
        pointer: Point,
        start: Point,
        current: Option<(ElementId, Rect)>,
        hover: Option<ElementId>,
        edge: Option<ConnectionAnchor>,
    },
    Slide {
        id: ConnectionId,
        start: Point,
        pointer: Point,
        moved: bool,
        offset: Option<f64>,
    },
    /// A corner of an arrow being dragged: one added where the line was pressed (`is_new`), or
    /// one already there, the `index`th.
    Bend {
        id: ConnectionId,
        index: usize,
        is_new: bool,
        start: Point,
        routing: Routing,
        base: BaseRoute,
        /// The corners before the drag.
        before: Vec<Point>,
        moved: bool,
        vertices: Vec<Point>,
    },
    /// An arrow's label, such as a C4 relationship's caption, being dragged along its line, now
    /// `position` percent along it.
    Label {
        id: ConnectionId,
        part: LabelPart,
        start: Point,
        moved: bool,
        position: Option<u8>,
    },
}

/// What has keyboard focus on the canvas.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Focus {
    Canvas,
    Element(ElementId),
    Handle(ElementId, Corner),
    /// An end of the selected arrow, which arrow keys move onto other elements.
    End(ConnectionId, ArrowEnd),
}

/// A palette item being dragged onto the canvas.
#[derive(Debug, Clone, Copy)]
struct PaletteDrag(usize);

/// The keys that add palette entries, in palette order: 1 to 9, 0, then A to Z.
const PALETTE_KEYS: [Key; 36] = [
    Key::Num1,
    Key::Num2,
    Key::Num3,
    Key::Num4,
    Key::Num5,
    Key::Num6,
    Key::Num7,
    Key::Num8,
    Key::Num9,
    Key::Num0,
    Key::A,
    Key::B,
    Key::C,
    Key::D,
    Key::E,
    Key::F,
    Key::G,
    Key::H,
    Key::I,
    Key::J,
    Key::K,
    Key::L,
    Key::M,
    Key::N,
    Key::O,
    Key::P,
    Key::Q,
    Key::R,
    Key::S,
    Key::T,
    Key::U,
    Key::V,
    Key::W,
    Key::X,
    Key::Y,
    Key::Z,
];

/// The key that adds the palette entry at `index` where the pointer is: 1 to 9 for the first
/// nine, 0 for the tenth, then the letters A to Z. Entries past Z have none.
pub fn palette_shortcut(index: usize) -> Option<&'static str> {
    PALETTE_KEYS.get(index).map(|k| k.symbol_or_name())
}

/// The position of the palette entry that `key` adds.
fn palette_entry_for_key(key: Key) -> Option<usize> {
    PALETTE_KEYS.iter().position(|k| *k == key)
}

/// The instructions while viewing, when nothing can be changed.
const VIEW_HELP: &str = concat!(
    "• You're viewing this diagram: nothing can be changed. Press Edit to change it.\n",
    "• Drag with any mouse button, scroll (with Shift to scroll sideways), or use the arrow keys to move around.\n",
    "• Scroll with Cmd or Ctrl held, pinch on a trackpad, press Cmd or Ctrl and + or -, or use Zoom out and Zoom in above it to zoom."
);

/// How far the pointer moves, in canvas pixels, before a press on empty canvas draws a box.
const SELECT_THRESHOLD: f64 = 3.0;

/// Link marks as made: for the content's changes, what tags hid, and the perspective shown,
/// which moves a mark below its badge.
type LinkMarks = (
    u64,
    std::collections::BTreeSet<ElementId>,
    Option<String>,
    Vec<Node>,
);

/// The text on a perspective's badge of its own colour, as on the diagrams' coloured shapes.
const BADGE_TEXT: &str = "#1b1f24";

/// How thick a perspective badge's border is, in canvas pixels.
const BADGE_BORDER: f64 = 2.0;

/// A perspective badge's padding either side of its text, in canvas pixels, its border
/// included.
fn badge_padding() -> f64 {
    hiero_core::look::ARROW_LABEL_SIZE * 0.5 + BADGE_BORDER
}

/// How tall a perspective badge is, in canvas pixels: a line of bold text at the arrows' text
/// size, with its padding and border above and below.
fn badge_height() -> f64 {
    let size = hiero_core::look::ARROW_LABEL_SIZE;
    let metrics = hiero_core::text::font_metrics();
    let weight = hiero_core::text::Weight::Bold;
    (metrics.ascent(weight) - metrics.descent(weight)) * size + 2.0 * (size * 0.125 + BADGE_BORDER)
}

/// The outline of a pill filling `rect`, its ends half circles, as points round it, closed.
fn pill(rect: egui::Rect) -> Vec<egui::Pos2> {
    let r = rect.height() / 2.0;
    let steps = 12;
    let mut points = Vec::with_capacity(2 * steps + 3);
    for (center, from) in [
        (
            egui::pos2(rect.right() - r, rect.center().y),
            -std::f32::consts::FRAC_PI_2,
        ),
        (
            egui::pos2(rect.left() + r, rect.center().y),
            std::f32::consts::FRAC_PI_2,
        ),
    ] {
        for i in 0..=steps {
            #[expect(clippy::cast_precision_loss, reason = "a few steps")]
            let angle = from + std::f32::consts::PI * i as f32 / steps as f32;
            points.push(center + r * egui::vec2(angle.cos(), angle.sin()));
        }
    }
    points.push(points[0]);
    points
}

/// With a perspective shown, the elements faded for not having it, and those badged, each with
/// its perspective and how opaque its badge is.
/// The parts of `outer` that none of `holes` covers, as rectangles that meet without
/// overlapping, so filling them all with one see-through colour shows no seams: `outer` cut
/// by every edge of the holes into cells, each kept unless a hole covers it, and the cells
/// left in a row joined.
fn uncovered(outer: egui::Rect, holes: &[egui::Rect]) -> Vec<egui::Rect> {
    let cuts = |lo: f32, hi: f32, edges: &mut dyn Iterator<Item = f32>| {
        let mut at: Vec<f32> = std::iter::once(lo)
            .chain(edges.filter(|v| *v > lo && *v < hi))
            .chain(std::iter::once(hi))
            .collect();
        at.sort_by(f32::total_cmp);
        at.dedup();
        at
    };
    let xs = cuts(
        outer.min.x,
        outer.max.x,
        &mut holes.iter().flat_map(|h| [h.min.x, h.max.x]),
    );
    let ys = cuts(
        outer.min.y,
        outer.max.y,
        &mut holes.iter().flat_map(|h| [h.min.y, h.max.y]),
    );
    let mut cells = Vec::new();
    for row in ys.windows(2) {
        let mut run: Option<(f32, f32)> = None;
        for column in xs.windows(2) {
            let middle = Pos2::new(
                f32::midpoint(column[0], column[1]),
                f32::midpoint(row[0], row[1]),
            );
            if holes.iter().any(|h| h.contains(middle)) {
                if let Some((from, to)) = run.take() {
                    cells.push(egui::Rect::from_x_y_ranges(from..=to, row[0]..=row[1]));
                }
            } else {
                run = Some(run.map_or((column[0], column[1]), |(from, _)| (from, column[1])));
            }
        }
        if let Some((from, to)) = run {
            cells.push(egui::Rect::from_x_y_ranges(from..=to, row[0]..=row[1]));
        }
    }
    cells
}

type PerspectiveMarks<'a, T> = (Vec<&'a Laid<T>>, Vec<(&'a Laid<T>, Perspective, f32)>);

/// The zoom, as a percentage, at or below which the diagram is shown zoomed out, where a type
/// may draw it simpler, as C4 draws it compact (see [`Engine::set_zoomed_out`]).
pub const ZOOMED_OUT_PERCENT: u32 = 50;

/// Whether the canvas is dark: it follows the app's theme. Exports stay light.
/// How big a palette entry's symbol is, square.
const PALETTE_ICON: f32 = 16.0;

fn dark_canvas(ctx: &egui::Context) -> bool {
    ctx.theme() == egui::Theme::Dark
}

/// The paper's colour, and the colour of the canvas around it.
fn paper_colors(dark: bool) -> (Color32, Color32) {
    if dark {
        let [r, g, b] = hiero_core::dark::PAPER;
        // A little darker than the paper, as the light theme's grey is.
        (Color32::from_rgb(r, g, b), Color32::from_gray(0x0a))
    } else {
        (Color32::WHITE, Color32::from_gray(232))
    }
}
/// The size of resize handles on screen, whatever the zoom.
const HANDLE: f32 = 10.0;
/// The square round a resize handle's corner that grabs it: small, so a small element (such as
/// a 40px connector) keeps room between its handles to be grabbed and moved.
const HANDLE_TARGET: f32 = 14.0;
/// The least a diagram is zoomed to fit the view when it's first viewed, so what can be pressed
/// on it stays large enough to press.
const FIT_MIN: f32 = 0.5;
const CONNECT_RADIUS: f32 = 7.0;

/// How near an edge of the view, in points, something dragged starts it scrolling that way, and
/// how far it scrolls each frame at most.
const EDGE_SCROLL_ZONE: f32 = 20.0;
const EDGE_SCROLL_SPEED: f32 = 12.0;

/// How far the pointer may move, in points, for a press and release to count as a click.
const CLICK_SLOP: f32 = 4.0;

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
fn grid_shown_id() -> Id {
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
fn legacy_panel_mode_id() -> Id {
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

/// The diagram editor for diagram type `T`.
pub struct Editor<T: DiagramView> {
    pub eng: Engine<T>,
    view: View,
    /// Where the pointer is, in canvas pixels, while something is dragged: the paper reaches
    /// it, so the view can follow it past the canvas's edge into new space.
    drag_pointer: Point,
    /// The perspective shown, such as "Security": each element's value from it, viewing or
    /// editing.
    perspective: Option<String>,
    /// Set until the canvas is first drawn, when the diagram has no zoom of its own yet: if it's
    /// being viewed then, it's zoomed out to fit.
    fit_pending: bool,
    /// Whether the fit waiting is to the drawing's size, from [`FIT_MIN`] to 100%, in or out,
    /// and whether viewing or editing (see [`Editor::fit_on_next_draw`]).
    fit_exact: bool,
    /// Whether the canvas is to show its top-left corner when it's next drawn, at its zoom.
    start_pending: bool,
    drag: Drag,
    focus: Focus,
    selection_before_focus: Option<Vec<ElementId>>,
    cache: PaintCache,
    scene_cache: Option<(u64, Scene)>,
    /// The arrows alone, drawn again over the perspective's fades, for the content they were
    /// made from.
    arrows_cache: Option<(u64, Scene)>,
    /// The marks on the elements that open a diagram, for the content they were made from.
    link_marks: Option<LinkMarks>,
    /// The diagram's tags and scenes, and what's shown of them.
    tag: tags::TagState,
    /// A name or an arrow's text being typed in place on the canvas.
    inline: Option<inline::InlineEdit>,
    outbox: Vec<Change>,
    pub show_help: bool,
    /// Only looking: no palette or properties, and the canvas only moves and zooms.
    viewing: bool,
    /// The version the legend shown while viewing names, such as "Version 3", as an export
    /// of the diagram now would.
    legend_version: String,
    /// What the legend shown while viewing explains, for screen readers.
    legend_label: Option<String>,
    focus_name: bool,
    /// A message for the app to show, such as why the clipboard couldn't be pasted.
    notice: Option<String>,
    /// The names of the diagrams there are, for the elements that open one.
    diagram_names: BTreeMap<DiagramId, String>,
    /// The diagram's name and description, as the app gave them, and as typed in its
    /// properties since the app last took them.
    meta: (String, Option<String>),
    details_typed: Option<DetailsEdit>,
    /// What the app is asked to do about the diagrams elements open.
    request: Option<DiagramRequest>,
    /// The canvas's area on screen last frame, to notice the properties panel taking or giving
    /// back room on the right.
    viewport: Option<egui::Rect>,
    /// How far the canvas was scrolled left to keep the selection clear of the properties
    /// panel, in points, to scroll back when the panel closes.
    panel_shift: f32,
    /// The canvas lost room while a button was held, so the selection is to be shown once
    /// it's let go.
    reveal_due: bool,
    /// Room the canvas got back while a button was held, to scroll back once it's let go.
    room_back: f32,
    /// The palette entries offered, by their place in the type's palette, each with the label
    /// it's shown with, if not its own, in place of those the type offers: for a page that
    /// offers some of them, such as a C4 model's view. Shown without headings.
    palette_offered: Option<Vec<(usize, Option<&'static str>)>>,
    /// What's typed in the palette's filter, for a type whose groups close.
    palette_filter: String,
    /// Palette stripes' colours, by entry, in place of the type's (see
    /// [`DiagramView::palette_color`]).
    palette_colors: Option<BTreeMap<usize, String>>,
    /// Whether the sidebar's Properties tab shows the selection's properties. A page that shows
    /// them itself, such as a C4 model's, turns them off, and draws its own where
    /// [`Editor::ui_beside`] says.
    properties_panel: bool,
    /// Whether elements can be resized. A page that keeps only where they are, such as a C4
    /// model's views, whose sizes come from its styles, turns it off, so no handles show.
    resizing: bool,
    /// Which of the sidebar's tabs shows while editing.
    side_tab: SideTab,
    /// What the sidebar last showed the properties of (see `properties_target`), to notice
    /// something else selected.
    side_target: Option<String>,
    /// The palette entry being dragged, by its place in the palette, and where it was pressed,
    /// to add it if it's let go there: a click.
    palette_press: Option<(usize, Pos2)>,
    salt: Id,
}

/// How far a wheel event, from a mouse wheel or a trackpad, scrolls the view, in points:
/// sideways with Shift. (With Cmd or Ctrl it zooms instead, through egui's `zoom_delta`.)
fn wheel_scroll(
    unit: egui::MouseWheelUnit,
    delta: Vec2,
    shift: bool,
    options: &egui::InputOptions,
    viewport: egui::Rect,
) -> Vec2 {
    use egui::MouseWheelUnit as Unit;
    let points = match unit {
        Unit::Point => delta,
        Unit::Line => delta * options.line_scroll_speed,
        Unit::Page => delta * viewport.height(),
    };
    if shift && points.x == 0.0 {
        // Sideways, where the platform hasn't already turned it.
        Vec2::new(points.y, 0.0)
    } else {
        points
    }
}

/// The zoom after `steps` presses of the zoom keys or the toolbar's zoom buttons (negative to
/// zoom out): each moves to the next multiple of the step.
fn zoom_by_keys(zoom: f32, steps: i32) -> f32 {
    let step = ZOOM_STEP;
    let at = zoom / step;
    // Snap first, so 0.35 zooms in to 0.4 and out to 0.3.
    let from = if steps > 0 {
        (at + 1e-3).floor()
    } else {
        (at - 1e-3).ceil()
    };
    #[allow(clippy::cast_precision_loss, reason = "a handful of key presses")]
    let to = (from + steps as f32) * step;
    to.clamp(ZOOM_MIN, ZOOM_MAX)
}

fn distance_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = if ab.length_sq() == 0.0 {
        0.0
    } else {
        ((p - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0)
    };
    (a + ab * t - p).length()
}

impl<T: DiagramView> Editor<T> {
    pub fn new(eng: Engine<T>, salt: Id) -> Self {
        let view = View::default().with_paper(eng.canvas());
        Self {
            eng,
            view,
            drag_pointer: Point::default(),
            perspective: None,
            fit_pending: false,
            fit_exact: false,
            start_pending: false,
            drag: Drag::None,
            focus: Focus::Canvas,
            selection_before_focus: None,
            cache: PaintCache::default(),
            scene_cache: None,
            arrows_cache: None,
            link_marks: None,
            tag: tags::TagState::default(),
            outbox: Vec::new(),
            show_help: false,
            viewing: false,
            legend_version: "Draft".into(),
            legend_label: None,
            focus_name: false,
            inline: None,
            notice: None,
            diagram_names: BTreeMap::new(),
            meta: (String::new(), None),
            details_typed: None,
            request: None,
            viewport: None,
            panel_shift: 0.0,
            reveal_due: false,
            room_back: 0.0,
            palette_offered: None,
            palette_filter: String::new(),
            palette_colors: None,
            properties_panel: true,
            resizing: true,
            side_tab: SideTab::Elements,
            side_target: None,
            palette_press: None,
            salt,
        }
    }

    /// An editor for stored content.
    pub fn from_stored(
        content: &StoredContent,
        colors: &BTreeMap<String, String>,
        salt: Id,
    ) -> Result<Self, ContentError> {
        let (elements, connections) = content.to_typed()?;
        Ok(Self::new(
            Engine::new(elements, connections, T::Colors::from_overrides(colors)),
            salt,
        ))
    }

    /// Runs an action on the engine, reporting it as a change when it changed anything.
    pub fn act(&mut self, group: Option<String>, action: impl FnOnce(&mut Engine<T>)) {
        let changes = self.eng.changes();
        let elements = self.eng.elements().to_vec();
        let connections = self.eng.connections().to_vec();
        action(&mut self.eng);
        if self.eng.changes() != changes {
            self.outbox.push(Change {
                before: StoredContent::from_typed(&elements, &connections),
                group,
                fields: None,
            });
        }
    }

    /// The paper while editing: the canvas, which grows and shrinks with what's drawn, reaching
    /// the pointer while something's dragged, and everything `viewport` shows now, so the paper
    /// fills it and what's on screen stays put as the canvas grows or shrinks.
    fn editing_paper(&self, viewport: egui::Rect) -> Rect {
        let canvas = self.eng.canvas();
        let reach = self.dragging_on_canvas().then(|| {
            Rect::new(self.drag_pointer.x, self.drag_pointer.y, 0.0, 0.0)
                .expand(hiero_core::geometry::CANVAS_MARGIN)
        });
        hiero_core::tags::bounds_of([canvas, self.view.shown(viewport)].into_iter().chain(reach))
            .unwrap_or(canvas)
    }

    /// How the canvas is zoomed and scrolled.
    pub fn view(&self) -> View {
        self.view
    }

    /// Zooms out until `area`, what's drawn, fits `viewport`, when it doesn't at the zoom it's
    /// at, as large imported diagrams often don't: no further than [`FIT_MIN`], so what can be
    /// pressed stays large enough to press (WCAG 2.5.8). When it still doesn't fit, the view
    /// starts on the middle of its top.
    /// With `exact`, the zoom is the drawing's fit, from [`FIT_MIN`] to 100%, zooming in too.
    fn fit_view(&mut self, area: Rect, viewport: egui::Rect, exact: bool) {
        let (width, height) = (viewport.width(), viewport.height());
        if width <= 0.0 || height <= 0.0 || area.width <= 0.0 || area.height <= 0.0 {
            return;
        }
        let margin = 2.0 * 40.0;
        #[expect(clippy::cast_possible_truncation, reason = "canvas pixels")]
        let fit =
            ((width - margin) / area.width as f32).min((height - margin) / area.height as f32);
        if !exact && fit >= self.view.zoom {
            return;
        }
        let zoom = ((fit * 100.0).floor() / 100.0).max(FIT_MIN);
        let zoom = if exact { zoom.min(1.0) } else { zoom };
        let (shown_w, shown_h) = (f64::from(width / zoom), f64::from(height / zoom));
        // A fit to the drawing's size shows its left edge, as a drawing read from there.
        let x = if zoom > fit && !exact {
            area.x + area.width / 2.0 - shown_w / 2.0
        } else {
            area.x
        };
        self.view
            .show(Rect::new(x, area.y, shown_w, shown_h), viewport);
    }

    /// Offers only the palette entries `offered`, by their place in the type's palette, each
    /// with the label it's shown with, if not its own; or, with `None`, those the type offers.
    pub fn set_palette_offered(&mut self, offered: Option<Vec<(usize, Option<&'static str>)>>) {
        self.palette_offered = offered;
    }

    /// The colours of the palette's stripes, by the entries' places in the type's palette, in
    /// place of the type's own; or, with `None`, the type's.
    pub fn set_palette_colors(&mut self, colors: Option<BTreeMap<usize, String>>) {
        self.palette_colors = colors;
    }

    /// Whether a moved element goes into the container it's dropped on, though it doesn't fit
    /// yet (see `Engine::set_rehoming`).
    pub fn set_rehoming(&mut self, rehoming: bool) {
        self.eng.set_rehoming(rehoming);
    }

    /// Zooms to fit the drawing when the canvas is next drawn, viewing or editing: as large as
    /// shows all of it, from [`FIT_MIN`] to 100%.
    pub fn fit_on_next_draw(&mut self) {
        self.fit_pending = true;
        self.fit_exact = true;
    }

    /// Shows the canvas's top-left corner when it's next drawn, at the zoom it's at, such as
    /// for another drawing put in its place.
    pub fn show_from_start(&mut self) {
        self.start_pending = true;
    }

    /// Whether the sidebar's Properties tab shows the selection's properties, or leaves its
    /// room to the page (see [`Editor::ui_beside`]).
    pub fn set_properties_panel(&mut self, shown: bool) {
        self.properties_panel = shown;
    }

    /// Whether elements can be resized, by their handles or the keyboard.
    pub fn set_resizing(&mut self, on: bool) {
        self.resizing = on;
    }

    /// The element selected, when one is, alone.
    pub fn selected_element(&self) -> Option<&ElementId> {
        self.eng.selected().map(Laid::id)
    }

    /// The arrow selected, if one is.
    pub fn selected_arrow(&self) -> Option<&ConnectionId> {
        self.eng.selected_connection.as_ref()
    }

    /// The selected arrow's line style and Reset Route, as its properties show them, for a page
    /// that draws its own properties panel: what's changed is applied, as an undoable step.
    pub fn routing_ui(&mut self, ui: &mut Ui) {
        let Some(connection) = self
            .eng
            .selected_connection
            .as_ref()
            .and_then(|id| self.eng.connection(id))
            .cloned()
        else {
            return;
        };
        let mut cx = PropsCx {
            eng: &self.eng,
            ops: Vec::new(),
            salt: self.salt.with("fields"),
        };
        cx.routing_field(ui, &connection);
        let ops = std::mem::take(&mut cx.ops);
        for (group, op) in ops {
            self.act(group, op);
        }
    }

    /// The selected arrow's bend, for one whose type's arrows bend.
    fn selected_bend(&self) -> Option<Bend> {
        let id = self.eng.selected_connection.as_ref()?;
        T::arrow_lines(&self.eng, self.eng.layout(), None)
            .into_iter()
            .find(|l| &l.id == id)
            .and_then(|l| l.bend)
    }

    /// Selects the element `id`, alone, if it's there.
    pub fn select_element(&mut self, id: &ElementId) {
        if self.eng.element(id).is_some() {
            self.eng.select(id);
        }
    }

    /// The palette entries offered, by their place in the type's palette, with the label each
    /// is shown with.
    fn offered_entries(
        &self,
    ) -> Vec<(
        usize,
        &'static hiero_core::model::KindInfo<T::Kind>,
        &'static str,
    )> {
        let palette = T::palette();
        match &self.palette_offered {
            Some(offered) => offered
                .iter()
                .filter_map(|&(index, label)| {
                    let kind = palette.get(index)?;
                    Some((index, kind, label.unwrap_or_else(|| kind.entry_label())))
                })
                .collect(),
            None => palette
                .iter()
                .enumerate()
                .filter(|(_, k)| !T::palette_hidden(k, self.eng.settings()))
                .map(|(index, kind)| (index, kind, kind.entry_label()))
                .collect(),
        }
    }

    /// The diagram an element opens, when it still exists, with its name.
    fn opens(&self, element: &El<T>) -> Option<(&DiagramId, &str)> {
        let id = element.sub_diagram_id.as_ref()?;
        self.diagram_names
            .get_key_value(id)
            .map(|(id, name)| (id, name.as_str()))
    }

    /// The topmost element under a world point that opens a diagram.
    fn opener_element_at(&self, p: Point) -> Option<&Laid<T>> {
        let layout = self.eng.layout();
        // While viewing, what its tags hide can't be clicked.
        let hidden = if self.viewing {
            self.tag_hidden()
        } else {
            std::collections::BTreeSet::new()
        };
        let hit = |e: &&Laid<T>| {
            !hidden.contains(&e.el.id) && T::drawn_rect(&self.eng, e).contains_point(p)
        };
        layout
            .iter()
            .rev()
            .filter(|e| !e.is_container)
            .chain(layout.iter().rev().filter(|e| e.is_container))
            .filter(hit)
            .find(|e| self.opens(&e.el).is_some())
    }

    /// The diagram that the topmost element under a world point opens.
    fn opener_at(&self, p: Point) -> Option<(&DiagramId, &str)> {
        self.opens(&self.opener_element_at(p)?.el)
    }

    /// The element under the pointer that opens a diagram, while nothing is being dragged:
    /// the one a click opens while viewing, or selects while editing.
    fn link_hovered(&self, ui: &Ui, response: &egui::Response, xf: Transform) -> Option<&Laid<T>> {
        if !response.hovered() || !matches!(self.drag, Drag::None) {
            return None;
        }
        let p = xf.world(ui.input(|i| i.pointer.hover_pos())?);
        if self.viewing {
            self.opener_element_at(p)
        } else {
            Self::element_at(&self.eng, p).filter(|e| self.opens(&e.el).is_some())
        }
    }

    /// The mark that says an element opens a diagram, in the colour of its name, with thicker
    /// lines when `bold`.
    fn link_mark_for(&self, element: &Laid<T>, bold: bool) -> Node {
        let scene = T::scene(&self.eng, std::slice::from_ref(element), None);
        let color = first_text_color(&scene.nodes, &scene.text_color)
            .unwrap_or_else(|| scene.text_color.clone());
        link_mark(self.link_mark_place(element), &color, bold)
    }

    /// Where `element`'s link mark goes: where its type puts it, or, while the perspective
    /// shown badges it, below the badge on its top-right corner, so the badge doesn't cover it.
    fn link_mark_place(&self, element: &Laid<T>) -> Point {
        let at = T::link_mark_at(&self.eng, element);
        let badged = self
            .perspective
            .as_deref()
            .is_some_and(|name| matches!(T::perspective_of(element, name), Some(Some(_))));
        if !badged {
            return at;
        }
        let below = element.rect.y + badge_height() / 2.0 + hiero_core::look::LINK_MARK_GAP;
        Point::new(at.x, at.y.max(below))
    }

    /// Shows the mark in the top-right corner of each element in `elements` that opens a
    /// diagram. They're made again only when the content changes or while dragging.
    fn paint_link_marks(
        &mut self,
        painter: &egui::Painter,
        scene: &Scene,
        xf: Transform,
        elements: &[Laid<T>],
        dragging: bool,
        hidden: &std::collections::BTreeSet<ElementId>,
    ) {
        let changes = self.eng.changes();
        let marks = match &self.link_marks {
            Some((made, was_hidden, perspective, marks))
                if !dragging
                    && *made == changes
                    && was_hidden == hidden
                    && *perspective == self.perspective =>
            {
                marks.clone()
            }
            _ => {
                // None on what its tags hide, which is faint or not drawn.
                let marks: Vec<Node> = elements
                    .iter()
                    .filter(|e| self.opens(&e.el).is_some() && !hidden.contains(&e.el.id))
                    .map(|e| self.link_mark_for(e, false))
                    .collect();
                self.link_marks = (!dragging).then(|| {
                    (
                        changes,
                        hidden.clone(),
                        self.perspective.clone(),
                        marks.clone(),
                    )
                });
                marks
            }
        };
        let dark = dark_canvas(painter.ctx());
        paint_nodes(painter, scene, &marks, xf, &mut self.cache, dark);
    }

    /// Thickens the lines of the hovered element that opens a diagram, and its mark.
    fn paint_link_hover(
        &mut self,
        painter: &egui::Painter,
        xf: Transform,
        response: &egui::Response,
        ui: &Ui,
    ) {
        let Some(element) = self.link_hovered(ui, response, xf) else {
            return;
        };
        let scene = T::scene(&self.eng, std::slice::from_ref(element), None);
        let mut nodes = outlines(&scene.nodes, HOVER_EXTRA_WIDTH);
        nodes.push(self.link_mark_for(element, true));
        paint_nodes(
            painter,
            &scene,
            &nodes,
            xf,
            &mut self.cache,
            dark_canvas(ui.ctx()),
        );
    }
}

/// Whether the focus target still exists after a removal.
trait FocusExists {
    fn element_exists_focus(&self, focus: &Focus) -> bool;
}

impl<T: DiagramType> FocusExists for Engine<T> {
    fn element_exists_focus(&self, focus: &Focus) -> bool {
        match focus {
            Focus::Element(id) | Focus::Handle(id, _) => self.element(id).is_some(),
            Focus::End(id, _) => self.connection(id).is_some(),
            Focus::Canvas => true,
        }
    }
}

/// The editor without its diagram type, as the app holds it.
pub trait DiagramEditor {
    fn ui(&mut self, ui: &mut Ui);
    fn take_changes(&mut self) -> Vec<Change>;
    fn content(&self) -> StoredContent;
    fn replace_content(&mut self, content: &StoredContent) -> Result<(), ContentError>;
    fn set_colors(&mut self, overrides: &BTreeMap<String, String>);
    fn set_line_weight(&mut self, weight: LineWeight);
    /// Sets the diagram's sub type and its type's own fields, such as a C4 diagram's
    /// `compact`, which can change how it's drawn and what it allows.
    fn set_settings(&mut self, settings: hiero_core::engine::DiagramSettings);
    fn scene(&self) -> Scene;
    fn has_content(&self) -> bool;
    fn show_help(&mut self) -> &mut bool;
    /// Whether it's only being looked at, with nothing to change.
    fn viewing(&self) -> bool;
    fn set_viewing(&mut self, viewing: bool);
    /// Sets the version the legend shown while viewing names, such as "Version 3".
    fn set_legend_version(&mut self, version: &str);
    /// Sets the diagram's tags and scenes.
    fn set_tags(
        &mut self,
        tags: &[hiero_core::tags::DiagramTag],
        scenes: &[hiero_core::tags::DiagramScene],
    );
    /// Zooms in `steps` steps, or out with `steps` below 0, around the middle of the canvas.
    fn zoom_by(&mut self, steps: i32);
    /// Zooms back to the canvas's own size.
    fn reset_zoom(&mut self);
    /// Draws the canvas `percent` large, within the zoom's limits.
    fn set_zoom_percent(&mut self, percent: u32);
    /// The diagram's tags, as ids and names, in their order.
    fn tag_names(&self) -> Vec<(String, String)>;
    /// The tag being applied by clicking elements, if any.
    fn applying_tag(&self) -> Option<String>;
    /// Starts applying the tag `id` by clicking elements, or stops with `None`.
    fn apply_tag(&mut self, id: Option<&str>);
    /// The names of the perspectives the diagram's elements have, in alphabetical order, for
    /// the toolbar's Perspective button; none for a diagram whose type has no perspectives.
    fn perspective_names(&self) -> Vec<String> {
        Vec::new()
    }
    /// The perspective shown, if any.
    fn perspective(&self) -> Option<String> {
        None
    }
    /// Shows the perspective `name`, or none.
    fn set_perspective(&mut self, _name: Option<&str>) {}
    /// How large the canvas is drawn, as a whole percentage.
    fn zoom_percent(&self) -> u32;
    /// The zoom to remember as the user's own: none while it's the one a scene's camera set.
    fn zoom_to_remember(&self) -> Option<u32>;
    /// Zooms out to fit the diagram when the canvas is first drawn, if it's being viewed then
    /// and doesn't fit: for a diagram with no zoom of its own yet.
    fn fit_when_first_viewed(&mut self);
    /// Whether there's further to zoom in, and further to zoom out.
    fn can_zoom(&self) -> (bool, bool);
    fn announcement(&self) -> &str;
    fn set_announcement(&mut self, text: String);
    /// A message to show, such as why the clipboard couldn't be pasted. Taken once.
    fn take_notice(&mut self) -> Option<String>;
    fn set_diagram_names(&mut self, names: BTreeMap<DiagramId, String>);
    fn take_request(&mut self) -> Option<DiagramRequest>;
    fn link_diagram(&mut self, element: &ElementId, diagram: Option<DiagramId>) -> bool;
    /// Selects the first element named `label`, such as for checking the editor.
    fn select_by_label(&mut self, label: &str);
    /// Whether the diagram's type offers Auto Arrange.
    fn can_lay_out(&self) -> bool;
    /// Arranges every element again, as one change Undo takes back, or says why it didn't.
    fn lay_out_again(&mut self);
    /// The diagram's own fields, for an editor that keeps them, such as a C4 model's
    /// workspace. None for one that leaves them to the diagram.
    fn fields(&self) -> Option<BTreeMap<String, serde_json::Value>> {
        None
    }
    /// Puts the diagram's own fields in place, such as for undo, for an editor that keeps them.
    fn set_fields(&mut self, _fields: &BTreeMap<String, serde_json::Value>) {}
    /// Sets the diagram's name and description, which an editor may show.
    fn set_meta(&mut self, _name: &str, _description: Option<&str>) {}
    /// The diagram's name and description typed in its properties, with nothing selected.
    /// Taken once, with the changes.
    fn take_details(&mut self) -> Option<DetailsEdit> {
        None
    }
    /// A new name for the diagram, from a change made in the editor, such as a sequence
    /// diagram's DSL's title. Taken once, with the changes.
    fn take_name(&mut self) -> Option<String> {
        None
    }
    /// Applies what's typed and not yet applied, such as a sequence diagram's DSL, before the
    /// diagram is saved as a version; false when it can't be, and the editor says why.
    fn apply_typed(&mut self) -> bool {
        true
    }
    /// Whether the editor keeps its own zoom, such as a C4 model's, one for each of its views,
    /// rather than the app keeping one for the diagram.
    fn keeps_own_zoom(&self) -> bool {
        false
    }
    /// Goes back a step within the diagram, such as to the view of a C4 model a link was
    /// followed from; false when there's no such step, and Back leaves the diagram.
    fn go_back(&mut self) -> bool {
        false
    }
    /// Shown after the diagram's name in the header, such as the view of a C4 model being
    /// edited.
    fn section_title(&self) -> Option<String> {
        None
    }
    /// The editor's own buttons, after the page's in the toolbar, such as a C4 model's Add
    /// Person while its model is edited.
    fn toolbar_ui(&mut self, _ui: &mut Ui) {}
    /// The formatting controls the toolbar shows for what's selected, while editing.
    fn formatting(&self) -> Formatting {
        Formatting::default()
    }
    /// Uses one of the toolbar's formatting controls.
    fn apply_format(&mut self, _format: &Format) {}
    /// Whether anything is selected on the canvas, or None while no canvas is shown, such as
    /// on a sequence diagram's DSL tab.
    fn canvas_selection(&self) -> Option<bool> {
        None
    }
    /// The editor itself, for the app to reach what only its own type does.
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        None
    }
}

impl<T: DiagramView> DiagramEditor for Editor<T> {
    /// The formatting controls for what's selected, while editing: a bending arrow's line style,
    /// or what the type offers for an element selected alone.
    fn formatting(&self) -> Formatting {
        if self.viewing {
            return Formatting::default();
        }
        if let Some(id) = &self.eng.selected_connection {
            return Formatting {
                routing: self.selected_bend().map(|b| b.line.geometry.routing),
                arrow: self
                    .eng
                    .connection(id)
                    .map(|c| T::arrow_formatting(&self.eng, c))
                    .unwrap_or_default(),
                ..Formatting::default()
            };
        }
        self.eng
            .selected()
            .map(|element| Formatting {
                element: T::element_formatting(&self.eng, element),
                ..Formatting::default()
            })
            .unwrap_or_default()
    }

    /// Uses a formatting control on what's selected, as one undo step.
    fn apply_format(&mut self, format: &Format) {
        if self.viewing {
            return;
        }
        if let Format::Routing(routing) = *format {
            if let Some(bend) = self.selected_bend() {
                self.act(None, routing_change(&bend, routing));
            }
            return;
        }
        if format.is_arrow() {
            let Some(connection) = self
                .eng
                .selected_connection
                .as_ref()
                .and_then(|id| self.eng.connection(id))
            else {
                return;
            };
            let Some(props) = T::with_arrow_format(&self.eng, connection, format) else {
                return;
            };
            if props == connection.props || T::validate_arrow(&props).is_err() {
                return;
            }
            let id = connection.id.clone();
            self.act(None, move |eng| eng.set_connection_props(&id, props));
            return;
        }
        let Some(element) = self.eng.selected().cloned() else {
            return;
        };
        let Some(with) = T::with_format(&self.eng, &element, format) else {
            return;
        };
        if T::validate_element(&with).is_err() {
            return;
        }
        let id = element.id().clone();
        let parent = element.el.parent_id.clone();
        self.act(None, move |eng| T::apply_element(eng, &id, with, parent));
    }

    fn canvas_selection(&self) -> Option<bool> {
        Some(!self.eng.selection.is_empty() || self.eng.selected_connection.is_some())
    }

    fn set_meta(&mut self, name: &str, description: Option<&str>) {
        self.meta = (name.to_owned(), description.map(str::to_owned));
    }

    fn take_details(&mut self) -> Option<DetailsEdit> {
        self.details_typed.take()
    }

    /// The sidebar on the left, the canvas filling the rest. While editing, the sidebar shows
    /// either the palette (and the tags) or the selected element's or arrow's properties, on
    /// two tabs, at a steady width, so the canvas doesn't shift.
    fn ui(&mut self, ui: &mut Ui) {
        let _ = self.ui_beside(ui);
    }

    /// The changes made since last asked.
    fn take_changes(&mut self) -> Vec<Change> {
        std::mem::take(&mut self.outbox)
    }

    fn content(&self) -> StoredContent {
        StoredContent::from_typed(self.eng.elements(), self.eng.connections())
    }

    /// Replaces the content, such as for undo or a change made elsewhere. Isn't reported as a
    /// change.
    fn replace_content(&mut self, content: &StoredContent) -> Result<(), ContentError> {
        let (elements, connections) = content.to_typed()?;
        self.eng.replace_content(elements, connections);
        self.drag = Drag::None;
        Ok(())
    }

    fn set_colors(&mut self, overrides: &BTreeMap<String, String>) {
        self.eng.set_colors(T::Colors::from_overrides(overrides));
    }

    fn set_line_weight(&mut self, weight: LineWeight) {
        self.eng.set_line_weight(weight);
    }

    fn can_lay_out(&self) -> bool {
        T::AUTO_ARRANGE
    }

    fn lay_out_again(&mut self) {
        let mut moved = false;
        self.act(None, |eng| moved = eng.lay_out_again());
        if !moved {
            self.notice = Some(self.eng.announcement.clone());
        }
    }

    fn set_settings(&mut self, settings: hiero_core::engine::DiagramSettings) {
        if *self.eng.settings() != settings {
            self.eng.set_settings(settings);
            self.scene_cache = None;
            self.tag.cache.clear();
        }
    }

    /// The diagram as stored, drawn.
    fn scene(&self) -> Scene {
        T::scene(&self.eng, self.eng.layout(), None)
    }

    fn has_content(&self) -> bool {
        !self.eng.elements().is_empty()
    }

    fn viewing(&self) -> bool {
        self.viewing
    }

    /// Starts or stops viewing. Viewing drops the selection and anything being dragged, so
    /// nothing is left half done.
    fn set_viewing(&mut self, viewing: bool) {
        if viewing {
            self.eng.clear_selection();
            self.drag = Drag::None;
            self.focus = Focus::Canvas;
            self.selection_before_focus = None;
        }
        if viewing != self.viewing {
            // Viewing shows the legend, and editing doesn't.
            self.scene_cache = None;
            self.tag.viewing_changed();
        }
        self.viewing = viewing;
    }

    /// Sets the version the legend shown while viewing names, such as "Version 3" or "Draft
    /// after version 3".
    fn set_legend_version(&mut self, version: &str) {
        if self.legend_version != version {
            version.clone_into(&mut self.legend_version);
            self.scene_cache = None;
            self.tag.cache.clear();
        }
    }

    /// Zooms in `steps` steps, or out with `steps` below 0, around the middle of the canvas, as
    /// the toolbar's zoom buttons do. Before the canvas has been shown it only changes the zoom.
    fn zoom_by(&mut self, steps: i32) {
        self.zoom_toward(zoom_by_keys(self.view.zoom, steps));
    }

    fn set_tags(
        &mut self,
        tags: &[hiero_core::tags::DiagramTag],
        scenes: &[hiero_core::tags::DiagramScene],
    ) {
        Editor::set_tags(self, tags, scenes);
    }

    /// Zooms back to the canvas's own size, as the toolbar's zoom does.
    fn reset_zoom(&mut self) {
        self.zoom_toward(ZOOM_DEFAULT);
    }

    /// Draws the canvas `percent` large, within the zoom's limits, such as the zoom it was last
    /// drawn at.
    fn set_zoom_percent(&mut self, percent: u32) {
        #[expect(clippy::cast_precision_loss, reason = "a percentage")]
        self.zoom_toward(percent as f32 / 100.0);
    }

    fn tag_names(&self) -> Vec<(String, String)> {
        self.tag
            .tags
            .iter()
            .map(|t| (t.id.clone(), t.name.clone()))
            .collect()
    }

    fn applying_tag(&self) -> Option<String> {
        Editor::applying_tag(self).map(str::to_owned)
    }

    /// The names of the perspectives the diagram's elements have, in alphabetical order.
    fn perspective_names(&self) -> Vec<String> {
        let mut names = T::perspectives(&self.eng);
        names.sort_by_key(|n| n.to_lowercase());
        names
    }

    fn perspective(&self) -> Option<String> {
        Editor::perspective(self).map(str::to_owned)
    }

    /// Shows the perspective `name`, or none, as choosing it on the page's toolbar does, and
    /// says so to screen readers.
    fn set_perspective(&mut self, name: Option<&str>) {
        let name = name.map(str::to_owned);
        if self.perspective != name {
            self.eng.announcement = match &name {
                Some(name) => format!("Showing the {name} perspective."),
                None => "Showing no perspective.".into(),
            };
        }
        self.perspective = name;
    }

    /// Starts applying the tag `id` to elements by clicking them, or stops with `None`.
    fn apply_tag(&mut self, id: Option<&str>) {
        let tag = id.and_then(|id| self.tag.tags.iter().find(|t| t.id == id));
        if tag.map(|t| t.id.as_str()) == self.tag.applying.as_deref() {
            return;
        }
        self.tag.applying = tag.map(|t| t.id.clone());
        self.eng.announcement = match tag {
            Some(tag) => format!(
                "Applying {}: select {} to put them in it or take them out. Press Escape or select empty canvas to stop.",
                tag.name,
                if T::ID.tags_hold_arrows() {
                    T::ID.arrow_noun().many
                } else {
                    "elements"
                }
            ),
            None => "Stopped applying the tag.".into(),
        };
    }

    /// How large the canvas is drawn, as a whole percentage.
    fn zoom_percent(&self) -> u32 {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the zoom is between 10% and 200%"
        )]
        let percent = (self.view.zoom * 100.0).round() as u32;
        percent
    }

    /// The zoom to remember as the user's own: none while it's the one the camera set.
    fn zoom_to_remember(&self) -> Option<u32> {
        (self.tag.camera_view.map(|v| v.zoom) != Some(self.view.zoom)).then(|| self.zoom_percent())
    }

    fn fit_when_first_viewed(&mut self) {
        self.fit_pending = true;
    }

    /// Whether there's further to zoom in, and further to zoom out.
    fn can_zoom(&self) -> (bool, bool) {
        (
            self.view.zoom < ZOOM_MAX - 1e-3,
            self.view.zoom > ZOOM_MIN + 1e-3,
        )
    }

    fn show_help(&mut self) -> &mut bool {
        &mut self.show_help
    }

    fn announcement(&self) -> &str {
        &self.eng.announcement
    }

    fn set_announcement(&mut self, text: String) {
        self.eng.announcement = text;
    }

    fn take_notice(&mut self) -> Option<String> {
        self.notice.take()
    }

    /// The names of the diagrams elements can open, so they can show the one they open and
    /// link to others. A link to a diagram not here is dead: it counts as no link.
    fn set_diagram_names(&mut self, names: BTreeMap<DiagramId, String>) {
        self.diagram_names = names;
        self.link_marks = None;
    }

    /// What the app was asked to do since last asked.
    fn take_request(&mut self) -> Option<DiagramRequest> {
        self.request.take()
    }

    /// Makes an element open `diagram`, or nothing, as an undoable change. Returns false when
    /// there's no such element.
    fn link_diagram(&mut self, element: &ElementId, diagram: Option<DiagramId>) -> bool {
        if self.eng.element(element).is_none() {
            return false;
        }
        let element = element.clone();
        self.act(None, move |eng| {
            eng.replace(&element, |mut e| {
                e.sub_diagram_id = diagram;
                e
            });
        });
        true
    }

    fn select_by_label(&mut self, label: &str) {
        if let Some(id) = self
            .eng
            .elements()
            .iter()
            .find(|e| e.label == label)
            .map(|e| e.id.clone())
        {
            self.eng.select(&id);
            self.focus = Focus::Element(id);
        }
    }
}

/// Clears what's typed in a field, such as after a change from elsewhere.
pub fn forget_field(ui: &Ui, id: Id) {
    widgets::reset_field(ui, id);
}

#[cfg(test)]
mod tests;
