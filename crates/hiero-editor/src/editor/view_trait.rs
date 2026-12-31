//! The diagram-type view contract: how a diagram type draws its scene, exposes arrows for
//! picking and sliding, provides palette extras, and renders its properties.

use egui::{Pos2, RichText, Ui};
use hiero_core::arrow_path::{ArrowRoute, Routing};
use hiero_core::drawn_arrow::DrawnArrow;
use hiero_core::engine::{Conn, DiagramType, Dir, El, Engine, LabelPart, Laid};
use hiero_core::geometry::{Point, Rect, Size};
use hiero_core::legend::{LegendBeside, Stamp};
use hiero_core::look::{ArrowText, link_mark_corner};
use hiero_core::model::{ConnectionId, ElementId, KindInfo};
use hiero_core::perspectives::Perspective;
use hiero_core::scene::{Node, Scene};
use hiero_core::text::MeasureText;

use super::{Bend, PropsCx, routing_change};
use crate::formatting::{ArrowFormatting, ElementFormatting, Format, LayerOrder};
use crate::paint::Transform;
use crate::theme::page_button;
use crate::widgets;

/// An entry of a pack: its id, as the type knows it, and its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PackItem {
    pub id: &'static str,
    pub label: &'static str,
}

/// Entries of a pack under one heading, such as AWS's "Compute".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackGroup {
    pub label: &'static str,
    /// The colour of the stripe down its heading's left side.
    pub color: &'static str,
    pub items: Vec<PackItem>,
}

/// A pack a diagram has in its palette, such as AWS's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PalettePack {
    pub id: &'static str,
    pub label: &'static str,
    pub groups: Vec<PackGroup>,
}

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

impl ArrowLine {
    /// `arrow`'s line, to select and bend it by.
    pub fn plain(arrow: DrawnArrow) -> Self {
        Self {
            bend: Some(Bend {
                id: arrow.id.clone(),
                line: arrow.bend,
            }),
            id: arrow.id,
            from: arrow.look.from,
            to: arrow.look.to,
            boxes: Vec::new(),
            labels: Vec::new(),
        }
    }

    /// `arrow`'s line, and its labels to drag along it.
    pub fn with_labels(arrow: DrawnArrow, measure: &dyn MeasureText) -> Self {
        let labels = arrow.look.label_rects(measure);
        Self {
            labels,
            ..Self::plain(arrow)
        }
    }

    /// Points along the line, from its start to its end.
    pub fn points(&self) -> Vec<Point> {
        self.bend.as_ref().map_or_else(
            || vec![self.from, self.to],
            |b| b.line.geometry.polyline.clone(),
        )
    }

    /// Whether the screen point `pos` is on the line or one of its boxes, `world` being where
    /// it is on the canvas.
    pub(super) fn hit(&self, pos: Pos2, world: Point, xf: &Transform) -> bool {
        self.boxes.iter().any(|b| b.contains_point(world))
            || self
                .points()
                .windows(2)
                .any(|w| distance_to_segment(pos, xf.pos(w[0]), xf.pos(w[1])) <= 6.0)
    }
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
    fn perspectives(eng: &Engine<Self>) -> Vec<String> {
        if !Self::HAS_PERSPECTIVES {
            return Vec::new();
        }
        hiero_core::perspectives::names(
            eng.elements()
                .iter()
                .map(|e| Self::element_perspectives(&e.props)),
        )
    }

    /// The perspective `name` of `element`, whose badge it shows; nothing when it hasn't the
    /// perspective; `None` too for an element that isn't faded without one, such as a
    /// boundary.
    fn perspective_of(element: &Laid<Self>, name: &str) -> Option<Option<Perspective>> {
        if !Self::HAS_PERSPECTIVES {
            return None;
        }
        let shown =
            hiero_core::perspectives::shown(Self::element_perspectives(&element.el.props), name);
        if shown.is_none() && !Self::fades_without_perspective(element.el.kind) {
            return None;
        }
        Some(shown)
    }

