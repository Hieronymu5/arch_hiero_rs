//! The diagram editor every diagram type shares: a palette, a zoomable canvas where elements
//! are selected, moved, resized, connected, and removed with the pointer or the keyboard, and
//! a properties panel each type fills in. Changes are reported to the app, which saves them
//! and keeps their undo history.

use std::borrow::Cow;
use std::collections::BTreeMap;

use egui::{Align2, Color32, CursorIcon, Id, Key, Pos2, RichText, Sense, Stroke, Ui, Vec2};
use hiero_core::arrow_path::{
    BEND_SNAP, BaseRoute, ConnectionAnchor, Routing, constrain_elbow_vertex,
    drop_overlapping_vertex, position_along_polyline, snap_vertex, vertex_insert_index,
    with_inserted_vertex, with_moved_vertex, without_vertex,
};
use hiero_core::clipboard::Clip;
use hiero_core::engine::{ArrowEnd, Corner, DiagramType, Dir, Engine, LabelPart, Laid, Placement};
use hiero_core::geometry::{GRID, Point, Rect, Size};
use hiero_core::layout::viewed_area;
use hiero_core::legend::Stamp;
use hiero_core::model::{ColorScheme, ConnectionId, DiagramId, ElementId, KindInfo};
use hiero_core::scene::{Node, Scene};
use hiero_core::stored::{ContentError, StoredContent};

use crate::paint::{PaintCache, Transform, paint_nodes, paint_scene_hiding, world_line};
use crate::theme::{
    page_button, palette, palette_button, palette_button_with_room, selection_color,
};
use crate::view::{View, ZOOM_MAX, ZOOM_MIN, ZOOM_STEP};
use crate::widgets::{self, PROPERTIES_ITEM_SIZE, heading, properties_heading, select};

mod canvas;
mod diagram_editor;
mod inline;
mod keyboard;
mod layout;
mod links;
mod palette_packs;
mod palette_panel;
mod perspective;
mod pointer;
mod properties;
mod props_cx;
mod settings;
mod tags;
mod view_trait;

pub use diagram_editor::DiagramEditor;
pub use palette_packs::{PackGroup, PackItem, PalettePack};
pub use props_cx::PropsCx;
pub use settings::{
    Change, DetailsEdit, DiagramRequest, GridMode, Panels, ZOOMED_OUT_PERCENT,
    diagram_details_form, forget_field, grid_mode, panels, set_grid_mode, set_panels,
    sidebar_content,
};
pub use view_trait::{ArrowLine, Bend, DiagramView, PaletteExtra, Slide, texts_of};

use links::LinkMarks;
use perspective::badge_height;
#[cfg(test)]
use perspective::uncovered;
use props_cx::{end_drag_place, routing_change};
use settings::{PALETTE_ICON, dark_canvas, lock_button, paper_colors};
#[cfg(test)]
use settings::{grid_shown_id, legacy_panel_mode_id};

/// How far from a corner's middle, in screen points, a press picks it up.
const VERTEX_TARGET: f32 = 10.0;
/// The radius of the dot drawn on each corner of a selected arrow.
const VERTEX_DOT: f32 = 5.5;
/// How far from an end of the selected arrow, in screen points, a press picks it up to move it
/// onto another element, and the radius of the dot drawn there.
const END_TARGET: f32 = 10.0;
const END_DOT: f32 = 5.5;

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
enum PaletteDrag {
    /// The entry at this place in the palette: the type's kinds, then its other entries.
    Entry(usize),
    /// One of a pack's, such as an AWS icon.
    Item(PackItem),
}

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
    /// How the arrows are drawn with the perspective shown, for the content and the faded
    /// arrows they were made from.
    arrows_cache: Option<(u64, perspective::FadedArrows, perspective::ArrowScenes)>,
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
    /// The palette entry being dragged, and where it was pressed,
    /// to add it if it's let go there: a click.
    palette_press: Option<(PaletteDrag, Pos2)>,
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

/// The canvas while editing (see `canvas_bounds`), with room for all of each element that's
/// drawn, such as a C4 person's head above their box.
fn canvas_of<T: DiagramView>(eng: &Engine<T>) -> Rect {
    hiero_core::layout::canvas_bounds(
        eng.layout()
            .iter()
            .flat_map(|e| [e.rect, T::drawn_rect(eng, e)]),
    )
}

/// The top left of what editing first shows: the origin, or further up or left when something is
/// drawn past it, so its start isn't cut off.
fn editing_start<T: DiagramView>(eng: &Engine<T>) -> Point {
    let drawn = hiero_core::tags::bounds_of(eng.layout().iter().map(|e| T::drawn_rect(eng, e)));
    drawn.map_or_else(Point::default, |drawn| {
        let area = viewed_area(drawn, drawn);
        let past = |drawn: f64, start: f64| if drawn < 0.0 { start } else { 0.0 };
        Point::new(past(drawn.x, area.x), past(drawn.y, area.y))
    })
}

impl<T: DiagramView> Editor<T> {
    pub fn new(eng: Engine<T>, salt: Id) -> Self {
        let mut view = View::default().with_paper(canvas_of(&eng));
        let start = editing_start(&eng);
        // The view starts on the origin.
        #[expect(clippy::cast_possible_truncation, reason = "canvas pixels")]
        let past = Vec2::new(start.x as f32, start.y as f32);
        view.scroll -= past;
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
        let canvas = canvas_of(&self.eng);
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
#[cfg(test)]
mod tests;
