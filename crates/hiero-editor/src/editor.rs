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

mod inline;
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

    pub fn content(&self) -> StoredContent {
        StoredContent::from_typed(self.eng.elements(), self.eng.connections())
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

    /// The changes made since last asked.
    pub fn take_changes(&mut self) -> Vec<Change> {
        std::mem::take(&mut self.outbox)
    }

    /// Replaces the content, such as for undo or a change made elsewhere. Isn't reported as a
    /// change.
    pub fn replace_content(&mut self, content: &StoredContent) -> Result<(), ContentError> {
        let (elements, connections) = content.to_typed()?;
        self.eng.replace_content(elements, connections);
        self.drag = Drag::None;
        Ok(())
    }

    pub fn set_colors(&mut self, overrides: &BTreeMap<String, String>) {
        self.eng.set_colors(T::Colors::from_overrides(overrides));
    }

    pub fn set_line_weight(&mut self, weight: LineWeight) {
        self.eng.set_line_weight(weight);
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

    pub fn viewing(&self) -> bool {
        self.viewing
    }

    /// The names of the perspectives the diagram's elements have, in alphabetical order.
    pub fn perspective_names(&self) -> Vec<String> {
        let mut names = T::perspectives(&self.eng);
        names.sort_by_key(|n| n.to_lowercase());
        names
    }

    /// The perspective shown, if any.
    pub fn perspective(&self) -> Option<&str> {
        self.perspective.as_deref()
    }

    /// Shows the perspective `name`, or none, as choosing it on the page's toolbar does, and
    /// says so to screen readers.
    pub fn set_perspective(&mut self, name: Option<&str>) {
        let name = name.map(str::to_owned);
        if self.perspective != name {
            self.eng.announcement = match &name {
                Some(name) => format!("Showing the {name} perspective."),
                None => "Showing no perspective.".into(),
            };
        }
        self.perspective = name;
    }

    /// The arrows of the diagram drawn alone: its scene less the same scene drawn without
    /// arrows. Made again only when the content changes, or while dragging.
    fn arrows_alone(&mut self, displayed: &[Laid<T>], dragging: bool) -> Scene {
        let changes = self.eng.changes();
        if !dragging
            && let Some((c, scene)) = &self.arrows_cache
            && *c == changes
        {
            return scene.clone();
        }
        let slide = self.slide();
        let with = T::scene(&self.eng, displayed, slide);
        let without = T::scene(
            &self.eng.only(|_| true, true).drawing_arrows(|_| false),
            displayed,
            slide,
        );
        let arrows = with.without(&without);
        if !dragging {
            self.arrows_cache = Some((changes, arrows.clone()));
        }
        arrows
    }

    /// Where `element`'s badge is drawn for the perspective shown, in canvas pixels, if it has
    /// one: centred on its top-right corner, as wide as its text in bold at the arrows' text
    /// size, with its padding.
    pub(super) fn badge_rect(&self, element: &Laid<T>) -> Option<Rect> {
        let name = self.perspective.as_deref()?;
        let Some(Some(perspective)) = T::perspective_of(element, name) else {
            return None;
        };
        let text = hiero_core::perspectives::badge_text(&perspective);
        let width = hiero_core::text::MeasureText::width(
            hiero_core::text::font_metrics(),
            text,
            hiero_core::look::ARROW_LABEL_SIZE,
            hiero_core::text::Weight::Bold,
        ) + 2.0 * badge_padding();
        let height = badge_height();
        let corner = T::badge_corner(&self.eng, element);
        Some(Rect::new(
            corner.x - width / 2.0,
            corner.y - height / 2.0,
            width,
            height,
        ))
    }

    /// With a perspective shown, the ids of the elements faded for not having it, and those
    /// badged, each with what its badge says and how opaque it's drawn now (see
    /// [`Editor::paint_perspective`]).
    pub fn perspective_marks(&self, now: f64) -> (Vec<ElementId>, Vec<(ElementId, String, f32)>) {
        let Some(name) = &self.perspective else {
            return (Vec::new(), Vec::new());
        };
        let displayed = self.displayed();
        let (faded, badged) = self.marks_of(name, &displayed, &self.hidden_now(), now);
        (
            faded.into_iter().map(|e| e.id().clone()).collect(),
            badged
                .into_iter()
                .map(|(e, p, opacity)| {
                    let text = hiero_core::perspectives::badge_text(&p).to_owned();
                    (e.id().clone(), text, opacity)
                })
                .collect(),
        )
    }

    /// Of `displayed`, the elements faded for not having the perspective `name`, and those
    /// badged with it, each with how opaque its badge is drawn at `now`. While tags or scenes
    /// hide some elements (`hidden`), or a scene is shown, they decide what's seen: a badge is
    /// drawn as its element is, faint with it when a scene hides it and fading in and out with
    /// it, and gone with it when tags hide it; and none is faded for want of the perspective.
    fn marks_of<'a>(
        &self,
        name: &str,
        displayed: &'a [Laid<T>],
        hidden: &tags::Hidden,
        now: f64,
    ) -> PerspectiveMarks<'a, T> {
        let scenes_in_play = !hidden.is_empty() || self.active_scene().is_some();
        let mut faded = Vec::new();
        let mut badged = Vec::new();
        for element in displayed {
            match T::perspective_of(element, name) {
                Some(Some(perspective)) => {
                    if let Some(opacity) = self.opacity_of(element, hidden, now) {
                        badged.push((element, perspective, opacity));
                    }
                }
                Some(None) if !scenes_in_play => faded.push(element),
                _ => {}
            }
        }
        (faded, badged)
    }

    /// With a perspective chosen, fades each element that hasn't it, and badges each that has
    /// it with its value, or its name when it has none, as [`Editor::marks_of`] picks them, at
    /// `now`. Every fade is painted before any badge, so a badge reaching over a faded
    /// neighbour stays whole. A badge is in the accent colour, or in its perspective's own
    /// colour, with a dashed border when it says so: a badge without a colour then has the
    /// page's colours inside an accent border.
    #[allow(clippy::too_many_arguments)] // reason: the canvas's paint state, passed on as is
    fn paint_perspective(
        &mut self,
        painter: &egui::Painter,
        xf: Transform,
        displayed: &[Laid<T>],
        hidden: &tags::Hidden,
        now: f64,
        ui: &Ui,
        dragging: bool,
        dark: bool,
    ) {
        let Some(name) = &self.perspective else {
            return;
        };
        let name = name.clone();
        let (faded, badged) = self.marks_of(&name, displayed, hidden, now);
        let paper = ui.visuals().extreme_bg_color;
        let any_faded = !faded.is_empty();
        for element in faded {
            let drawn = xf.rect(T::drawn_rect(&self.eng, element)).expand(2.0);
            // What's drawn over it, such as the components an application holds, fades or
            // not on its own, as its perspective says, so the fade leaves it out.
            let index = displayed
                .iter()
                .position(|e| e.id() == element.id())
                .unwrap_or(displayed.len());
            let above: Vec<egui::Rect> = displayed[index + 1..]
                .iter()
                .map(|e| xf.rect(T::drawn_rect(&self.eng, e)))
                .filter(|r| r.intersects(drawn))
                .collect();
            let color = paper.gamma_multiply(0.7);
            if above.is_empty() {
                painter.rect_filled(drawn, 4, color);
            } else {
                let mut mesh = egui::Mesh::default();
                for cell in uncovered(drawn, &above) {
                    mesh.add_colored_rect(cell, color);
                }
                painter.add(egui::Shape::mesh(mesh));
            }
        }
        // Only elements fade, as in the prototype: the arrows are drawn again over the fades,
        // so none is dimmed where it crosses a faded element, or its label cut at its edge.
        if any_faded {
            let arrows = self.arrows_alone(displayed, dragging);
            let hide = self.inline_hidden();
            paint_scene_hiding(painter, &arrows, xf, &mut self.cache, 1.0, dark, &hide);
        }
        let colors = palette(ui);
        // In the arrows' text's font and size, scaled with the zoom as it is.
        let font_size = xf.len(hiero_core::look::ARROW_LABEL_SIZE);
        if font_size < 1.0 {
            return;
        }
        let border_width = xf.len(BADGE_BORDER);
        for (element, perspective, opacity) in badged {
            let (fill, border, text) = match perspective.color {
                Some(color) => {
                    let (fill, border) = color.colors();
                    (
                        crate::widgets::shown_color(ui, fill),
                        Some(crate::widgets::shown_color(ui, border)),
                        crate::widgets::shown_color(ui, BADGE_TEXT),
                    )
                }
                // Neutral, as the canvas's text and paper are, not the app's accent.
                None if perspective.dashed => (paper, Some(colors.text), colors.text),
                None => (colors.text, None, paper),
            };
            // The badge is on its own box's top-right corner, not above what stands on it.
            let Some(at) = self.badge_rect(element) else {
                continue;
            };
            let badge = xf.rect(at);
            let galley = painter.layout_no_wrap(
                hiero_core::perspectives::badge_text(&perspective).to_owned(),
                crate::fonts::font_id(font_size, hiero_core::text::Weight::Bold),
                text.gamma_multiply(opacity),
            );
            let radius = badge.height() / 2.0;
            painter.rect_filled(badge, radius, fill.gamma_multiply(opacity));
            if let Some(border) = border {
                let stroke = egui::Stroke::new(border_width, border.gamma_multiply(opacity));
                let edge = badge.shrink(border_width / 2.0);
                if perspective.dashed {
                    let dash = border_width * 2.5;
                    painter.extend(egui::Shape::dashed_line(
                        &pill(edge),
                        stroke,
                        dash,
                        dash * 0.6,
                    ));
                } else {
                    painter.rect_stroke(
                        edge,
                        edge.height() / 2.0,
                        stroke,
                        egui::StrokeKind::Middle,
                    );
                }
            }
            let at = badge.center() - galley.size() / 2.0;
            painter.galley(at, galley, text.gamma_multiply(opacity));
        }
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

    /// Starts or stops viewing. Viewing drops the selection and anything being dragged, so
    /// nothing is left half done.
    pub fn set_viewing(&mut self, viewing: bool) {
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

    /// The formatting controls for what's selected, while editing: a bending arrow's line style,
    /// or what the type offers for an element selected alone.
    pub fn formatting(&self) -> Formatting {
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
    pub fn apply_format(&mut self, format: &Format) {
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

    /// Sets the version the legend shown while viewing names, such as "Version 3" or "Draft
    /// after version 3".
    pub fn set_legend_version(&mut self, version: &str) {
        if self.legend_version != version {
            version.clone_into(&mut self.legend_version);
            self.scene_cache = None;
            self.tag.cache.clear();
        }
    }

    /// The names of the diagrams elements can open, so they can show the one they open and
    /// link to others. A link to a diagram not here is dead: it counts as no link.
    pub fn set_diagram_names(&mut self, names: BTreeMap<DiagramId, String>) {
        self.diagram_names = names;
        self.link_marks = None;
    }

    /// What the app was asked to do since last asked.
    pub fn take_request(&mut self) -> Option<DiagramRequest> {
        self.request.take()
    }

    /// Makes an element open `diagram`, or nothing, as an undoable change. Returns false when
    /// there's no such element.
    pub fn link_diagram(&mut self, element: &ElementId, diagram: Option<DiagramId>) -> bool {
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

    /// The diagram as stored, drawn.
    pub fn scene(&self) -> Scene {
        T::scene(&self.eng, self.eng.layout(), None)
    }

    // Layout of the editor

    /// The sidebar on the left, the canvas filling the rest. While editing, the sidebar shows
    /// either the palette (and the tags) or the selected element's or arrow's properties, on
    /// two tabs, at a steady width, so the canvas doesn't shift.
    pub fn ui(&mut self, ui: &mut Ui) {
        let _ = self.ui_beside(ui);
    }

    /// As [`Editor::ui`]; when the page shows the properties itself (see
    /// [`Editor::set_properties_panel`]) and the Properties tab is showing, where on the sidebar
    /// to draw them.
    pub fn ui_beside(&mut self, ui: &mut Ui) -> Option<egui::Rect> {
        let panels = panels(ui.ctx());
        if !self.viewing {
            self.palette_keys(ui);
            self.follow_side_tab(panels.locked);
        }
        let mut slot = None;
        // The editor reaches the window's edges, past the page's 8pt margin. Content lines up
        // with the logo, that margin and CONTENT_INSET in from the edge.
        let inset = crate::theme::CONTENT_INSET + 8;
        if self.show_help {
            egui::Frame::new()
                .inner_margin(egui::Margin {
                    left: inset,
                    ..Default::default()
                })
                .show(ui, |ui| {
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(if self.viewing { VIEW_HELP } else { T::HELP });
                    });
                });
            ui.add_space(4.0);
        }
        let palette_frame = egui::Frame::side_top_panel(ui.style()).inner_margin(egui::Margin {
            left: inset,
            right: inset,
            top: 2,
            bottom: 2,
        });
        // The bar is just wide enough for the longest name, "Load Balancer". Its id carries
        // the default width, so a width saved before the default changed is dropped, and a
        // second part, so the widths the scene buttons once pushed it to are dropped too.
        const ELEMENTS_WIDTH: u16 = 149;
        // While viewing, the canvas has the whole width, but for the tags or scenes when the
        // diagram has some.
        let perspectives = self.perspective_names();
        if !perspectives.contains(&self.perspective.clone().unwrap_or_default()) {
            self.perspective = None;
        }
        // While editing, wide enough for the properties, as the prototype's 18rem.
        const SIDEBAR_WIDTH: f32 = 290.0;
        if !self.viewing {
            // No margin on the right: what scrolls keeps it inside, so its scroll bar runs at
            // the panel's edge rather than over the fields.
            let sidebar_frame = palette_frame.inner_margin(egui::Margin {
                left: inset,
                right: 0,
                top: 2,
                bottom: 2,
            });
            let docked = panels.docked;
            egui::Panel::left(self.salt.with("sidebar"))
                .frame(sidebar_frame)
                .resizable(true)
                .default_size(SIDEBAR_WIDTH)
                .size_range(220.0..=480.0)
                .show(ui, |ui| {
                    // The panel keeps the width of what's in it, and the tabs are only as wide
                    // as their names: filled, so it keeps its own.
                    ui.set_min_width(ui.available_width());
                    ui.add_space(4.0);
                    // Docked, the Properties have a panel of their own, and this one no tabs.
                    if docked {
                        self.elements_ui(ui);
                        return;
                    }
                    // As the tabs of a page's bar, such as a C4 model's Views and Properties.
                    // With the padlock that keeps the tab chosen at their right.
                    sidebar_content(ui, |ui| {
                        ui.horizontal(|ui| {
                            for (tab, label) in [
                                (SideTab::Elements, "Elements"),
                                (SideTab::Properties, "Properties"),
                            ] {
                                if crate::theme::bar_tab(ui, label, self.side_tab == tab).clicked()
                                {
                                    self.side_tab = tab;
                                }
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if lock_button(ui, panels.locked).clicked() {
                                        set_panels(
                                            ui.ctx(),
                                            Panels {
                                                locked: !panels.locked,
                                                ..panels
                                            },
                                        );
                                    }
                                },
                            );
                        })
                    });
                    ui.add_space(10.0);
                    match self.side_tab {
                        SideTab::Elements => self.elements_ui(ui),
                        SideTab::Properties => slot = self.properties_ui(ui),
                    }
                });
            if docked {
                // On the right, as wide as the sidebar, its content in from the canvas by a
                // little and from the window's edge as the sidebar's is.
                let properties_frame = sidebar_frame.inner_margin(egui::Margin {
                    left: 8,
                    right: 0,
                    top: 2,
                    bottom: 2,
                });
                egui::Panel::right(self.salt.with("properties"))
                    .frame(properties_frame)
                    .resizable(true)
                    .default_size(SIDEBAR_WIDTH)
                    .size_range(220.0..=480.0)
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.add_space(4.0);
                        slot = self.properties_ui(ui);
                    });
            }
        } else if self.tag.has_any() {
            egui::Panel::left(self.salt.with(("elements", ELEMENTS_WIDTH, 2)))
                .frame(palette_frame)
                .resizable(true)
                .default_size(f32::from(ELEMENTS_WIDTH))
                .size_range(134.0..=360.0)
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .auto_shrink(false)
                        .show(ui, |ui| self.tags_ui(ui));
                });
        }
        egui::CentralPanel::no_frame().show(ui, |ui| {
            let rect = ui.available_rect_before_wrap();
            self.follow_viewport(rect);
            self.canvas_ui(ui, rect);
            // A button let go this frame leaves a scroll waiting for the next one.
            if self.reveal_due || self.room_back > 0.0 {
                ui.ctx().request_repaint();
            }
            // A polite live region that isn't drawn: screen readers hear what each change did.
            let (_, status) = ui.allocate_exact_size(Vec2::ZERO, Sense::hover());
            let text = self.eng.announcement.clone();
            ui.ctx().accesskit_node_builder(status.id, |node| {
                node.set_role(egui::accesskit::Role::Status);
                node.set_live(egui::accesskit::Live::Polite);
                node.set_label(text);
            });
        });
        // Something selected on the canvas shows its properties on the next frame.
        if !self.viewing && self.properties_target() != self.side_target {
            ui.ctx().request_repaint();
        }
        slot
    }

    /// The palette, and the tags, scrolling.
    fn elements_ui(&mut self, ui: &mut Ui) {
        egui::ScrollArea::vertical()
            .id_salt("elements")
            .auto_shrink(false)
            .show(ui, |ui| {
                sidebar_content(ui, |ui| {
                    self.palette_ui(ui);
                    if self.tag.has_any() {
                        ui.add_space(12.0);
                        self.tags_ui(ui);
                    }
                });
            });
    }

    /// What's selected's properties, or the diagram's name and description when nothing is,
    /// scrolling; or, when the page shows the properties itself, where it's to draw them.
    fn properties_ui(&mut self, ui: &mut Ui) -> Option<egui::Rect> {
        if !self.properties_panel {
            return Some(ui.available_rect_before_wrap());
        }
        egui::ScrollArea::vertical()
            .id_salt("properties")
            .auto_shrink(false)
            .show(ui, |ui| {
                sidebar_content(ui, |ui| {
                    crate::theme::form_style(ui);
                    if self.properties_target().is_some() {
                        self.properties_body(ui);
                    } else if !self.viewing {
                        let (name, description) = &self.meta;
                        if let Some(edit) =
                            diagram_details_form(ui, self.salt, name, description.as_deref())
                        {
                            self.meta = (edit.name.clone(), edit.description.clone());
                            self.details_typed = Some(edit);
                        }
                    } else {
                        ui.label(
                            RichText::new("Select an element or arrow to edit its properties.")
                                .weak(),
                        );
                    }
                });
            });
        None
    }

    /// What the sidebar shows the properties of: the arrow or the element selected alone, by a
    /// key of its own.
    fn properties_target(&self) -> Option<String> {
        if let Some(id) = &self.eng.selected_connection {
            return Some(format!("arrow:{}", id.0));
        }
        self.eng.selected().map(|e| format!("element:{}", e.id().0))
    }

    /// The sidebar turns to the Properties when something else is selected, and back to the
    /// Elements when nothing is; in between, it stays on the tab chosen. When `locked`, it
    /// always stays.
    fn follow_side_tab(&mut self, locked: bool) {
        let target = self.properties_target();
        if target != self.side_target {
            if !locked {
                self.side_tab = if target.is_some() {
                    SideTab::Properties
                } else {
                    SideTab::Elements
                };
            }
            self.side_target = target;
        }
    }

    /// Keeps the selection in view when the canvas loses room on the right, as when the
    /// properties panel opens over an element near the right edge, by scrolling the canvas left;
    /// and scrolls back right by as much when the room comes back, as when the panel closes.
    ///
    /// It waits until no button is held: the panel opens as an element is pressed, and
    /// scrolling under the pointer then would turn the press into a move, dragging the element
    /// back under the panel.
    fn follow_viewport(&mut self, rect: egui::Rect) {
        if let Some(before) = self.viewport.replace(rect) {
            let change = rect.max.x - before.max.x;
            if change < -0.5 {
                self.reveal_due = true;
            } else if change > 0.5 {
                // Keeping the paper in reach may already move the canvas right into the new
                // room, at once; that counts toward scrolling back.
                let before = self.view.scroll.x;
                self.view.clamp(rect);
                let pushed = (self.view.scroll.x - before).max(0.0);
                self.panel_shift = (self.panel_shift - pushed).max(0.0);
                self.room_back += (change - pushed).max(0.0);
            }
        }
        if !matches!(self.drag, Drag::None) {
            return;
        }
        if self.room_back > 0.0 {
            let back = self.panel_shift.min(self.room_back);
            self.view.scroll.x += back;
            self.panel_shift -= back;
            self.room_back = 0.0;
            self.view.clamp(rect);
        }
        if std::mem::take(&mut self.reveal_due)
            && let Some((left, right)) = self.selection_span()
        {
            let moved = self.view.reveal_x(left, right, rect, 20.0);
            self.panel_shift = (self.panel_shift - moved).max(0.0);
        }
    }

    /// Where the selected element or arrow reaches across the canvas, in world pixels.
    #[allow(
        clippy::cast_possible_truncation,
        reason = "canvas pixels are at most 12000"
    )]
    fn selection_span(&self) -> Option<(f32, f32)> {
        if let Some(element) = self.eng.selected() {
            let r = T::drawn_rect(&self.eng, element);
            return Some((r.x as f32, r.right() as f32));
        }
        let id = self.eng.selected_connection.as_ref()?;
        let line = T::arrow_lines(&self.eng, self.eng.layout(), None)
            .into_iter()
            .find(|l| &l.id == id)?;
        let xs = [line.from.x, line.to.x]
            .into_iter()
            .chain(line.boxes.iter().flat_map(|b| [b.x, b.right()]));
        let (left, right) = xs.fold((f64::MAX, f64::MIN), |(l, r), x| (l.min(x), r.max(x)));
        Some((left as f32, right as f32))
    }

    /// A palette entry's key, a number or a letter, adds it where the pointer is on the canvas,
    /// as dropping it there would, or at a free spot when the pointer isn't on the canvas. Not
    /// while typing, under a dialog or a menu, nor with Ctrl, Cmd, or Alt held.
    fn palette_keys(&mut self, ui: &Ui) {
        // Only a text field's focus: egui's `egui_wants_keyboard_input` is any widget's, such
        // as the canvas's once it's clicked, or a palette button's. Nor under a dialog or an
        // open menu.
        let ctx = ui.ctx();
        if ctx.text_edit_focused()
            || ctx.memory(|m| m.top_modal_layer().is_some())
            || egui::Popup::is_any_open(ctx)
        {
            return;
        }
        let pressed = ui.input(|i| {
            i.events.iter().find_map(|event| match event {
                egui::Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } if !(modifiers.command || modifiers.ctrl || modifiers.alt) => {
                    palette_entry_for_key(*key)
                }
                _ => None,
            })
        });
        let pointer = ui.input(|i| i.pointer.latest_pos());
        let at = self
            .viewport
            .zip(pointer)
            .filter(|(viewport, p)| viewport.contains(*p))
            .map(|(viewport, p)| self.view.transform(viewport).world(p));
        // One of the type's other entries, such as a note.
        let kinds = T::palette().len();
        if let Some(extra) = pressed
            .and_then(|index| index.checked_sub(kinds))
            .filter(|i| {
                T::palette_extras(&self.eng)
                    .get(*i)
                    .is_some_and(|e| e.enabled)
            })
        {
            self.act(None, |eng| T::add_palette_extra(eng, extra, at));
            self.focus = Focus::Canvas;
            return;
        }
        let Some(kind) = pressed.and_then(|index| {
            self.offered_entries()
                .into_iter()
                .find(|(i, ..)| *i == index)
                .map(|(_, kind, _)| kind)
        }) else {
            return;
        };
        match at {
            Some(point) => self.act(None, |eng| eng.palette_drop_entry(kind, point)),
            None => self.act(None, |eng| eng.add_entry_at_free_position(kind)),
        }
        if let Some(id) = self.eng.selected_id().cloned() {
            self.focus = Focus::Element(id);
        }
    }

    /// The colour of the palette entry at `index`: the one set for it, or the type's.
    fn entry_color(&self, index: usize, kind: &'static KindInfo<T::Kind>) -> Option<String> {
        match &self.palette_colors {
            Some(colors) => colors.get(&index).cloned(),
            None => T::palette_color(&self.eng, kind),
        }
    }

    /// The palette's button for the entry at `index`, `label`led, which adds it when clicked,
    /// or where it's dragged to.
    fn palette_entry(
        &mut self,
        ui: &mut Ui,
        index: usize,
        kind: &'static KindInfo<T::Kind>,
        label: &str,
    ) {
        let id = self.salt.with(("palette", index));
        // The button's and the drag's response together, so a drag let go is seen too.
        let color = self.entry_color(index, kind);
        let icon = T::palette_icon(&self.eng, kind);
        let stripe = self.palette_stripe(ui, color.as_deref());
        let response = ui
            .dnd_drag_source(id, PaletteDrag(index), |ui| match &icon {
                Some(_) => palette_button_with_room(ui, label, 28.0, PALETTE_ICON + 8.0),
                None => palette_button(ui, label, 28.0, stripe),
            })
            .response;
        if let Some(icon) = icon {
            self.paint_palette_icon(ui, response.rect, &icon);
        }
        // The key that adds it where the pointer is, small, at the button's right end.
        if let Some(key) = palette_shortcut(index) {
            let rect = response.rect;
            ui.painter().text(
                egui::pos2(rect.right() - 6.0, rect.center().y + 2.0),
                Align2::RIGHT_CENTER,
                key,
                egui::FontId::proportional(9.0),
                palette(ui).text_muted,
            );
        }
        // A drag source starts dragging as soon as it's pressed, so a click is a drag let
        // go where it started: where it started is kept till then.
        if ui.ctx().is_being_dragged(id)
            && self.palette_press.is_none()
            && let Some(at) = ui.input(|i| i.pointer.interact_pos())
        {
            self.palette_press = Some((index, at));
        }
        if response.clicked() {
            self.act(None, |eng| eng.add_entry_at_free_position(kind));
            self.focus = Focus::Element(
                self.eng
                    .selected_id()
                    .cloned()
                    .unwrap_or_else(|| ElementId(String::new())),
            );
        }
    }

    /// A palette stripe's `color` as the canvas shows it: on the dark canvas in its dark
    /// colour, unless it's a yellow fill, which stays bright rather than turning brown.
    fn palette_stripe(&self, ui: &Ui, color: Option<&str>) -> Option<Color32> {
        let color = color.filter(|c| hiero_core::color::is_hex_color(c))?;
        let [r, g, b] = hiero_core::color::channels(color);
        let [r, g, b] = if dark_canvas(ui.ctx()) && !hiero_core::color::is_yellow_fill(color) {
            hiero_core::dark::map([r, g, b], hiero_core::scene::Tone::Element)
        } else {
            [r, g, b]
        };
        Some(Color32::from_rgb(r, g, b))
    }

    /// Paints a palette entry's symbol at the left of its button `rect`.
    fn paint_palette_icon(&mut self, ui: &Ui, rect: egui::Rect, icon: &[Node]) {
        let origin = egui::pos2(rect.left() + 10.0, rect.center().y - PALETTE_ICON / 2.0);
        let scene = Scene {
            nodes: Vec::new(),
            bounds: hiero_core::geometry::Rect::default(),
            text_color: hiero_core::look::TEXT.into(),
            marker_color: hiero_core::look::TEXT.into(),
            background: hiero_core::look::BACKGROUND.into(),
        };
        let dark = dark_canvas(ui.ctx());
        paint_nodes(
            ui.painter(),
            &scene,
            icon,
            Transform { origin, zoom: 1.0 },
            &mut self.cache,
            dark,
        );
    }

    fn palette_ui(&mut self, ui: &mut Ui) {
        // An entry pressed and let go where it was pressed: a click, which adds it.
        let (released, at) = ui.input(|i| (i.pointer.any_released(), i.pointer.interact_pos()));
        // Taken once it's let go, wherever that is.
        let pressed = if released {
            self.palette_press.take()
        } else {
            None
        };
        let kinds = T::palette().len();
        if let Some((index, from)) = pressed
            && at.is_some_and(|to| to.distance(from) < CLICK_SLOP)
            && index >= kinds
        {
            self.act(None, |eng| T::add_palette_extra(eng, index - kinds, None));
            self.focus = Focus::Canvas;
        } else if let Some((index, from)) = pressed
            && at.is_some_and(|to| to.distance(from) < CLICK_SLOP)
            && let Some((_, kind, _)) = self
                .offered_entries()
                .into_iter()
                .find(|(i, ..)| *i == index)
        {
            self.act(None, |eng| eng.add_entry_at_free_position(kind));
            self.focus = Focus::Element(
                self.eng
                    .selected_id()
                    .cloned()
                    .unwrap_or_else(|| ElementId(String::new())),
            );
        }
        // Titled by the sidebar's Elements tab, the buttons straight under it.
        let headings = self.palette_offered.is_none();
        let collapsible = headings && T::PALETTE_COLLAPSIBLE;
        if collapsible {
            // Outlined as the properties' fields are.
            let filter = ui
                .scope(|ui| {
                    crate::theme::form_style(ui);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.palette_filter)
                            .id(self.salt.with("palette-filter"))
                            .hint_text("Filter elements…")
                            .desired_width(f32::INFINITY),
                    )
                })
                .inner;
            filter.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::SearchInput, true, "Filter elements")
            });
            ui.add_space(8.0);
        }
        let query = if collapsible {
            self.palette_filter.clone()
        } else {
            String::new()
        };
        let searching = !query.trim().is_empty();
        let settings = self.eng.settings();
        let groups = crate::palette_groups::group_entries(
            self.offered_entries(),
            |(_, kind, _)| {
                if headings {
                    T::palette_heading(kind, settings)
                } else {
                    None
                }
            },
            |(_, _, label)| label,
            &query,
        );
        // Which groups are open, by heading, for every diagram of the type while the app runs.
        let open_id = Id::unique("hiero-editor.palette-open").with(T::ID);
        let mut open: std::collections::BTreeSet<String> =
            ui.data(|d| d.get_temp(open_id)).unwrap_or_default();
        if collapsible && groups.is_empty() {
            ui.label(RichText::new("No matching elements.").color(palette(ui).text_muted));
        }
        for (g, group) in groups.into_iter().enumerate() {
            if let Some(text) = group.heading {
                // Straight under the tabs for the first, as the prototype's.
                if g > 0 {
                    ui.add_space(6.0);
                }
                if collapsible {
                    // Its stripe in the colour its entries share, if they do.
                    let shared = {
                        let mut colors = group
                            .entries
                            .iter()
                            .map(|(index, kind, _)| self.entry_color(*index, kind));
                        let first = colors.next().flatten();
                        first.filter(|f| colors.all(|c| c.as_ref() == Some(f)))
                    };
                    let stripe = self.palette_stripe(ui, shared.as_deref());
                    let is_open = searching || open.contains(text);
                    if crate::theme::palette_group_button(ui, text, is_open, stripe).clicked()
                        && !searching
                    {
                        if is_open {
                            open.remove(text);
                        } else {
                            open.insert(text.to_owned());
                        }
                        ui.data_mut(|d| d.insert_temp(open_id, open.clone()));
                    }
                    if !(searching || open.contains(text)) {
                        continue;
                    }
                    ui.add_space(6.0);
                } else {
                    heading(ui, text);
                    ui.add_space(5.0);
                }
            }
            for (index, kind, label) in group.entries {
                self.palette_entry(ui, index, kind, label);
            }
        }
        // The type's other entries, such as a note, after its kinds, with the keys after theirs.
        for (i, extra) in T::palette_extras(&self.eng).into_iter().enumerate() {
            let index = kinds + i;
            let id = self.salt.with(("palette", index));
            let stripe = self.palette_stripe(ui, extra.color);
            let response = ui
                .add_enabled_ui(extra.enabled, |ui| {
                    if extra.enabled {
                        ui.dnd_drag_source(id, PaletteDrag(index), |ui| {
                            palette_button(ui, extra.label, 28.0, stripe)
                        })
                        .response
                    } else {
                        palette_button(ui, extra.label, 28.0, stripe)
                    }
                })
                .inner
                .on_hover_text(extra.hover);
            if let Some(key) = palette_shortcut(index) {
                let rect = response.rect;
                ui.painter().text(
                    egui::pos2(rect.right() - 6.0, rect.center().y + 2.0),
                    Align2::RIGHT_CENTER,
                    key,
                    egui::FontId::proportional(9.0),
                    palette(ui).text_muted,
                );
            }
            if extra.enabled
                && ui.ctx().is_being_dragged(id)
                && self.palette_press.is_none()
                && let Some(at) = ui.input(|i| i.pointer.interact_pos())
            {
                self.palette_press = Some((index, at));
            }
            if extra.enabled && response.clicked() {
                self.act(None, |eng| T::add_palette_extra(eng, i, None));
                self.focus = Focus::Canvas;
            }
        }
    }

    /// The selected element's or arrow's properties. Shown only while there's one.
    fn properties_body(&mut self, ui: &mut Ui) {
        let mut cx = PropsCx {
            eng: &self.eng,
            ops: Vec::new(),
            salt: self.salt.with("fields"),
        };
        let mut select_arrow: Option<ConnectionId> = None;
        let mut remove_arrow: Option<ConnectionId> = None;
        let mut add_arrow: Option<(ElementId, ElementId)> = None;
        let mut remove_selection = false;
        let mut focus_name_id = None;
        let mut request = None;
        let mut link: Option<(ElementId, Option<DiagramId>)> = None;
        let mut tag_change: Option<(ElementId, String, bool)> = None;
        let mut arrow_tag_change: Option<(ConnectionId, String, bool)> = None;
        if let Some(id) = cx.eng.selected_connection.clone()
            && let Some(connection) = cx.eng.connection(&id).cloned()
        {
            let title = cx.eng.connection_name(&connection);
            // Such as "message", or "note" for a sequence diagram's note: the title's first word.
            let noun = title
                .split_whitespace()
                .next()
                .unwrap_or(T::ID.arrow_noun().one);
            if widgets::properties_header(
                ui,
                |ui| {
                    ui.label(RichText::new(&title).strong());
                },
                "Remove",
                &format!("Remove this {}", noun.to_lowercase()),
            ) {
                remove_arrow = Some(id.clone());
            }
            T::arrow_properties(ui, &mut cx, &connection);
            // Where tags hold arrows, as a sequence diagram's messages, a checkbox for each of
            // the diagram's tags, ticked for those it's in.
            if T::ID.tags_hold_arrows() && !self.tag.tags.is_empty() {
                ui.add_space(5.0);
                properties_heading(ui, "Tags");
                for tag in &self.tag.tags {
                    let mut on = connection.tags.contains(&tag.id);
                    if ui.checkbox(&mut on, &tag.name).changed() {
                        arrow_tag_change = Some((id.clone(), tag.id.clone(), on));
                    }
                }
            }
        } else if let Some(element) = cx.eng.selected().cloned() {
            if widgets::properties_header(
                ui,
                |ui| {
                    ui.label(RichText::new(element.info.label).weak());
                },
                "Remove",
                &format!("Remove {}", element.el.label),
            ) {
                remove_selection = true;
            }
            T::element_properties(ui, &mut cx, &element);
            focus_name_id = Some(cx.field_id(element.id(), "label").with("edit"));
            ui.add_space(5.0);
            properties_heading(ui, "Link to Diagram");
            // A link to a diagram that's gone counts as none.
            match self.opens(&element.el) {
                Some((id, name)) => {
                    // The diagram's name, which opens it, with Unlink on its right.
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if page_button(ui, "Unlink", false)
                                .on_hover_text("Stop this element opening it. The diagram is kept.")
                                .clicked()
                            {
                                link = Some((element.id().clone(), None));
                            }
                            ui.with_layout(
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .link(RichText::new(name).size(PROPERTIES_ITEM_SIZE))
                                        .on_hover_text("Open it to change it")
                                        .clicked()
                                    {
                                        request = Some(DiagramRequest::Open {
                                            diagram: id.clone(),
                                            viewing: false,
                                        });
                                    }
                                },
                            );
                        });
                    });
                }
                None => {
                    let mut options: Vec<(DiagramId, String)> = self
                        .diagram_names
                        .iter()
                        .map(|(id, name)| (id.clone(), name.clone()))
                        .collect();
                    options.sort_by_cached_key(|(id, name)| (name.to_lowercase(), id.clone()));
                    if !options.is_empty() {
                        if let Some(Some(chosen)) = select(
                            ui,
                            cx.field_id(element.id(), "link-diagram"),
                            "",
                            &None,
                            Some("Select a diagram"),
                            &options,
                        ) {
                            link = Some((element.id().clone(), Some(chosen)));
                        }
                        ui.add_space(6.0);
                    }
                    if page_button(ui, "Add diagram", false)
                        .on_hover_text("Create a sub diagram that opens from this element")
                        .clicked()
                    {
                        request = Some(DiagramRequest::Add {
                            element: element.id().clone(),
                            name: element.el.label.clone(),
                        });
                    }
                }
            }
            // A checkbox for each of the diagram's tags, ticked for those it's in, unless its
            // tags hold its arrows.
            if !self.tag.tags.is_empty() && !T::ID.tags_hold_arrows() {
                ui.add_space(5.0);
                properties_heading(ui, "Tags");
                for tag in &self.tag.tags {
                    let mut on = element.el.tags.contains(&tag.id);
                    if ui.checkbox(&mut on, &tag.name).changed() {
                        tag_change = Some((element.id().clone(), tag.id.clone(), on));
                    }
                }
            }
            if T::ID.has_arrows() {
                let arrows = cx.eng.arrows_of(element.id());
                let can_draw = Engine::<T>::can_connect_from(&element);
                if !arrows.is_empty() || can_draw {
                    ui.add_space(5.0);
                    properties_heading(ui, &T::ID.arrow_noun().many_capitalized());
                }
                for (connection, outgoing, other) in arrows {
                    let title = T::arrow_title(cx.eng, connection, outgoing, &other);
                    if ui
                        .link(RichText::new(title).size(PROPERTIES_ITEM_SIZE))
                        .clicked()
                    {
                        select_arrow = Some(connection.id.clone());
                    }
                    // 6 pixels between them, with egui's spacing.
                    ui.add_space(3.0);
                }
                if can_draw {
                    let options = cx.eng.arrow_target_options();
                    if !options.is_empty() {
                        let target_id = cx.field_id(element.id(), "arrow-target");
                        let mut target: Option<ElementId> =
                            ui.data_mut(|d| d.get_temp(target_id)).flatten();
                        if let Some(choice) = select(
                            ui,
                            target_id.with("select"),
                            &format!("Add {} to", T::ID.arrow_noun().one),
                            &target,
                            Some("Select a target"),
                            &options,
                        ) {
                            target = choice;
                        }
                        ui.data_mut(|d| d.insert_temp(target_id, target.clone()));
                        // As far under the list as Add diagram is under its list.
                        ui.add_space(6.0);
                        let add = ui.add_enabled_ui(target.is_some(), |ui| {
                            page_button(ui, &format!("Add {}", T::ID.arrow_noun().one), false)
                        });
                        if add.inner.clicked()
                            && let Some(target) = target
                        {
                            add_arrow = Some((element.id().clone(), target));
                            ui.data_mut(|d| d.insert_temp::<Option<ElementId>>(target_id, None));
                        }
                    }
                }
            }
        }
        let ops = std::mem::take(&mut cx.ops);
        drop(cx);
        for (group, op) in ops {
            self.act(group, op);
        }
        if let Some(id) = select_arrow {
            self.eng.select_connection(&id);
        }
        if let Some(id) = remove_arrow {
            self.act(None, |eng| eng.remove_connection(&id));
        }
        if let Some((source, target)) = add_arrow {
            self.act(None, |eng| {
                eng.add_connection(&source, &target);
            });
        }
        if request.is_some() {
            self.request = request;
        }
        if let Some((element, diagram)) = link {
            self.link_diagram(&element, diagram);
        }
        if let Some((element, tag, into)) = tag_change {
            self.set_element_tag(&element, &tag, into);
        }
        if let Some((arrow, tag, into)) = arrow_tag_change {
            self.set_arrow_tag(&arrow, &tag, into);
        }
        if remove_selection {
            self.act(None, |eng| {
                eng.delete_selection();
            });
            self.focus = Focus::Canvas;
        }
        if self.focus_name
            && let Some(id) = focus_name_id
        {
            ui.memory_mut(|m| m.request_focus(id));
            self.focus_name = false;
        }
    }

    // The canvas

    /// The text hidden while it's typed over in place.
    fn inline_hidden(&self) -> Vec<hiero_core::scene::PlacedText> {
        self.inline
            .as_ref()
            .map(|e| e.hidden.clone())
            .unwrap_or_default()
    }

    fn displayed(&self) -> Cow<'_, [Laid<T>]> {
        match &self.drag {
            Drag::Move {
                placements,
                moved: true,
                ..
            } => Cow::Owned(self.eng.preview_placements(placements)),
            Drag::Resize { id, rect, .. } => Cow::Owned(self.eng.preview_resize(id, *rect)),
            _ => Cow::Borrowed(self.eng.layout()),
        }
    }

    fn slide(&self) -> Option<Slide<'_>> {
        match &self.drag {
            Drag::Slide {
                id,
                start,
                pointer,
                moved: true,
                offset: Some(offset),
            } => Some(Slide {
                id,
                start: *start,
                pointer: *pointer,
                offset: *offset,
            }),
            _ => None,
        }
    }

    /// The corner of the selected arrow under the screen point `pos`, of `lines`, with the
    /// arrow it bends.
    fn vertex_at<'a>(
        &self,
        lines: &'a [ArrowLine],
        pos: Pos2,
        xf: &Transform,
    ) -> Option<(&'a Bend, usize)> {
        let selected = self.eng.selected_connection.as_ref()?;
        let bend = lines.iter().find(|l| l.id == *selected)?.bend.as_ref()?;
        let index = bend
            .line
            .geometry
            .vertices
            .iter()
            .position(|v| (xf.pos(*v) - pos).length() <= VERTEX_TARGET)?;
        Some((bend, index))
    }

    /// The selected arrow's ends, while editing, where they can be dragged onto other
    /// elements: each, and where it's drawn. An arrow drawn on the line of one back the other
    /// way, as a physical diagram's are, starts where that one ends.
    fn arrow_ends(&self, lines: &[ArrowLine]) -> Vec<(ArrowEnd, Point)> {
        if self.viewing {
            return Vec::new();
        }
        let Some(id) = self.eng.selected_connection.as_ref() else {
            return Vec::new();
        };
        let (Some(line), Some(connection)) =
            (lines.iter().find(|l| l.id == *id), self.eng.connection(id))
        else {
            return Vec::new();
        };
        if !T::reconnectable(&self.eng, connection) {
            return Vec::new();
        }
        let reversed = line.bend.as_ref().is_some_and(|b| b.id != line.id);
        let (start, end) = if reversed {
            (line.to, line.from)
        } else {
            (line.from, line.to)
        };
        vec![(ArrowEnd::Source, start), (ArrowEnd::Target, end)]
    }

    /// The end of the selected arrow under the screen point `pos`, and where its other end is.
    fn arrow_end_at(
        &self,
        lines: &[ArrowLine],
        pos: Pos2,
        xf: &Transform,
    ) -> Option<(ArrowEnd, Point)> {
        let ends = self.arrow_ends(lines);
        let (end, _) = ends
            .iter()
            .find(|(_, p)| (xf.pos(*p) - pos).length() <= END_TARGET)?;
        let anchor = ends.iter().find(|(e, _)| *e == end.other())?.1;
        Some((*end, anchor))
    }

    /// Takes away the corner of the selected arrow under the screen point `pos`, if there is
    /// one. Returns whether there was.
    pub(crate) fn remove_vertex_at(&mut self, pos: Pos2, xf: &Transform) -> bool {
        let lines = T::arrow_lines(&self.eng, self.eng.layout(), None);
        let Some((bend, index)) = self.vertex_at(&lines, pos, xf) else {
            return false;
        };
        let (id, geometry) = (bend.id.clone(), &bend.line.geometry);
        let (routing, vertices) = (geometry.routing, without_vertex(&geometry.vertices, index));
        self.act(None, |eng| {
            eng.set_arrow_corners(&id, routing, vertices, "corner removed");
        });
        true
    }

    /// The element under a world point: figures and boxes over the containers they're in.
    fn element_at(eng: &Engine<T>, p: Point) -> Option<&Laid<T>> {
        let layout = eng.layout();
        let hit = |e: &&Laid<T>| T::drawn_rect(eng, e).contains_point(p);
        layout
            .iter()
            .rev()
            .find(|e| !e.is_container && hit(e))
            .or_else(|| layout.iter().rev().find(hit))
    }

    fn connect_handle(&self, xf: &Transform, element: &Laid<T>) -> Pos2 {
        if let Some(at) = T::connect_handle_at(&self.eng, element) {
            return xf.pos(at);
        }
        // Centred on the middle of the right edge, as in the prototype.
        let r = T::arrow_rect(&self.eng, element);
        xf.pos(Point::new(r.right(), r.y + r.height / 2.0))
    }

    fn handles(&self, element: &Laid<T>) -> Vec<Corner> {
        if self.resizing && element.is_resizable {
            vec![Corner::TopLeft, Corner::BottomRight]
        } else {
            Vec::new()
        }
    }

    fn canvas_ui(&mut self, ui: &mut Ui, rect: egui::Rect) {
        let id = self.salt.with("canvas");
        let response = ui.interact(rect, id, Sense::click_and_drag());
        // Screen readers hear the focused element's name and details, as the prototype's
        // hidden text gave them.
        let focused_label = self
            .focused_element()
            .map(|e| self.eng.accessible_label(&e))
            .or_else(|| {
                self.eng
                    .selected_connection
                    .as_ref()
                    .and_then(|c| self.eng.connection(c))
                    .map(|c| self.eng.connection_name(c))
            });
        let label = match focused_label {
            _ if self.viewing => format!(
                "Diagram, {} elements, view only. Use the arrow keys to move around.{}",
                self.eng.elements().len(),
                self.legend_label
                    .as_ref()
                    .map_or_else(String::new, |l| format!(" {l}"))
            ),
            Some(l) => format!("Diagram canvas: {l}"),
            None => format!(
                "Diagram canvas, {} elements. Press Tab to move through them.",
                self.eng.elements().len()
            ),
        };
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Canvas, true, &label));
        // While viewing, the paper is only as big as the drawing, so there's no empty paper to
        // scroll to.
        let area = if self.viewing {
            // The legend can reach past the canvas's edge, and the paper holds it, as it does
            // the badges of the perspective shown, centred on their elements' corners.
            let badges: Vec<Rect> = self
                .eng
                .layout()
                .iter()
                .filter_map(|e| self.badge_rect(e))
                .collect();
            let bounds = hiero_core::tags::bounds_of(
                std::iter::once(self.still_scene().bounds).chain(badges),
            )
            .unwrap_or_default();
            viewed_area(bounds, self.eng.canvas())
        } else {
            self.editing_paper(rect)
        };
        self.view = self.view.with_paper(area);
        // While viewing, a drawing smaller than the window sits in its top-left corner.
        self.view.centred = !self.viewing;
        self.view.clamp(rect);
        // Kept until the diagram is first viewed, if it opens for editing, unless it's a fit
        // to the drawing's size, which is made either way.
        if self.fit_pending && (self.viewing || self.fit_exact) {
            self.fit_pending = false;
            self.start_pending = false;
            let exact = std::mem::take(&mut self.fit_exact);
            // A fit to the drawing's size is to the drawing, editing too, not the canvas.
            let fitted = if exact && !self.viewing {
                viewed_area(self.still_scene().bounds, self.eng.canvas())
            } else {
                area
            };
            self.fit_view(fitted, rect, exact);
        } else if std::mem::take(&mut self.start_pending) {
            let zoom = f64::from(self.view.zoom);
            let shown = Rect::new(
                area.x,
                area.y,
                f64::from(rect.width()) / zoom,
                f64::from(rect.height()) / zoom,
            );
            self.view.show(shown, rect);
        }
        // The camera framing a scene stands in for scrolling to its section.
        let now = ui.input(|i| i.time);
        let framing = self.move_camera(ui.ctx(), area, rect, now);
        if std::mem::take(&mut self.tag.reveal_section) && !framing {
            self.reveal_scene_section(rect);
        }
        let painter = ui.painter_at(rect);
        let dark = dark_canvas(ui.ctx());
        let (paper_color, around) = paper_colors(dark);
        // While viewing, the paper fills the window to its edges, though it scrolls only as far
        // as the drawing goes.
        painter.rect_filled(rect, 0.0, if self.viewing { paper_color } else { around });
        let xf = self.view.transform(rect);
        let paper = xf.rect(area);
        painter.rect_filled(paper, 0.0, paper_color);
        // Viewing never shows the grid.
        if !self.viewing {
            self.paint_grid(&painter, xf, rect, grid_mode(ui.ctx()));
        }

        // Input that changes the view. Cmd or Ctrl with the wheel, and pinching, zoom through
        // egui's `zoom_delta`. Other wheel events, from a mouse wheel or a trackpad, scroll as
        // they come, sideways with Shift.
        let options = ui.ctx().options(|o| o.input_options);
        let (pinch, wheel, hover) = ui.input(|i| {
            let mut wheel = Vec2::ZERO;
            for event in &i.events {
                if let egui::Event::MouseWheel {
                    unit,
                    delta,
                    modifiers,
                    ..
                } = event
                    && !modifiers.matches_any(options.zoom_modifier)
                {
                    wheel += wheel_scroll(*unit, *delta, modifiers.shift, &options, rect);
                }
            }
            (i.zoom_delta(), wheel, i.pointer.hover_pos())
        });
        if response.hovered() {
            if pinch != 1.0
                && let Some(p) = hover
            {
                self.view.zoom_around(self.view.zoom * pinch, p, rect);
            }
            if wheel != Vec2::ZERO {
                self.view.scroll += wheel;
                self.view.clamp(rect);
            }
        }
        self.zoom_keys(ui, rect);
        let xf = self.view.transform(rect);

        if self.viewing {
            self.view_pointer_input(ui, &response, rect);
        } else {
            self.pointer_input(ui, &response, xf, rect);
        }
        // Text fields cut, copy, and paste their own text.
        if !self.viewing && (response.has_focus() || ui.memory(|m| m.focused().is_none())) {
            self.clipboard_input(ui);
        }
        if response.has_focus() {
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    id,
                    egui::EventFilter {
                        tab: true,
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        escape: true,
                    },
                );
            });
            self.keyboard_input(ui, rect);
        }

        self.note_zoomed_out();
        // A corner's drag that ended any way but being let go, such as with Escape, leaves the
        // arrow as it was.
        if !matches!(self.drag, Drag::Bend { .. }) {
            self.eng.set_bend_preview(None);
        }
        if !matches!(self.drag, Drag::Reconnect { .. }) {
            self.eng.set_anchor_preview(None);
        }
        // While elements are dragged, the corners of arrows whose ends all move go with them.
        let shifts = match &self.drag {
            Drag::Move { moved: true, .. } => {
                let displayed = self.displayed();
                self.eng.moved_arrow_shifts(self.eng.layout(), &displayed)
            }
            _ => std::collections::HashMap::new(),
        };
        self.eng.set_shift_preview(shifts);

        // Paint the diagram.
        let xf = self.view.transform(rect);
        let dragging = !matches!(
            self.drag,
            Drag::None | Drag::Pan { .. } | Drag::Select { .. }
        );
        let displayed = self.displayed().into_owned();
        self.tick_scenes(ui.ctx(), now);
        let hidden = self.hidden_now();
        let scene = match self.paint_tagged(&painter, xf, &displayed, dragging, dark, &hidden, now)
        {
            Some(scene) => scene,
            None => {
                let scene = if dragging {
                    T::scene(&self.eng, &displayed, self.slide())
                } else {
                    self.still_scene().clone()
                };
                let hide = self.inline_hidden();
                paint_scene_hiding(&painter, &scene, xf, &mut self.cache, 1.0, dark, &hide);
                scene
            }
        };
        self.paint_link_marks(&painter, &scene, xf, &displayed, dragging, &hidden.elements);
        // Viewing or editing.
        self.paint_perspective(&painter, xf, &displayed, &hidden, now, ui, dragging, dark);
        if !self.viewing {
            self.paint_applying_rings(&painter, xf, &displayed, palette(ui).accent);
        }
        self.paint_link_hover(&painter, xf, &response, ui);
        if !self.viewing {
            self.paint_overlays(&painter, xf, &displayed, &response, ui);
        }
        if self.viewing {
            self.inline = None;
        } else {
            self.inline_ui(ui, xf, id);
        }
    }

    /// Tells the engine whether the diagram is shown at `ZOOMED_OUT_PERCENT` or less, where a
    /// type may draw it simpler, and draws it again when that changes.
    fn note_zoomed_out(&mut self) {
        let zoomed_out = self.zoom_percent() <= ZOOMED_OUT_PERCENT;
        if zoomed_out != self.eng.zoomed_out() {
            self.eng.set_zoomed_out(zoomed_out);
            self.scene_cache = None;
            self.tag.cache.clear();
        }
    }

    /// The scene when nothing is being dragged, built again only when the content changed.
    fn still_scene(&mut self) -> &Scene {
        let changes = self.eng.changes();
        if self.scene_cache.as_ref().is_none_or(|(c, _)| *c != changes) {
            let mut scene = T::scene(&self.eng, &self.displayed(), None);
            // While viewing, the legend beside the drawing, stamped as an export now would be.
            let legend = self
                .viewing
                .then(|| T::legend(&self.eng, Stamp::today(self.legend_version.clone())))
                .flatten();
            if let Some(legend) = &legend {
                legend.add_to_canvas(&mut scene);
            }
            self.legend_label = legend.map(|l| l.legend.description());
            self.scene_cache = Some((changes, scene));
        }
        let (_, scene) = self.scene_cache.as_ref().expect("built above");
        scene
    }

    /// Paints the grid on the paper as `mode`: a dot at each point elements snap to, or lines
    /// through them, fainter than the dots.
    fn paint_grid(&self, painter: &egui::Painter, xf: Transform, clip: egui::Rect, mode: GridMode) {
        let step = GRID as f32 * xf.zoom;
        if step < 6.0 || mode == GridMode::None {
            return;
        }
        // The light grid's grey, as the dark canvas shows it, lighter or darker with the
        // accent's brightness.
        let dark = dark_canvas(painter.ctx());
        let gray = if dark {
            hiero_core::dark::map([200; 3], hiero_core::scene::Tone::Element)
        } else {
            [200; 3]
        };
        let (light_text, dark_text) = crate::theme::foregrounds(painter.ctx());
        let text = if dark { dark_text } else { light_text };
        let dot = text.grid(Color32::from_rgb(gray[0], gray[1], gray[2]));
        let paper = xf.rect(self.editing_paper(clip)).intersect(clip);
        let first_x = ((paper.min.x - xf.origin.x) / step).ceil();
        let first_y = ((paper.min.y - xf.origin.y) / step).ceil();
        if mode == GridMode::Lines {
            let stroke = egui::Stroke::new(1.0, dot.gamma_multiply(0.6));
            let mut x = xf.origin.x + first_x * step;
            while x <= paper.max.x {
                painter.vline(x, paper.y_range(), stroke);
                x += step;
            }
            let mut y = xf.origin.y + first_y * step;
            while y <= paper.max.y {
                painter.hline(paper.x_range(), y, stroke);
                y += step;
            }
            return;
        }
        let mut y = xf.origin.y + first_y * step;
        while y <= paper.max.y {
            let mut x = xf.origin.x + first_x * step;
            while x <= paper.max.x {
                painter.circle_filled(Pos2::new(x, y), 1.0, dot);
                x += step;
            }
            y += step;
        }
    }

    fn paint_overlays(
        &self,
        painter: &egui::Painter,
        xf: Transform,
        layout: &[Laid<T>],
        response: &egui::Response,
        ui: &Ui,
    ) {
        let focused = response.has_focus();
        let selection = selection_color(ui.ctx());
        // Handles are drawn as the prototype's are: in the theme's accent, filled with its
        // surface, so they're light lines on dark in the dark theme and dark on light in the
        // light one.
        let theme = palette(ui);
        let (handle_line, handle_fill) = (theme.accent, theme.surface);
        // Selected arrow.
        let lines = T::arrow_lines(&self.eng, layout, self.slide());
        if let Some(selected) = &self.eng.selected_connection
            && let Some(line) = lines.iter().find(|l| l.id == *selected)
        {
            painter.add(egui::Shape::line(
                line.points().into_iter().map(|p| xf.pos(p)).collect(),
                Stroke::new(6.0, selection.gamma_multiply(0.45)),
            ));
            // Its corners, to drag or double-click away.
            for v in line.bend.iter().flat_map(|b| &b.line.geometry.vertices) {
                painter.circle(
                    xf.pos(*v),
                    VERTEX_DOT,
                    handle_fill,
                    Stroke::new(2.0, handle_line),
                );
            }
            for b in &line.boxes {
                painter.rect_stroke(
                    xf.rect(*b).expand(2.0),
                    3.0,
                    Stroke::new(2.0, selection),
                    egui::StrokeKind::Outside,
                );
            }
            // Its ends, filled, to drag onto other elements: darker when focused or pointed at.
            let hovered = ui.input(|i| i.pointer.hover_pos());
            for (end, at) in self.arrow_ends(&lines) {
                let c = xf.pos(at);
                let lit = (focused && self.focus == Focus::End(selected.clone(), end))
                    || hovered.is_some_and(|h| (h - c).length() <= END_TARGET);
                let (fill, width) = if lit {
                    (theme.text, 2.5)
                } else {
                    (handle_line, 2.0)
                };
                painter.circle(c, END_DOT, fill, Stroke::new(width, handle_fill));
            }
        }
        for element in layout {
            let selected = self.eng.is_selected(element.id());
            let is_focused = focused && self.focus == Focus::Element(element.id().clone());
            if !selected && !is_focused {
                continue;
            }
            let r = xf.rect(T::drawn_rect(&self.eng, element)).expand(3.0);
            if selected {
                painter.rect_stroke(
                    r,
                    4.0,
                    Stroke::new(2.0, selection),
                    egui::StrokeKind::Outside,
                );
            }
            if is_focused {
                let corners = [
                    r.left_top(),
                    r.right_top(),
                    r.right_bottom(),
                    r.left_bottom(),
                    r.left_top(),
                ];
                painter.extend(egui::Shape::dashed_line(
                    &corners,
                    Stroke::new(1.5, Color32::from_rgb(234, 88, 12)),
                    5.0,
                    3.0,
                ));
            }
        }
        if let Some(element) = self
            .eng
            .selected()
            .and_then(|s| layout.iter().find(|l| l.id() == s.id()))
        {
            for corner in self.handles(element) {
                let c = xf.pos(Engine::<T>::handle_position(element, corner));
                let r = egui::Rect::from_center_size(c, Vec2::splat(HANDLE));
                let focused_handle =
                    focused && self.focus == Focus::Handle(element.id().clone(), corner);
                painter.rect_filled(r, 2.0, handle_fill);
                painter.rect_stroke(
                    r,
                    2.0,
                    Stroke::new(if focused_handle { 3.0 } else { 2.0 }, handle_line),
                    egui::StrokeKind::Inside,
                );
            }
            if T::ID.has_arrows() && Engine::<T>::can_connect_from(element) {
                let c = self.connect_handle(&xf, element);
                // A circle with a plus in it: a 6px bar across and one down, 2px thick, so it
                // reads as a handle to make a new arrow from.
                painter.circle(
                    c,
                    CONNECT_RADIUS,
                    handle_fill,
                    Stroke::new(2.0, handle_line),
                );
                painter.line_segment(
                    [c - Vec2::new(3.0, 0.0), c + Vec2::new(3.0, 0.0)],
                    Stroke::new(2.0, handle_line),
                );
                painter.line_segment(
                    [c - Vec2::new(0.0, 3.0), c + Vec2::new(0.0, 3.0)],
                    Stroke::new(2.0, handle_line),
                );
            }
        }
        if let Drag::Connect { source, pointer } = &self.drag
            && let Some(element) = layout.iter().find(|l| l.id() == source)
        {
            let from = T::connect_handle_at(&self.eng, element)
                .unwrap_or_else(|| T::arrow_rect(&self.eng, element).center());
            world_line(
                painter,
                xf,
                &[from, *pointer],
                Stroke::new(2.0, selection),
                true,
            );
            if let Some(target) = self.eng.connect_target_at(source, *pointer)
                && let Some(t) = layout.iter().find(|l| *l.id() == target)
            {
                painter.rect_stroke(
                    xf.rect(t.rect).expand(3.0),
                    4.0,
                    Stroke::new(2.0, selection),
                    egui::StrokeKind::Outside,
                );
            }
        }
        // Moved along its element's border, the arrow itself is drawn there.
        if let Drag::Reconnect {
            end,
            anchor,
            pointer,
            hover,
            edge: None,
            ..
        } = &self.drag
        {
            let free = T::reconnect_point(&self.eng, *anchor, *pointer);
            let points = match end {
                ArrowEnd::Source => [free, *anchor],
                ArrowEnd::Target => [*anchor, free],
            };
            world_line(painter, xf, &points, Stroke::new(2.0, selection), true);
            if let Some(target) = hover
                && let Some(t) = layout.iter().find(|l| l.id() == target)
            {
                painter.rect_stroke(
                    xf.rect(t.rect).expand(3.0),
                    4.0,
                    Stroke::new(2.0, selection),
                    egui::StrokeKind::Outside,
                );
            }
        }
        // The selection box.
        if let Some(area) = self.select_area() {
            let r = xf.rect(area);
            painter.rect_filled(r, 0.0, selection.gamma_multiply(0.1));
            let corners = [
                r.left_top(),
                r.right_top(),
                r.right_bottom(),
                r.left_bottom(),
                r.left_top(),
            ];
            painter.extend(egui::Shape::dashed_line(
                &corners,
                Stroke::new(1.0, selection),
                4.0,
                3.0,
            ));
        }
        // A palette item being dragged over the canvas.
        if let Some(payload) = response.dnd_hover_payload::<PaletteDrag>()
            && let Some(p) = ui.input(|i| i.pointer.hover_pos())
            && let Some((size, label)) = T::palette()
                .get(payload.0)
                .map(|kind| (T::new_size_of(&self.eng, kind), kind.entry_label()))
                .or_else(|| {
                    // One of the type's other entries, such as a note: a small box.
                    let extras = T::palette_extras(&self.eng);
                    let extra = extras.get(payload.0.checked_sub(T::palette().len())?)?;
                    Some((Size::new(100.0, 32.0), extra.label))
                })
        {
            let world = xf.world(p);
            let ghost = Rect::new(
                world.x - size.width / 2.0,
                world.y - size.height / 2.0,
                size.width,
                size.height,
            );
            painter.rect_stroke(
                xf.rect(ghost),
                4.0,
                Stroke::new(1.5, selection),
                egui::StrokeKind::Middle,
            );
            painter.text(
                xf.pos(ghost.center()),
                Align2::CENTER_CENTER,
                label,
                egui::FontId::proportional(13.0 * xf.zoom.max(0.6)),
                selection,
            );
        }
        let _ = color;
    }

    // Pointer

    fn pointer_input(
        &mut self,
        ui: &mut Ui,
        response: &egui::Response,
        xf: Transform,
        rect: egui::Rect,
    ) {
        let kinds = T::palette().len();
        // Taken once: egui lets go of the payload as it hands it over.
        if let Some(payload) = response.dnd_release_payload::<PaletteDrag>()
            && let Some(p) = ui.input(|i| i.pointer.interact_pos())
        {
            let world = xf.world(p);
            if payload.0 >= kinds {
                // One of the type's other entries, such as a note.
                self.act(None, |eng| {
                    T::add_palette_extra(eng, payload.0 - kinds, Some(world));
                });
                self.focus = Focus::Canvas;
            } else if let Some(kind) = T::palette().get(payload.0) {
                self.act(None, |eng| eng.palette_drop_entry(kind, world));
                self.focus = self
                    .eng
                    .selected_id()
                    .cloned()
                    .map_or(Focus::Canvas, Focus::Element);
            }
            response.request_focus();
            return;
        }
        let (pressed, pan_pressed, down, released, pos, modifiers) = ui.input(|i| {
            let p = &i.pointer;
            (
                p.primary_pressed(),
                p.secondary_pressed() || p.button_pressed(egui::PointerButton::Middle),
                p.primary_down() || p.secondary_down() || p.middle_down(),
                p.primary_released()
                    || p.secondary_released()
                    || p.button_released(egui::PointerButton::Middle),
                p.interact_pos(),
                i.modifiers,
            )
        });
        let Some(pos) = pos else {
            return;
        };
        let world = xf.world(pos);
        if pan_pressed && response.hovered() {
            // The right and middle buttons scroll from anywhere, over elements and arrows too.
            response.request_focus();
            self.drag = Drag::Pan {
                scroll: self.view.scroll,
                pointer: pos,
            };
        } else if pressed && response.hovered() {
            response.request_focus();
            self.press(pos, world, modifiers, xf);
        } else if down {
            if self.edge_scroll(pos, rect) {
                response.ctx.request_repaint();
            }
            self.drag_to(pos, world, rect);
        }
        if released {
            self.release(world);
        }
        // Double-clicking types a name or an arrow's text in place.
        let double = ui.input(|i| {
            i.pointer
                .button_double_clicked(egui::PointerButton::Primary)
        });
        if double && response.hovered() && matches!(self.drag, Drag::None) {
            self.double_click(pos, world, xf);
        }
        // Cursor hints.
        if response.hovered() {
            let cursor = match &self.drag {
                // A canvas that can't move shows no hand.
                Drag::Pan { .. } if !self.view.can_scroll(rect) => CursorIcon::Default,
                Drag::Pan { .. } | Drag::Reconnect { .. } => CursorIcon::Grabbing,
                Drag::Move { .. } | Drag::Bend { .. } | Drag::Label { .. } => CursorIcon::Move,
                Drag::Resize { .. } => CursorIcon::ResizeNwSe,
                Drag::Select { .. } | Drag::Connect { .. } => CursorIcon::Crosshair,
                Drag::Slide { id, .. } if T::slides_freely(&self.eng, id) => CursorIcon::Move,
                Drag::Slide { .. } => CursorIcon::ResizeVertical,
                Drag::None => {
                    let lines = T::arrow_lines(&self.eng, self.eng.layout(), None);
                    if self.arrow_end_at(&lines, pos, &xf).is_some() {
                        CursorIcon::Grab
                    } else if self.vertex_at(&lines, pos, &xf).is_some() {
                        CursorIcon::Move
                    } else if lines
                        .iter()
                        .any(|l| l.labels.iter().any(|(_, r)| r.contains_point(world)))
                    {
                        // A label that can be dragged along its arrow.
                        CursorIcon::Grab
                    } else if Self::element_at(&self.eng, world).is_some() {
                        CursorIcon::PointingHand
                    } else {
                        CursorIcon::Default
                    }
                }
            };
            ui.ctx().set_cursor_icon(cursor);
        }
    }

    /// While viewing: any button drags the canvas around, and clicking an element that opens a
    /// diagram opens it.
    fn view_pointer_input(&mut self, ui: &mut Ui, response: &egui::Response, rect: egui::Rect) {
        let (pressed, down, released, pos) = ui.input(|i| {
            let p = &i.pointer;
            (
                p.primary_pressed()
                    || p.secondary_pressed()
                    || p.button_pressed(egui::PointerButton::Middle),
                p.primary_down() || p.secondary_down() || p.middle_down(),
                p.primary_released()
                    || p.secondary_released()
                    || p.button_released(egui::PointerButton::Middle),
                p.interact_pos(),
            )
        });
        let Some(pos) = pos else {
            return;
        };
        if pressed && response.hovered() {
            response.request_focus();
            self.drag = Drag::Pan {
                scroll: self.view.scroll,
                pointer: pos,
            };
        } else if down && let Drag::Pan { scroll, pointer } = self.drag {
            self.view.scroll = scroll + (pos - pointer);
            self.view.clamp(rect);
        }
        let xf = self.view.transform(rect);
        // A click that didn't move the canvas opens the diagram of the element under it.
        if released
            && response.hovered()
            && let Drag::Pan { pointer, .. } = self.drag
            && (pos - pointer).length() < CLICK_SLOP
            && let Some((id, _)) = self.opener_at(xf.world(pos))
        {
            self.request = Some(DiagramRequest::Open {
                diagram: id.clone(),
                viewing: true,
            });
        }
        if released {
            self.drag = Drag::None;
        }
        if response.hovered() {
            let opener = match self.drag {
                Drag::Pan { .. } => None,
                _ => self
                    .opener_at(xf.world(pos))
                    .map(|(_, name)| name.to_owned()),
            };
            // A canvas that can't move shows no hand.
            let movable = self.view.can_scroll(rect);
            ui.ctx().set_cursor_icon(match (&self.drag, &opener) {
                (Drag::Pan { .. }, _) if movable => CursorIcon::Grabbing,
                (Drag::Pan { .. }, _) => CursorIcon::Default,
                (_, Some(_)) => CursorIcon::PointingHand,
                _ if movable => CursorIcon::Grab,
                _ => CursorIcon::Default,
            });
            if let Some(name) = opener {
                egui::Tooltip::always_open(
                    ui.ctx().clone(),
                    ui.layer_id(),
                    self.salt.with("opens"),
                    egui::PopupAnchor::Pointer,
                )
                .show(|ui| ui.label(format!("Open “{name}”")));
            }
        }
    }

    fn press(&mut self, pos: Pos2, world: Point, modifiers: egui::Modifiers, xf: Transform) {
        // While a tag is applied, a press puts the element in it or takes it out, and moves
        // nothing; where tags hold arrows, as a sequence diagram's messages, the arrow.
        if self.tag.applying.is_some() && T::ID.tags_hold_arrows() {
            let lines = T::arrow_lines(&self.eng, self.eng.layout(), None);
            let hit = lines.iter().rev().find(|l| l.hit(pos, world, &xf));
            if let Some(line) = hit {
                let id = line.id.clone();
                self.toggle_arrow_in_applying(&id);
                return;
            }
        }
        if self.tag.applying.is_some()
            && let Some(id) = Self::element_at(&self.eng, world).map(|e| e.el.id.clone())
        {
            self.toggle_in_applying(&id);
            self.focus = Focus::Element(id);
            return;
        }
        // Handles of the selected element.
        if let Some(selected) = self.eng.selected().cloned() {
            for corner in self.handles(&selected) {
                let c = xf.pos(Engine::<T>::handle_position(&selected, corner));
                if egui::Rect::from_center_size(c, Vec2::splat(HANDLE_TARGET)).contains(pos) {
                    self.drag = Drag::Resize {
                        id: selected.id().clone(),
                        corner,
                        start: world,
                        rect: selected.rect,
                    };
                    self.focus = Focus::Handle(selected.id().clone(), corner);
                    return;
                }
            }
            if T::ID.has_arrows()
                && Engine::<T>::can_connect_from(&selected)
                && (self.connect_handle(&xf, &selected) - pos).length() <= CONNECT_RADIUS + 2.0
            {
                self.drag = Drag::Connect {
                    source: selected.id().clone(),
                    pointer: world,
                };
                return;
            }
        }
        // Arrows.
        let lines = T::arrow_lines(&self.eng, self.eng.layout(), None);
        // An end of the selected arrow, to move it onto another element.
        if let Some((end, anchor)) = self.arrow_end_at(&lines, pos, &xf)
            && let Some(id) = self.eng.selected_connection.clone()
        {
            // The box its end is pinned against, for an arrow whose ends can be moved along
            // their elements' borders: not one drawn on the line of another.
            let rect = lines
                .iter()
                .find(|l| l.id == id)
                .and_then(|l| l.bend.as_ref())
                .filter(|b| b.id == id)
                .and_then(|b| b.line.base.context.as_ref())
                .map(|c| c.rect(end.line_end()));
            let current = self
                .eng
                .connection(&id)
                .zip(rect)
                .map(|(c, rect)| (end.of(c).clone(), rect));
            self.drag = Drag::Reconnect {
                id,
                end,
                anchor,
                pointer: world,
                start: world,
                current,
                hover: None,
                edge: None,
            };
            return;
        }
        // A corner of the selected arrow, to drag it.
        if let Some((bend, index)) = self.vertex_at(&lines, pos, &xf) {
            let vertices = bend.line.geometry.vertices.clone();
            self.drag = Drag::Bend {
                id: bend.id.clone(),
                index,
                is_new: false,
                start: world,
                routing: bend.line.geometry.routing,
                base: bend.line.base.clone(),
                before: vertices.clone(),
                moved: false,
                vertices,
            };
            return;
        }
        // An arrow its tags hide isn't drawn, so can't be picked.
        let hidden = self.tag_hidden();
        let shown = |l: &&ArrowLine| {
            self.eng
                .connection(&l.id)
                .is_some_and(|c| !hidden.contains(&c.source_id) && !hidden.contains(&c.target_id))
        };
        // A label of an arrow, such as its caption, selects the arrow, and dragging it moves it
        // along the line.
        let label = lines.iter().rev().filter(shown).find_map(|l| {
            l.labels
                .iter()
                .find(|(_, r)| r.contains_point(world))
                .map(|(part, _)| (l.id.clone(), *part))
        });
        if !self.viewing
            && let Some((id, part)) = label
        {
            self.eng.select_connection(&id);
            self.focus = Focus::Canvas;
            self.drag = Drag::Label {
                id,
                part,
                start: world,
                moved: false,
                position: None,
            };
            return;
        }
        let hit = lines
            .iter()
            .rev()
            .filter(shown)
            .find(|l| l.hit(pos, world, &xf));
        if let Some(line) = hit {
            let id = line.id.clone();
            self.eng.select_connection(&id);
            self.focus = Focus::Canvas;
            // Dragging an arrow that bends adds a corner where it was pressed, and drags it.
            if let Some(bend) = &line.bend {
                let geometry = &bend.line.geometry;
                self.drag = Drag::Bend {
                    id: bend.id.clone(),
                    index: vertex_insert_index(geometry, world),
                    is_new: true,
                    start: world,
                    routing: geometry.routing,
                    base: bend.line.base.clone(),
                    before: geometry.vertices.clone(),
                    moved: false,
                    vertices: geometry.vertices.clone(),
                };
                return;
            }
            self.drag = Drag::Slide {
                id,
                start: world,
                pointer: world,
                moved: false,
                offset: None,
            };
            return;
        }
        // Elements.
        if let Some(element) = Self::element_at(&self.eng, world).cloned() {
            let id = element.id().clone();
            self.focus = Focus::Element(id.clone());
            self.selection_before_focus = None;
            if modifiers.shift || modifiers.command || modifiers.ctrl {
                self.eng.toggle_selected(&id, None);
                return;
            }
            let group = self.eng.in_group(&id);
            if !group {
                self.eng.select(&id);
            }
            self.drag = Drag::Move {
                id,
                grab: Point::new(world.x - element.rect.x, world.y - element.rect.y),
                group,
                moved: false,
                placements: Vec::new(),
            };
            return;
        }
        // Empty canvas: stop applying a tag, if one is, clear the selection, unless Shift,
        // Ctrl, or Cmd is held, and draw a selection box.
        if self.tag.applying.is_some() {
            self.apply_tag(None);
        }
        let base = if modifiers.shift || modifiers.command || modifiers.ctrl {
            self.eng.selection.clone()
        } else {
            self.eng.clear_selection();
            Vec::new()
        };
        self.focus = Focus::Canvas;
        self.selection_before_focus = None;
        self.drag = Drag::Select {
            start: world,
            end: world,
            base,
        };
    }

    /// The selection box being drawn, once the pointer has moved far enough to draw one.
    fn select_area(&self) -> Option<Rect> {
        let Drag::Select { start, end, .. } = &self.drag else {
            return None;
        };
        let area = Rect::new(
            start.x.min(end.x),
            start.y.min(end.y),
            (end.x - start.x).abs(),
            (end.y - start.y).abs(),
        );
        (area.width.max(area.height) >= SELECT_THRESHOLD).then_some(area)
    }

    /// Selects the elements wholly inside the box, after those already selected in `base`.
    fn select_inside(&mut self, area: Rect, base: Vec<ElementId>) {
        let inside: Vec<ElementId> = self
            .eng
            .layout()
            .iter()
            .filter(|e| area.contains_rect(&T::drawn_rect(&self.eng, e)))
            .map(|e| e.id().clone())
            .filter(|id| !base.contains(id))
            .collect();
        self.eng.clear_selection();
        self.eng.selection = base.into_iter().chain(inside).collect();
        let count = self.eng.selection.len();
        self.eng.announcement = format!(
            "{count} {} selected.",
            if count == 1 { "element" } else { "elements" }
        );
    }

    /// Whether something is being dragged on the canvas, rather than the canvas itself.
    fn dragging_on_canvas(&self) -> bool {
        matches!(
            self.drag,
            Drag::Move { .. }
                | Drag::Resize { .. }
                | Drag::Connect { .. }
                | Drag::Reconnect { .. }
                | Drag::Select { .. }
        )
    }

    /// Scrolls the view while something is dragged near or past one of its edges, faster the
    /// further past, so it can be taken into new space. Returns whether it scrolled.
    fn edge_scroll(&mut self, pos: Pos2, rect: egui::Rect) -> bool {
        if !self.dragging_on_canvas() {
            return false;
        }
        let speed = |over: f32| {
            if over <= 0.0 {
                0.0
            } else {
                (over / EDGE_SCROLL_ZONE).min(1.0) * EDGE_SCROLL_SPEED
            }
        };
        let by = Vec2::new(
            speed(pos.x - (rect.max.x - EDGE_SCROLL_ZONE))
                - speed(rect.min.x + EDGE_SCROLL_ZONE - pos.x),
            speed(pos.y - (rect.max.y - EDGE_SCROLL_ZONE))
                - speed(rect.min.y + EDGE_SCROLL_ZONE - pos.y),
        );
        if by == Vec2::ZERO {
            return false;
        }
        let before = self.view.scroll;
        self.view.scroll -= by;
        self.view.clamp(rect);
        self.view.scroll != before
    }

    fn drag_to(&mut self, pos: Pos2, world: Point, rect: egui::Rect) {
        self.drag_pointer = world;
        match &mut self.drag {
            Drag::None => {}
            Drag::Pan { scroll, pointer } => {
                self.view.scroll = *scroll + (pos - *pointer);
                self.view.clamp(rect);
            }
            Drag::Select { end, .. } => *end = world,
            Drag::Move {
                id,
                grab,
                group,
                moved,
                placements,
            } => {
                let Some(element) = self.eng.laid(id).cloned() else {
                    return;
                };
                let desired = Point::new(world.x - grab.x, world.y - grab.y);
                if !*moved
                    && (desired.x - element.rect.x).abs() + (desired.y - element.rect.y).abs() < 3.0
                {
                    return;
                }
                *moved = true;
                *placements = if *group {
                    self.eng.group_placements(Point::new(
                        desired.x - element.rect.x,
                        desired.y - element.rect.y,
                    ))
                } else {
                    vec![(id.clone(), self.eng.move_placement(&element, desired))]
                };
            }
            Drag::Resize {
                id,
                corner,
                start,
                rect: r,
            } => {
                if let Some(element) = self.eng.laid(id).cloned() {
                    *r = self.eng.resize_bounds(
                        &element,
                        *corner,
                        Point::new(world.x - start.x, world.y - start.y),
                    );
                }
            }
            Drag::Connect { pointer, .. } => *pointer = world,
            Drag::Reconnect {
                id,
                end,
                pointer,
                current,
                hover,
                edge,
                ..
            } => {
                *pointer = world;
                (*hover, *edge) = end_drag_place(&self.eng, id, *end, current.as_ref(), world);
                let preview = edge.map(|anchor| (id.clone(), *end, anchor));
                self.eng.set_anchor_preview(preview);
            }
            Drag::Slide {
                id,
                start,
                pointer,
                moved,
                offset,
            } => {
                *pointer = world;
                if !*moved && (world.x - start.x).abs() + (world.y - start.y).abs() > 3.0 {
                    *moved = true;
                }
                if *moved {
                    *offset = T::slide_offset(&self.eng, id, world);
                }
            }
            Drag::Bend {
                id,
                index,
                is_new,
                start,
                routing,
                base,
                before,
                moved,
                vertices,
            } => {
                if !*moved && (world.x - start.x).abs() + (world.y - start.y).abs() <= 3.0 {
                    return;
                }
                *moved = true;
                let mut at = snap_vertex(world, BEND_SNAP);
                if *routing == Routing::Elbow {
                    at = constrain_elbow_vertex(base, before, *index, *is_new, at, BEND_SNAP);
                }
                *vertices = if *is_new {
                    with_inserted_vertex(before, *index, at)
                } else {
                    with_moved_vertex(before, *index, at)
                };
                self.eng
                    .set_bend_preview(Some((id.clone(), vertices.clone())));
            }
            Drag::Label {
                id,
                part,
                start,
                moved,
                position,
            } => {
                if !*moved && (world.x - start.x).abs() + (world.y - start.y).abs() <= 3.0 {
                    return;
                }
                *moved = true;
                // Along the line as it's drawn without the label's own preview, which doesn't
                // move it.
                let lines = T::arrow_lines(&self.eng, self.eng.layout(), None);
                let Some(line) = lines.iter().find(|l| l.id == *id) else {
                    return;
                };
                let at = position_along_polyline(&line.points(), world);
                *position = Some(at);
                self.eng.set_label_preview(Some((id.clone(), *part, at)));
            }
        }
    }

    fn release(&mut self, world: Point) {
        let area = self.select_area();
        let drag = std::mem::replace(&mut self.drag, Drag::None);
        self.eng.set_bend_preview(None);
        self.eng.set_label_preview(None);
        self.eng.set_anchor_preview(None);
        match drag {
            Drag::Label {
                id,
                part,
                moved: true,
                position: Some(position),
                ..
            } => {
                self.act(None, |eng| {
                    eng.set_label_position(&id, part, Some(position));
                });
            }
            Drag::Bend {
                id,
                index,
                is_new,
                routing,
                moved: true,
                vertices,
                ..
            } => {
                let (vertices, dropped) = drop_overlapping_vertex(&vertices, index);
                let what = if dropped {
                    "corner removed"
                } else if is_new {
                    "corner added"
                } else {
                    "corner moved"
                };
                self.act(None, |eng| {
                    eng.set_arrow_corners(&id, routing, vertices, what);
                });
            }
            Drag::Select { base, .. } => {
                if let Some(area) = area {
                    self.select_inside(area, base);
                }
            }
            Drag::Move {
                id,
                group,
                moved,
                placements,
                ..
            } => {
                if !moved {
                    if group {
                        self.eng.select(&id);
                    }
                } else if group {
                    self.act(None, |eng| eng.commit_group_move(&placements));
                } else if let Some((_, placement)) = placements.into_iter().next() {
                    self.act(None, |eng| eng.commit_move(&id, placement));
                }
            }
            Drag::Resize { id, rect, .. } => self.act(None, |eng| eng.commit_resize(&id, rect)),
            Drag::Connect { source, .. } => {
                if let Some(target) = self.eng.connect_target_at(&source, world) {
                    let mut added = None;
                    self.act(None, |eng| added = eng.add_connection(&source, &target));
                    // Select the new arrow, or the one already there, so its properties can be
                    // edited without a second click.
                    let drawn = added.or_else(|| {
                        self.eng
                            .connections()
                            .iter()
                            .find(|c| c.source_id == source && c.target_id == target)
                            .map(|c| c.id.clone())
                    });
                    if let Some(id) = drawn {
                        self.eng.select_connection(&id);
                    }
                }
            }
            Drag::Reconnect {
                id,
                end,
                start,
                current,
                ..
            } => match end_drag_place(&self.eng, &id, end, current.as_ref(), world) {
                (Some(target), _) => {
                    self.act(None, |eng| {
                        eng.reconnect(&id, end, &target);
                    });
                }
                // Pressed and let go without moving, it stays where it's routed.
                (None, Some(anchor)) if start.distance(world) >= 3.0 => {
                    self.act(None, |eng| {
                        eng.set_arrow_anchor(&id, end, anchor);
                    });
                }
                _ => {}
            },
            Drag::Slide {
                id,
                start,
                pointer,
                moved: true,
                offset: Some(offset),
            } => {
                let slide = Slide {
                    id: &id,
                    start,
                    pointer,
                    offset,
                };
                self.act(None, |eng| T::commit_slide(eng, slide));
            }
            _ => {}
        }
    }

    // Keyboard

    /// Everything Tab moves through: each element, and the handles of the selected one.
    fn focus_order(&self) -> Vec<Focus> {
        let mut order = Vec::new();
        // The selected arrow's ends first, to move onto other elements with arrow keys.
        if let Some(id) = &self.eng.selected_connection {
            let lines = T::arrow_lines(&self.eng, self.eng.layout(), None);
            for (end, _) in self.arrow_ends(&lines) {
                order.push(Focus::End(id.clone(), end));
            }
        }
        for element in self.eng.layout() {
            order.push(Focus::Element(element.id().clone()));
            if self.eng.selected_id() == Some(element.id()) {
                for corner in self.handles(element) {
                    order.push(Focus::Handle(element.id().clone(), corner));
                }
            }
        }
        order
    }

    fn keyboard_input(&mut self, ui: &mut Ui, rect: egui::Rect) {
        let events = ui.input(|i| i.events.clone());
        for event in events {
            let egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = event
            else {
                continue;
            };
            // While a tag is applied, Enter or Space puts the focused element in it or takes it
            // out, and Escape stops applying it.
            if self.tag.applying.is_some() && !self.viewing {
                if key == Key::Escape {
                    self.apply_tag(None);
                    continue;
                }
                if matches!(key, Key::Enter | Key::Space)
                    && let Focus::Element(id) = self.focus.clone()
                {
                    self.toggle_in_applying(&id);
                    continue;
                }
            }
            let shift = modifiers.shift;
            let dir = match key {
                Key::ArrowLeft => Some(Dir::Left),
                Key::ArrowRight => Some(Dir::Right),
                Key::ArrowUp => Some(Dir::Up),
                Key::ArrowDown => Some(Dir::Down),
                _ => None,
            };
            if let Some(dir) = dir {
                if self.viewing {
                    self.scroll_key(dir, shift, rect);
                    continue;
                }
                if let Focus::End(id, end) = self.focus.clone()
                    && self.eng.selected_connection.as_ref() == Some(&id)
                {
                    let step = if matches!(dir, Dir::Right | Dir::Down) {
                        1
                    } else {
                        -1
                    };
                    if let Some(next) = self.eng.next_reconnect_target(&id, end, step) {
                        self.act(None, |eng| {
                            eng.reconnect(&id, end, &next);
                        });
                    }
                    continue;
                }
                if self.eng.selected_connection.is_some() {
                    let mut used = false;
                    self.act(None, |eng| used = T::connection_key(eng, dir, shift));
                    if used {
                        continue;
                    }
                }
                match self.focus.clone() {
                    Focus::Element(id) if self.eng.element(&id).is_some() => {
                        if !self.eng.is_selected(&id) {
                            self.eng.select(&id);
                        }
                        self.act(None, |eng| eng.arrow_key(&id, dir, shift));
                    }
                    Focus::Handle(id, corner) if self.eng.element(&id).is_some() => {
                        self.act(None, |eng| eng.resize_key(&id, corner, dir, shift));
                    }
                    _ => self.scroll_key(dir, shift, rect),
                }
                continue;
            }
            if self.viewing {
                continue;
            }
            match key {
                Key::Tab => {
                    let order = self.focus_order();
                    if order.is_empty() {
                        continue;
                    }
                    let current = order.iter().position(|f| *f == self.focus);
                    let next = match (current, shift) {
                        (None, false) => 0,
                        (None, true) => order.len() - 1,
                        (Some(i), false) => (i + 1) % order.len(),
                        (Some(i), true) => (i + order.len() - 1) % order.len(),
                    };
                    self.focus = order[next].clone();
                    // Focusing an element selects just it, unless it's already selected.
                    if let Focus::Element(id) = &self.focus
                        && !self.eng.is_selected(id)
                    {
                        let before = self.eng.selection.clone();
                        self.eng.select(id);
                        self.selection_before_focus = Some(before);
                    }
                    if let Some(element) = self.focused_element() {
                        self.eng.announcement = self.eng.accessible_label(&element);
                        self.reveal(element.rect, rect);
                    }
                    if let Focus::End(id, end) = &self.focus
                        && let Some(connection) = self.eng.connection(id)
                    {
                        self.eng.announcement = format!(
                            "{} of {}. Press arrow keys to move it onto another element.",
                            match end {
                                ArrowEnd::Source => "Start",
                                ArrowEnd::Target => "End",
                            },
                            self.eng.connection_name(connection)
                        );
                    }
                }
                Key::Space if shift || modifiers.command || modifiers.ctrl => {
                    if let Focus::Element(id) = self.focus.clone() {
                        let base = self.selection_before_focus.take();
                        self.eng.toggle_selected(&id, base);
                    }
                }
                // F2 types a new name in place, as double-clicking does.
                Key::F2 => {
                    if let Focus::Element(id) = self.focus.clone() {
                        self.start_name_edit(&id, None);
                    }
                }
                Key::Enter => {
                    if let Focus::Element(id) = self.focus.clone() {
                        // Selecting it alone shows its properties; its name is focused then.
                        self.eng.select(&id);
                        self.focus_name = true;
                        self.side_tab = SideTab::Properties;
                        self.side_target = self.properties_target();
                    }
                }
                Key::Escape => {
                    self.eng.clear_selection();
                }
                Key::Delete | Key::Backspace => {
                    self.act(None, |eng| {
                        eng.delete_selection();
                    });
                    if self.eng.element_exists_focus(&self.focus) {
                        continue;
                    }
                    self.focus = Focus::Canvas;
                }
                _ => {}
            }
        }
    }

    /// Cmd or Ctrl and + (or =) zooms in a step, and Cmd or Ctrl and - zooms out, around the
    /// middle of the canvas. The keys are taken, so egui doesn't scale the whole window too.
    fn zoom_keys(&mut self, ui: &Ui, rect: egui::Rect) {
        let mut steps = 0i32;
        ui.input_mut(|i| {
            for modifiers in [egui::Modifiers::COMMAND, egui::Modifiers::CTRL] {
                for key in [Key::Plus, Key::Equals] {
                    while i.consume_key(modifiers, key) {
                        steps += 1;
                    }
                }
                while i.consume_key(modifiers, Key::Minus) {
                    steps -= 1;
                }
            }
        });
        if steps != 0 {
            self.zoom_to(zoom_by_keys(self.view.zoom, steps), rect);
        }
    }

    /// Zooms to `zoom`, around the middle of the canvas.
    fn zoom_to(&mut self, zoom: f32, rect: egui::Rect) {
        self.view.zoom_around(zoom, rect.center(), rect);
        self.view.clamp(rect);
    }

    /// Zooms in `steps` steps, or out with `steps` below 0, around the middle of the canvas, as
    /// the toolbar's zoom buttons do. Before the canvas has been shown it only changes the zoom.
    pub fn zoom_by(&mut self, steps: i32) {
        self.zoom_toward(zoom_by_keys(self.view.zoom, steps));
    }

    /// Zooms back to the canvas's own size, as the toolbar's zoom does.
    pub fn reset_zoom(&mut self) {
        self.zoom_toward(ZOOM_DEFAULT);
    }

    fn zoom_toward(&mut self, zoom: f32) {
        match self.viewport {
            Some(rect) => self.zoom_to(zoom, rect),
            None => self.view.zoom = zoom.clamp(ZOOM_MIN, ZOOM_MAX),
        }
    }

    /// Draws the canvas `percent` large, within the zoom's limits, such as the zoom it was last
    /// drawn at.
    pub fn set_zoom_percent(&mut self, percent: u32) {
        #[expect(clippy::cast_precision_loss, reason = "a percentage")]
        self.zoom_toward(percent as f32 / 100.0);
    }

    /// How large the canvas is drawn, as a whole percentage.
    pub fn zoom_percent(&self) -> u32 {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the zoom is between 10% and 200%"
        )]
        let percent = (self.view.zoom * 100.0).round() as u32;
        percent
    }

    /// Whether there's further to zoom in, and further to zoom out.
    pub fn can_zoom(&self) -> (bool, bool) {
        (
            self.view.zoom < ZOOM_MAX - 1e-3,
            self.view.zoom > ZOOM_MIN + 1e-3,
        )
    }

    /// Moves the canvas for an arrow key, further with Shift.
    fn scroll_key(&mut self, dir: Dir, shift: bool, rect: egui::Rect) {
        let step = if shift { 200.0 } else { 40.0 };
        self.view.scroll += match dir {
            Dir::Left => Vec2::new(step, 0.0),
            Dir::Right => Vec2::new(-step, 0.0),
            Dir::Up => Vec2::new(0.0, step),
            Dir::Down => Vec2::new(0.0, -step),
        };
        self.view.clamp(rect);
    }

    /// Cut, copy, and paste (Cmd or Ctrl and X, C, and V): the selected elements, with
    /// everything they hold and the arrows between them, as text on the system clipboard.
    fn clipboard_input(&mut self, ui: &Ui) {
        let events = ui.input(|i| i.events.clone());
        for event in events {
            match event {
                egui::Event::Copy => match self.eng.copy_selection() {
                    Some(clip) => ui.ctx().copy_text(clip.to_text()),
                    None => self.eng.announcement = "Select elements to copy them.".into(),
                },
                egui::Event::Cut => {
                    let mut clip = None;
                    self.act(None, |eng| clip = eng.cut_selection());
                    match clip {
                        Some(clip) => ui.ctx().copy_text(clip.to_text()),
                        None => self.eng.announcement = "Select elements to cut them.".into(),
                    }
                    if !self.eng.element_exists_focus(&self.focus) {
                        self.focus = Focus::Canvas;
                    }
                }
                egui::Event::Paste(text) => match Clip::<T>::from_text(&text) {
                    Ok(mut clip) => {
                        // Pasted from another diagram, elements and arrows keep only the tags
                        // this one has.
                        let known = |t: &String| self.tag.tags.iter().any(|k| k.id == *t);
                        for element in &mut clip.elements {
                            element.tags.retain(known);
                        }
                        for arrow in &mut clip.connections {
                            arrow.tags.retain(known);
                        }
                        self.act(None, |eng| eng.paste(&clip));
                        if let Some(first) = self.eng.selection.first() {
                            self.focus = Focus::Element(first.clone());
                        }
                    }
                    Err(message) => {
                        self.eng.announcement.clone_from(&message);
                        self.notice = Some(message);
                    }
                },
                _ => {}
            }
        }
    }

    fn focused_element(&self) -> Option<Laid<T>> {
        match &self.focus {
            Focus::Element(id) | Focus::Handle(id, _) => self.eng.laid(id).cloned(),
            Focus::End(..) | Focus::Canvas => None,
        }
    }

    /// Scrolls so `r` (world) is in view.
    fn reveal(&mut self, r: Rect, viewport: egui::Rect) {
        let xf = self.view.transform(viewport);
        let screen = xf.rect(r);
        let mut d = Vec2::ZERO;
        if screen.min.x < viewport.min.x {
            d.x = viewport.min.x - screen.min.x + 20.0;
        } else if screen.max.x > viewport.max.x {
            d.x = viewport.max.x - screen.max.x - 20.0;
        }
        if screen.min.y < viewport.min.y {
            d.y = viewport.min.y - screen.min.y + 20.0;
        } else if screen.max.y > viewport.max.y {
            d.y = viewport.max.y - screen.max.y - 20.0;
        }
        self.view.scroll += d;
        self.view.clamp(viewport);
    }

    pub fn has_content(&self) -> bool {
        !self.eng.elements().is_empty()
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
    fn formatting(&self) -> Formatting {
        Editor::formatting(self)
    }

    fn apply_format(&mut self, format: &Format) {
        Editor::apply_format(self, format);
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

    fn ui(&mut self, ui: &mut Ui) {
        Editor::ui(self, ui);
    }

    fn take_changes(&mut self) -> Vec<Change> {
        Editor::take_changes(self)
    }

    fn content(&self) -> StoredContent {
        Editor::content(self)
    }

    fn replace_content(&mut self, content: &StoredContent) -> Result<(), ContentError> {
        Editor::replace_content(self, content)
    }

    fn set_colors(&mut self, overrides: &BTreeMap<String, String>) {
        Editor::set_colors(self, overrides);
    }

    fn set_line_weight(&mut self, weight: LineWeight) {
        Editor::set_line_weight(self, weight);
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

    fn scene(&self) -> Scene {
        Editor::scene(self)
    }

    fn has_content(&self) -> bool {
        Editor::has_content(self)
    }

    fn viewing(&self) -> bool {
        Editor::viewing(self)
    }

    fn set_viewing(&mut self, viewing: bool) {
        Editor::set_viewing(self, viewing);
    }

    fn set_legend_version(&mut self, version: &str) {
        Editor::set_legend_version(self, version);
    }

    fn zoom_by(&mut self, steps: i32) {
        Editor::zoom_by(self, steps);
    }

    fn set_tags(
        &mut self,
        tags: &[hiero_core::tags::DiagramTag],
        scenes: &[hiero_core::tags::DiagramScene],
    ) {
        Editor::set_tags(self, tags, scenes);
    }

    fn reset_zoom(&mut self) {
        Editor::reset_zoom(self);
    }

    fn set_zoom_percent(&mut self, percent: u32) {
        Editor::set_zoom_percent(self, percent);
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

    fn perspective_names(&self) -> Vec<String> {
        Editor::perspective_names(self)
    }

    fn perspective(&self) -> Option<String> {
        Editor::perspective(self).map(str::to_owned)
    }

    fn set_perspective(&mut self, name: Option<&str>) {
        Editor::set_perspective(self, name);
    }

    fn apply_tag(&mut self, id: Option<&str>) {
        Editor::apply_tag(self, id);
    }

    fn zoom_percent(&self) -> u32 {
        Editor::zoom_percent(self)
    }

    fn zoom_to_remember(&self) -> Option<u32> {
        Editor::zoom_to_remember(self)
    }

    fn fit_when_first_viewed(&mut self) {
        self.fit_pending = true;
    }

    fn can_zoom(&self) -> (bool, bool) {
        Editor::can_zoom(self)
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

    fn set_diagram_names(&mut self, names: BTreeMap<DiagramId, String>) {
        Editor::set_diagram_names(self, names);
    }

    fn take_request(&mut self) -> Option<DiagramRequest> {
        Editor::take_request(self)
    }

    fn link_diagram(&mut self, element: &ElementId, diagram: Option<DiagramId>) -> bool {
        Editor::link_diagram(self, element, diagram)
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
mod tests {
    use super::*;

    #[test]
    fn a_fade_leaves_out_what_is_drawn_over_it_in_cells_that_dont_overlap() {
        let r = |x0: f32, y0: f32, x1: f32, y1: f32| {
            egui::Rect::from_min_max(Pos2::new(x0, y0), Pos2::new(x1, y1))
        };
        let outer = r(0.0, 0.0, 100.0, 60.0);
        assert_eq!(uncovered(outer, &[]), vec![outer]);
        // Two components side by side in an application, and one reaching out of it.
        let holes = [
            r(10.0, 20.0, 40.0, 50.0),
            r(60.0, 20.0, 90.0, 50.0),
            r(80.0, -10.0, 120.0, 5.0),
        ];
        let cells = uncovered(outer, &holes);
        let area: f32 = cells.iter().map(egui::Rect::area).sum();
        let covered = 2.0 * 30.0 * 30.0 + 20.0 * 5.0;
        assert!((area - (outer.area() - covered)).abs() < 0.01, "{area}");
        for (i, a) in cells.iter().enumerate() {
            assert!(holes.iter().all(|h| !h.intersects(a.shrink(0.01))));
            for b in &cells[i + 1..] {
                assert!(!a.shrink(0.01).intersects(*b), "{a:?} {b:?}");
            }
        }
    }

    #[test]
    fn the_grid_cycles_through_dots_lines_and_none_reading_a_hidden_grid_as_none() {
        let ctx = egui::Context::default();
        assert_eq!(grid_mode(&ctx), GridMode::Dots);
        // A grid hidden before it had modes.
        ctx.data_mut(|d| d.insert_persisted(grid_shown_id(), false));
        assert_eq!(grid_mode(&ctx), GridMode::None);
        set_grid_mode(&ctx, GridMode::None.next());
        assert_eq!(grid_mode(&ctx), GridMode::Dots);
        set_grid_mode(&ctx, GridMode::Dots.next());
        assert_eq!(grid_mode(&ctx), GridMode::Lines);
        assert_eq!(GridMode::Lines.next(), GridMode::None);
    }

    #[test]
    fn the_panels_dock_and_lock_and_are_kept() {
        let ctx = egui::Context::default();
        assert_eq!(panels(&ctx), Panels::default());
        assert_eq!(panels(&ctx).label(), "Tabbed (auto-switch)");
        let locked = Panels {
            docked: false,
            locked: true,
        };
        set_panels(&ctx, locked);
        assert_eq!(panels(&ctx), locked);
        assert_eq!(locked.label(), "Tabbed (locked)");
        let docked = Panels {
            docked: true,
            ..locked
        };
        set_panels(&ctx, docked);
        assert_eq!(panels(&ctx), docked);
        assert_eq!(docked.label(), "Docked right");
    }

    #[test]
    fn the_three_layouts_once_kept_become_docked_or_locked() {
        for (key, expected) in [
            (
                "docked",
                Panels {
                    docked: true,
                    locked: false,
                },
            ),
            (
                "tabbed-manual",
                Panels {
                    docked: false,
                    locked: true,
                },
            ),
            ("tabbed-auto", Panels::default()),
        ] {
            let ctx = egui::Context::default();
            ctx.data_mut(|d| d.insert_persisted(legacy_panel_mode_id(), key.to_owned()));
            assert_eq!(panels(&ctx), expected, "{key}");
        }
    }

    #[test]
    fn the_wheel_scrolls_sideways_with_shift() {
        let viewport = egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0));
        let options = egui::InputOptions::default();
        let scroll =
            |unit, shift| wheel_scroll(unit, Vec2::new(0.0, -2.0), shift, &options, viewport);
        assert_eq!(
            scroll(egui::MouseWheelUnit::Point, false),
            Vec2::new(0.0, -2.0)
        );
        assert_eq!(
            scroll(egui::MouseWheelUnit::Point, true),
            Vec2::new(-2.0, 0.0)
        );
        assert_eq!(
            scroll(egui::MouseWheelUnit::Line, false),
            Vec2::new(0.0, -2.0 * options.line_scroll_speed)
        );
    }

    #[test]
    fn zoom_keys_step_by_ten_percent() {
        let near = |a: f32, b: f32| (a - b).abs() < 1e-4;
        assert!(near(zoom_by_keys(0.5, 1), 0.6));
        assert!(near(zoom_by_keys(0.5, -1), 0.4));
        assert!(near(zoom_by_keys(0.35, 1), 0.4));
        assert!(near(zoom_by_keys(0.35, -1), 0.3));
        assert!(near(zoom_by_keys(1.0, 1), 1.1));
        assert!(near(zoom_by_keys(2.0, 1), ZOOM_MAX));
        assert!(near(zoom_by_keys(0.1, -1), ZOOM_MIN));
    }
}