    /// The area an element is drawn in, for its selection outline and for picking it with the
    /// pointer. A figure's reaches down to the end of its name, which may go below its area.
    fn drawn_rect(_eng: &Engine<Self>, element: &Laid<Self>) -> Rect {
        element.rect
    }

    /// Whether the pointer at `p` is on an element, to pick it: in the area it's drawn in,
    /// unless some of that can be picked through, such as inside a physical diagram's overlay.
    fn is_at(eng: &Engine<Self>, element: &Laid<Self>, p: Point) -> bool {
        Self::drawn_rect(eng, element).contains_point(p)
    }

    /// Where the mark that says an element opens a diagram goes: its top-left corner. It's
    /// usually just inside the element's top-right corner.
    fn link_mark_at(_eng: &Engine<Self>, element: &Laid<Self>) -> Point {
        link_mark_corner(element.rect)
    }

    /// Whether a perspective's badge sits inside its element's right edge, only its rounded end
    /// past it, rather than centred on the corner.
    const TUCKS_BADGES: bool = false;

    /// The corner a perspective's badge is centred on, or tucked into (see `TUCKS_BADGES`): the element's top-right one, or, for an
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

    /// The packs of entries the diagram adds to its palette, such as a physical diagram's AWS
    /// icons. With any, the type's own are a group of their own, above them.
    fn palette_packs(_eng: &Engine<Self>) -> Vec<PalettePack> {
        Vec::new()
    }

    /// The icon of a pack's entry `id`, as a Base64 data URI.
    fn pack_item_icon(_id: &str) -> Option<String> {
        None
    }

    /// How large what a pack's entry `id` adds is.
    fn pack_item_size(_eng: &Engine<Self>, _id: &str) -> Size {
        Size::default()
    }

    /// Adds a pack's entry `id`, and selects it: at `at`, where it was dropped, or else at a
    /// free spot.
    fn add_pack_item(_eng: &mut Engine<Self>, _id: &str, _at: Option<Point>) {}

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

    /// Draws the element `id` over the next one, or under the one before it, for a type that
    /// offers it in `element_formatting`.
    fn reorder(_eng: &mut Engine<Self>, _id: &ElementId, _order: LayerOrder) {}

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

/// Where each arrow's texts are drawn, for `DiagramView::arrow_texts`, from the arrows as drawn.
pub fn texts_of<'a>(
    arrows: impl IntoIterator<Item = (&'a ConnectionId, &'a hiero_core::look::ArrowLook)>,
    measure: &dyn MeasureText,
) -> Vec<(ConnectionId, ArrowText, Rect)> {
    arrows
        .into_iter()
        .flat_map(|(id, look)| {
            look.text_rects(measure)
                .into_iter()
                .map(|(field, rect)| (id.clone(), field, rect))
        })
        .collect()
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
}

/// Implements `DiagramView::LINE_TEXT`, `arrow_text`, and `with_arrow_text` for a diagram type
/// whose arrows have one text to type in place: an `Option<String>` field, and the `ArrowText`
/// it's drawn as.
#[macro_export]
macro_rules! arrow_text_methods {
    ($arrow:path, $field:ident, $text:ident) => {
        const LINE_TEXT: Option<hiero_core::look::ArrowText> =
            Some(hiero_core::look::ArrowText::$text);

        fn arrow_text(arrow: &$arrow, field: hiero_core::look::ArrowText) -> String {
            let text = (field == hiero_core::look::ArrowText::$text).then_some(&arrow.$field);
            text.cloned().flatten().unwrap_or_default()
        }

        fn with_arrow_text(
            arrow: &$arrow,
            field: hiero_core::look::ArrowText,
            text: &str,
        ) -> $arrow {
            let mut arrow = arrow.clone();
            if field == hiero_core::look::ArrowText::$text {
                let text = text.trim();
                arrow.$field = (!text.is_empty()).then(|| text.to_owned());
            }
            arrow
        }
    };
}
