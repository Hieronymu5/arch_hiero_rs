//! The editing engine every diagram type shares: elements added from a palette, moved,
//! resized, held in containers that grow to fit them, connected by arrows, and removed, with
//! what changed described for screen readers. A port of the prototype's `ElementEditor`.
//!
//! Each diagram type implements [`DiagramType`]. Its hooks receive the engine and can call the
//! `base_*` methods for the default behaviour, as the prototype's overrides call `super`.

use std::collections::{HashMap, HashSet};
use std::fmt::Debug;
use std::hash::Hash;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::arrow_path::{ArrowRoute, ConnectionAnchor, Routing};
use crate::file_check::{DescriptionRule, Field};
use crate::geometry::{GRID, MOVE_STEP, Point, Rect, Size, fmt_num, snap_by};
use crate::layout::{
    ContainerRect, MIN_CONTAINER_SIZE, MIN_ELEMENT_SIZE, canvas_bounds, child_placement_area,
    clamp_into, content_area, find_free_position, fit_container, placement_area, resize_element,
    resize_from_top_left, snap_to_grid_by,
};
pub use crate::look::LabelPart;
use crate::model::{
    ColorScheme, Connection, ConnectionId, ContainerLook, DiagramTypeId, Element, ElementId,
    KindInfo, LineWeight, Resizable,
};
use crate::text::{MeasureText, font_metrics};

/// A diagram type's element.
pub type El<T> = Element<<T as DiagramType>::Kind, <T as DiagramType>::Props>;
/// A diagram type's arrow.
pub type Conn<T> = Connection<<T as DiagramType>::Arrow>;

/// Where an element goes: its position and the container it sits in, if any.
#[derive(Debug, Clone, PartialEq)]
pub struct Placement {
    pub position: Point,
    pub parent_id: Option<ElementId>,
}

/// The elements added when an element is placed, new one first, and the elements already
/// there if the type changed them.
pub struct Created<T: DiagramType> {
    pub added: Vec<El<T>>,
    pub existing: Option<Vec<El<T>>>,
}

/// The smallest an element can be resized to, and what it holds that it must stay around.
#[derive(Debug, Clone, PartialEq)]
pub struct ResizeLimits {
    pub min_size: Size,
    pub children: Vec<Rect>,
    /// Lets its top-left corner go past its container's content area, which the type keeps it
    /// in some other way, such as a zone in a network, which the network grows round.
    pub unbounded: bool,
}

/// The corner a resize handle sits on, which moves when it's dragged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Corner {
    TopLeft,
    BottomRight,
}

/// An arrow key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Dir {
    Left,
    Right,
    Up,
    Down,
}

impl Dir {
    /// The step it moves an element by: a grid square, or five with Shift.
    pub fn offset(self, shift: bool) -> Point {
        self.offset_by(GRID, shift)
    }

    /// The step it moves an element whose grid is `step` by: one step, or five grid squares
    /// with Shift.
    pub fn offset_by(self, step: f64, shift: bool) -> Point {
        let step = if shift { GRID * 5.0 } else { step };
        match self {
            Self::Left => Point::new(-step, 0.0),
            Self::Right => Point::new(step, 0.0),
            Self::Up => Point::new(0.0, -step),
            Self::Down => Point::new(0.0, step),
        }
    }

    pub const fn is_across(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }

    /// -1 for left and up, 1 for right and down.
    pub const fn sign(self) -> i32 {
        match self {
            Self::Left | Self::Up => -1,
            Self::Right | Self::Down => 1,
        }
    }
}

/// What's to go in a container: an element, or one about to be added from a palette entry.
pub enum Child<'a, T: DiagramType> {
    Element(&'a El<T>),
    Entry(&'static KindInfo<T::Kind>),
}

impl<T: DiagramType> Clone for Child<'_, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: DiagramType> Copy for Child<'_, T> {}

impl<T: DiagramType> Child<'_, T> {
    /// Its kind.
    pub fn kind(&self) -> T::Kind {
        match self {
            Self::Element(e) => e.kind,
            Self::Entry(k) => k.kind,
        }
    }
}

/// Whether a container of kind `container` can hold `child`: as its kind says, unless the type
/// has a problem with it.
pub fn can_hold<T: DiagramType>(
    container: &'static KindInfo<T::Kind>,
    child: Child<'_, T>,
) -> bool {
    container.can_contain.contains(&child.kind()) && T::hold_problem(container, child).is_none()
}

/// A placed element laid out, with what every diagram type needs to draw it.
pub struct Laid<T: DiagramType> {
    pub el: El<T>,
    /// Where it's drawn: its position, and its size once containers have grown to fit.
    pub rect: Rect,
    pub info: &'static KindInfo<T::Kind>,
    /// Whether it can hold other elements.
    pub is_container: bool,
    /// Whether it's drawn as a filled region with its name as a header.
    pub is_region: bool,
    pub header: f64,
    pub padding: f64,
    pub footer: f64,
    /// Whether its text sits at the top, above elements it holds.
    pub text_at_top: bool,
    pub is_resizable: bool,
    pub child_count: usize,
    pub parent_label: Option<String>,
}

impl<T: DiagramType> Clone for Laid<T> {
    fn clone(&self) -> Self {
        Self {
            el: self.el.clone(),
            rect: self.rect,
            info: self.info,
            is_container: self.is_container,
            is_region: self.is_region,
            header: self.header,
            padding: self.padding,
            footer: self.footer,
            text_at_top: self.text_at_top,
            is_resizable: self.is_resizable,
            child_count: self.child_count,
            parent_label: self.parent_label.clone(),
        }
    }
}

impl<T: DiagramType> std::fmt::Debug for Laid<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Laid")
            .field("el", &self.el)
            .field("rect", &self.rect)
            .finish_non_exhaustive()
    }
}

impl<T: DiagramType> Laid<T> {
    pub fn id(&self) -> &ElementId {
        &self.el.id
    }

    pub fn container_rect(&self) -> ContainerRect {
        ContainerRect {
            rect: self.rect,
            header: self.header,
            padding: self.padding,
            footer: self.footer,
        }
    }
}

/// Text read by screen readers, and shown as status, after a change.
fn list_of(labels: &[String]) -> String {
    match labels.len() {
        0 => String::new(),
        1 => labels[0].clone(),
        2 => format!("{} and {}", labels[0], labels[1]),
        n => format!("{}, and {}", labels[..n - 1].join(", "), labels[n - 1]),
    }
}

/// Such as "CRM", "CRM and Billing", or "CRM, Billing, and Orders".
pub fn list_labels(labels: &[String]) -> String {
    list_of(labels)
}

/// The ids of everything `id` holds, and everything that holds, and so on.
pub fn descendant_ids<K, P>(elements: &[Element<K, P>], id: &ElementId) -> HashSet<ElementId> {
    let mut found: HashSet<ElementId> = HashSet::new();
    let mut parents: Vec<ElementId> = vec![id.clone()];
    while !parents.is_empty() {
        let children: Vec<ElementId> = elements
            .iter()
            .filter(|e| {
                e.parent_id.as_ref().is_some_and(|p| parents.contains(p))
                    && !found.contains(&e.id)
                    && e.id != *id
            })
            .map(|e| e.id.clone())
            .collect();
        found.extend(children.iter().cloned());
        parents = children;
    }
    found
}

/// An end of an arrow: where it starts, or where it points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArrowEnd {
    Source,
    Target,
}

impl ArrowEnd {
    /// The element `connection` has at this end.
    pub fn of<A>(self, connection: &Connection<A>) -> &ElementId {
        match self {
            Self::Source => &connection.source_id,
            Self::Target => &connection.target_id,
        }
    }

    /// `connection`'s source and target with this end on `element`.
    pub fn moved<'a, A>(
        self,
        connection: &'a Connection<A>,
        element: &'a ElementId,
    ) -> (&'a ElementId, &'a ElementId) {
        match self {
            Self::Source => (element, &connection.target_id),
            Self::Target => (&connection.source_id, element),
        }
    }

    /// The same end, as arrow lines name it.
    pub const fn line_end(self) -> crate::arrow_path::End {
        match self {
            Self::Source => crate::arrow_path::End::From,
            Self::Target => crate::arrow_path::End::To,
        }
    }

    /// The other end.
    pub fn other(self) -> Self {
        match self {
            Self::Source => Self::Target,
            Self::Target => Self::Source,
        }
    }
}

/// A diagram type's rules. Every hook has a default; a type overrides what it needs, calling
/// the engine's `base_*` methods for the usual behaviour.
pub trait DiagramType: Sized + 'static {
    const ID: DiagramTypeId;
    type Kind: Copy + Eq + Hash + Debug + Serialize + DeserializeOwned + Send + Sync + 'static;
    type Props: Clone
        + Default
        + PartialEq
        + Debug
        + Serialize
        + DeserializeOwned
        + Send
        + Sync
        + 'static;
    type Arrow: Clone
        + Default
        + PartialEq
        + Debug
        + Serialize
        + DeserializeOwned
        + Send
        + Sync
        + 'static;
    type Colors: ColorScheme;

    /// The fields an arrow can have, in the order a diagram file checks them.
    const ARROW_FIELDS: &'static [Field] = &[];
    /// Whether one element can have several arrows to another, such as a sequence diagram's
    /// messages, which are told apart by their order.
    const REPEATED_ARROWS: bool = false;
    /// Whether an element can have an arrow to itself, such as a message a participant sends
    /// itself.
    const SELF_ARROWS: bool = false;
    /// Whether an arrow can start or end on another arrow joining two elements, as an
    /// ArchiMate association can on a flow. Such an end holds that arrow's id; removing the
    /// arrow removes those on it.
    const ARROWS_ON_ARROWS: bool = false;
    /// The arrow whose line runs through `point` on the canvas, for dropping an arrow being
    /// drawn onto it, where the type has `ARROWS_ON_ARROWS`.
    fn arrow_at(_eng: &Engine<Self>, _point: Point) -> Option<ConnectionId> {
        None
    }
    /// Whether the arrows have a say in where the elements go, such as a sequence diagram's
    /// messages spacing its participants apart to fit their text, so the elements are
    /// arranged again whenever the arrows change.
    const ARROWS_ARRANGE: bool = false;
    /// How long the description of a kind with one can be.
    const DESCRIPTION: DescriptionRule = DescriptionRule {
        max: 0,
        max_lines: None,
    };

    /// The fields an element of `kind` can have beyond the common ones, in the order a diagram
    /// file checks them.
    fn file_fields(_kind: Self::Kind) -> &'static [Field] {
        &[]
    }

    /// The fields an element as a file has it can have beyond its kind's `file_fields`, which
    /// depend on the element itself, such as a C4 deployment node's technology and count:
    /// checked with them. Unset means only its kind's.
    fn more_file_fields(_kind: Self::Kind, _element: &Map<String, Value>) -> &'static [Field] {
        &[]
    }

    /// The fields an element can have that `check_file_element` checks itself, such as a C4
    /// element's Structurizr details, beyond those with simple rules.
    const ELEMENT_CHECKED_KEYS: &'static [&'static str] = &[];
    /// The same for an arrow, checked by `check_file_arrow`.
    const ARROW_CHECKED_KEYS: &'static [&'static str] = &[];

    /// The `ELEMENT_CHECKED_KEYS` an element of `kind` can have, such as only a conceptual
    /// entity's attributes: all of them, unless the type says otherwise.
    fn element_checked_keys(_kind: Self::Kind) -> &'static [&'static str] {
        Self::ELEMENT_CHECKED_KEYS
    }

    /// Checks what an element in a file has beyond the common fields and its `file_fields`:
    /// the `ELEMENT_CHECKED_KEYS`. `at` names it, for the message, such as "“Booking”".
    fn check_file_element(
        _kind: Self::Kind,
        _element: &Map<String, Value>,
        _at: &str,
    ) -> Result<(), String> {
        Ok(())
    }

    /// Checks an arrow in a file of a diagram of `subtype` beyond its `ARROW_FIELDS`: the
    /// `ARROW_CHECKED_KEYS`, and what its diagram's sub type allows. `at` names it.
    fn check_file_arrow(
        _arrow: &Map<String, Value>,
        _subtype: Option<&str>,
        _at: &str,
    ) -> Result<(), String> {
        Ok(())
    }

    /// Checks what an arrow between elements of kinds `ends` (source, target) can have that an
    /// arrow between others can't, such as a relationship's cardinality, which only one between
    /// two conceptual entities has. `ends` is unset for an arrow with an end on another arrow.
    /// The message, without who it's about.
    fn check_arrow_ends(
        _arrow: &Map<String, Value>,
        _ends: Option<(Self::Kind, Self::Kind)>,
    ) -> Result<(), String> {
        Ok(())
    }

    /// Checks a file's diagram-level fields of the type's own (see
    /// `DiagramTypeId::diagram_fields`), given its elements. The message is the whole of it,
    /// such as "The diagram: …".
    fn check_file_diagram(
        _diagram: &Map<String, Value>,
        _elements: &[Value],
    ) -> Result<(), String> {
        Ok(())
    }

    /// Whether the palette entry `entry` is left out of the palette on a diagram with
    /// `settings`, such as a C4 deployment node everywhere but on a deployment diagram.
    fn palette_hidden(entry: &KindInfo<Self::Kind>, _settings: &DiagramSettings) -> bool {
        entry.palette_hidden
    }

    /// The heading above the palette entry `entry` on a diagram with `settings`, such as
    /// "Boundaries" over the first boundary it offers.
    fn palette_heading(
        entry: &KindInfo<Self::Kind>,
        _settings: &DiagramSettings,
    ) -> Option<&'static str> {
        entry.palette_heading
    }

    /// Whether Auto Arrange can lay the type's diagrams out again, in ranks: see
    /// [`Engine::lay_out_again`].
    const AUTO_ARRANGE: bool = false;

    /// Whether `element` goes first when Auto Arrange breaks loops of arrows, such as a C4
    /// person, so what uses the system sits above it.
    fn laid_out_first(_element: &El<Self>) -> bool {
        false
    }

    /// How a diagram with `settings` lays itself out, which Auto Arrange follows: the way its
    /// arrows run, and its gaps between ranks and between elements in a rank, in canvas
    /// pixels; `None` to try down and across and keep the tidier.
    fn own_layout(
        _settings: &DiagramSettings,
    ) -> Option<(
        crate::auto_layout::LayoutDirection,
        Option<f64>,
        Option<f64>,
    )> {
        None
    }

    /// Whether one element can have several arrows to another on a diagram of `subtype`:
    /// `REPEATED_ARROWS`, or on a dynamic C4 diagram, steps told apart by their order.
    fn repeated_arrows(_subtype: Option<&str>) -> bool {
        Self::REPEATED_ARROWS
    }

    /// An arrow's properties as stored, with each value in its one canonical form, such as
    /// blank text left out.
    fn normalized_arrow(arrow: Self::Arrow) -> Self::Arrow {
        arrow
    }

    /// The elements offered in the palette, in order.
    fn palette() -> &'static [KindInfo<Self::Kind>];

    /// Each kind's first palette entry, in palette order: the kinds themselves, where the
    /// palette offers a kind more than once, such as a C4 container for each container type.
    fn kinds() -> Vec<&'static KindInfo<Self::Kind>> {
        let mut seen = Vec::new();
        Self::palette()
            .iter()
            .filter(|k| {
                let new = !seen.contains(&k.kind);
                seen.push(k.kind);
                new
            })
            .collect()
    }

    fn info(kind: Self::Kind) -> &'static KindInfo<Self::Kind> {
        Self::palette()
            .iter()
            .find(|k| k.kind == kind)
            .expect("every kind is in the palette")
    }

    /// What a new diagram starts with.
    fn starting_elements(_eng: &mut Engine<Self>) -> Vec<El<Self>> {
        Vec::new()
    }

    /// The elements arranged by the type's own rules, such as zones filling their network.
    fn arrange(_eng: &Engine<Self>, elements: Vec<El<Self>>) -> Vec<El<Self>> {
        elements
    }

    /// The elements with one resized to `rect`, and anything that follows it.
    fn resized(
        eng: &Engine<Self>,
        elements: Vec<El<Self>>,
        id: &ElementId,
        rect: Rect,
    ) -> Vec<El<Self>> {
        eng.base_resized(elements, id, rect)
    }

    /// The size an element takes when it hasn't been resized, measuring any text it's sized to
    /// with `measure`.
    fn natural_size(
        _element: &El<Self>,
        info: &'static KindInfo<Self::Kind>,
        _measure: &dyn MeasureText,
    ) -> Size {
        info.size()
    }

    /// The size an element grows to while it's laid out, past its stored or natural size,
    /// without changing either, as the diagram's `settings` ask: such as an entity showing its
    /// attributes, which shrinks back when they're hidden. Unset means none.
    fn minimum_size(
        _settings: &DiagramSettings,
        _element: &El<Self>,
        _info: &'static KindInfo<Self::Kind>,
        _measure: &dyn MeasureText,
    ) -> Option<Size> {
        None
    }

    /// The height of a container's header, above what it holds: its kind's, unless the type
    /// sizes it to the element, such as to fit a group's name in its own font size, or its
    /// description wrapped across its `width`, measured with `measure`.
    fn header_height(
        _element: &El<Self>,
        info: &'static KindInfo<Self::Kind>,
        _width: f64,
        _measure: &dyn MeasureText,
    ) -> f64 {
        info.header()
    }

    /// The height of a container's footer, below what it holds: its kind's, unless the type
    /// sizes it to the element, such as to fit a domain's name along its bottom.
    fn footer_height(
        _element: &El<Self>,
        info: &'static KindInfo<Self::Kind>,
        _width: f64,
        _measure: &dyn MeasureText,
    ) -> f64 {
        info.footer()
    }

    /// Why a container of `container`'s kind can't hold `child`, though the kind can hold its
    /// kind, such as a component holding another component that isn't a database or storage.
    /// `None` when it can.
    fn hold_problem(
        _container: &'static KindInfo<Self::Kind>,
        _child: Child<'_, Self>,
    ) -> Option<String> {
        None
    }

    /// The grid `child` snaps to when it's placed or moved: half a grid square, unless the type
    /// gives it another.
    fn move_step(_child: Child<'_, Self>) -> f64 {
        MOVE_STEP
    }

    /// The grid `element`'s width and height snap to when it's resized, by its handles, the
    /// arrow keys, or an agent: a whole grid square, unless the type gives it another, such as
    /// half a square for a high level conceptual group.
    fn resize_step(_element: &El<Self>) -> f64 {
        GRID
    }

    /// Whether an element holds others.
    fn holds_elements(_element: &El<Self>, info: &'static KindInfo<Self::Kind>) -> bool {
        !info.can_contain.is_empty()
    }

    /// The elements added when an element of `kind` is placed.
    fn created(
        eng: &mut Engine<Self>,
        kind: &'static KindInfo<Self::Kind>,
        placement: Placement,
    ) -> Created<Self> {
        eng.base_created(kind, placement)
    }

    /// The size a new element of `kind` takes.
    fn new_size_of(_eng: &Engine<Self>, kind: &'static KindInfo<Self::Kind>) -> Size {
        kind.size()
    }

    /// Where a new element of `kind` would best go when added from the palette.
    fn preferred_position(
        _eng: &Engine<Self>,
        _kind: &'static KindInfo<Self::Kind>,
    ) -> Option<Point> {
        None
    }

    /// Adds an element at a free spot, as a palette click does.
    fn add_at_free_position(eng: &mut Engine<Self>, kind: &'static KindInfo<Self::Kind>) {
        eng.base_add_at_free_position(kind);
    }

    fn resize_limits(eng: &Engine<Self>, element: &Laid<Self>) -> ResizeLimits {
        eng.base_resize_limits(element)
    }

    /// How tall an element counts as in the container holding it, when what's drawn of it ends
    /// above its area's bottom, such as a physical figure and its name: its container fits
    /// round that, and it's kept inside by that. `None` counts its whole area.
    fn fit_height(_element: &El<Self>, _rect: Rect, _measure: &dyn MeasureText) -> Option<f64> {
        None
    }

    /// Where a moved element lands under the type's own rules.
    fn constrain_move(
        _eng: &Engine<Self>,
        _element: &Laid<Self>,
        placement: Placement,
    ) -> Placement {
        placement
    }

    /// Moves an element (and anything it holds) and records its container. `with` is the
    /// element with property changes applied, when the properties panel moved it.
    fn commit_move(
        eng: &mut Engine<Self>,
        id: &ElementId,
        placement: Placement,
        with: Option<El<Self>>,
    ) {
        eng.base_commit_move(id, placement, with);
    }

    /// Where an element of `kind` dropped at `position` sits in `parent`.
    fn drop_position(
        eng: &Engine<Self>,
        kind: &'static KindInfo<Self::Kind>,
        position: Point,
        parent: &Laid<Self>,
    ) -> Point {
        eng.base_drop_position(kind, position, parent)
    }

    /// Removes an element.
    fn remove(eng: &mut Engine<Self>, id: &ElementId) {
        eng.base_remove(id);
    }

    /// Handles an arrow key on an element before the usual move. Returns whether it did.
    fn element_key(_eng: &mut Engine<Self>, _id: &ElementId, _dir: Dir, _shift: bool) -> bool {
        false
    }

    /// Such as "Customer Portal, in Sales, column 3, row 5".
    fn describe(eng: &Engine<Self>, element: &El<Self>) -> String {
        eng.base_describe(element)
    }

    /// Such as "Actor (bot)": the element's kind, and anything that sets it apart.
    fn kind_description(_eng: &Engine<Self>, element: &Laid<Self>) -> String {
        element.info.label.to_owned()
    }

    /// What else to read after an element's name, such as its arrows.
    fn extra_details(_eng: &Engine<Self>, _element: &Laid<Self>) -> Vec<String> {
        Vec::new()
    }

    /// Text read after an element's name.
    fn hidden_details(eng: &Engine<Self>, element: &Laid<Self>) -> String {
        eng.base_hidden_details(element)
    }

    /// Whether `source` can draw an arrow to `target`.
    fn can_connect(_eng: &Engine<Self>, source: &Laid<Self>, target: &Laid<Self>) -> bool {
        source.id() != target.id() && source.info.connects_to.contains(&target.el.kind)
    }

    /// Whether an arrow's ends can be moved onto other elements: a sequence diagram's notes,
    /// which sit over participants rather than join them, can't.
    fn reconnectable(_eng: &Engine<Self>, _connection: &Conn<Self>) -> bool {
        true
    }

    /// An arrow's properties once an end is moved onto another element, so it joins `source` to
    /// `target`: its corners, set by hand for its old ends, are dropped, keeping its line style.
    /// A type whose arrows keep another place on their line, such as how far one was slid, drops
    /// that too, and one whose arrows have fields only some ends allow drops those.
    fn reconnected_arrow(
        _eng: &Engine<Self>,
        arrow: &Self::Arrow,
        _source: &ElementId,
        _target: &ElementId,
    ) -> Self::Arrow {
        match Self::arrow_route(arrow) {
            Some(route) if route.is_shaped() => Self::with_arrow_route(
                arrow,
                ArrowRoute {
                    routing: route.routing,
                    ..ArrowRoute::default()
                },
            ),
            _ => arrow.clone(),
        }
    }

    /// A new arrow's properties.
    fn new_arrow(_eng: &Engine<Self>, _source: &ElementId, _target: &ElementId) -> Self::Arrow {
        Self::Arrow::default()
    }

    /// Such as "Message from User to Application", what an arrow is called when it's read out,
    /// moved, or removed. A type can name some differently, as a sequence diagram does its
    /// notes.
    fn connection_name(eng: &Engine<Self>, connection: &Conn<Self>) -> String {
        eng.arrow_name(&connection.source_id, &connection.target_id)
    }

    /// Said when an arrow is added.
    fn arrow_added(eng: &Engine<Self>, connection: &Conn<Self>) -> String {
        format!(
            "{} added.",
            eng.arrow_name(&connection.source_id, &connection.target_id)
        )
    }

    /// Where an arrow was moved to by hand, if its type supports that.
    fn manual_offset(_arrow: &Self::Arrow) -> Option<f64> {
        None
    }

    /// An arrow's line style and the corners set on it, for a type whose arrows can be
    /// elbowed or curved, and bent through corners; `None` for one whose can't.
    fn arrow_route(_arrow: &Self::Arrow) -> Option<ArrowRoute> {
        None
    }

    /// The arrow with its line style and corners set to `route`.
    fn with_arrow_route(arrow: &Self::Arrow, _route: ArrowRoute) -> Self::Arrow {
        arrow.clone()
    }

    /// The labels an arrow has that can be moved along its line, such as a C4 relationship's
    /// caption: none for a type whose can't.
    fn movable_labels(_arrow: &Self::Arrow) -> Vec<MovableLabel> {
        Vec::new()
    }

    /// How far along its line an arrow's label has been moved, from 0 at its start to 100 at
    /// its end; `None` where the type puts it.
    fn label_position(_arrow: &Self::Arrow, _part: LabelPart) -> Option<u8> {
        None
    }

    /// The arrow with its label moved to `position`, or put back where the type puts it.
    fn with_label_position(
        arrow: &Self::Arrow,
        _part: LabelPart,
        _position: Option<u8>,
    ) -> Self::Arrow {
        arrow.clone()
    }

    /// The area an arrow meets on an element: the element, or its figure.
    fn arrow_rect(_eng: &Engine<Self>, element: &Laid<Self>) -> Rect {
        element.rect
    }

    /// Where an arrow being drawn can be dropped to end on an element: the element, or more,
    /// such as a sequence diagram participant's lifeline too.
    fn connect_area(_eng: &Engine<Self>, element: &Laid<Self>) -> Rect {
        element.rect
    }

    /// Applies an edited element from the properties panel or an agent, with any side effects
    /// the type has, such as a component that becomes a figure letting go of what it held.
    fn apply_element(
        eng: &mut Engine<Self>,
        id: &ElementId,
        with: El<Self>,
        parent_id: Option<ElementId>,
    ) {
        eng.apply_changes(id, with, parent_id);
    }

    /// Checks an edited element, returning the message to show when it isn't valid.
    fn validate_element(element: &El<Self>) -> Result<(), String> {
        validate_label(&element.label)
    }

    /// Checks an edited arrow, returning the message to show when it isn't valid.
    fn validate_arrow(_arrow: &Self::Arrow) -> Result<(), String> {
        Ok(())
    }
}

/// `connections` without those `gone` picks, and without every arrow on one of those, and on
/// those, as an arrow can end on another (see `DiagramType::ARROWS_ON_ARROWS`).
fn without_arrows_on<A: Clone>(
    connections: &[Connection<A>],
    gone: impl Fn(&Connection<A>) -> bool,
) -> Vec<Connection<A>> {
    let mut removed: HashSet<&str> = connections
        .iter()
        .filter(|c| gone(c))
        .map(|c| c.id.0.as_str())
        .collect();
    loop {
        let more: Vec<&str> = connections
            .iter()
            .filter(|c| !removed.contains(c.id.0.as_str()))
            .filter(|c| {
                removed.contains(c.source_id.0.as_str()) || removed.contains(c.target_id.0.as_str())
            })
            .map(|c| c.id.0.as_str())
            .collect();
        if more.is_empty() {
            break;
        }
        removed.extend(more);
    }
    connections
        .iter()
        .filter(|c| !removed.contains(c.id.0.as_str()))
        .cloned()
        .collect()
}

/// The longest element name.
pub const LABEL_MAX: usize = 100;

/// Checks an element's name.
pub fn validate_label(label: &str) -> Result<(), String> {
    if label.trim().is_empty() {
        Err("Enter a name.".into())
    } else if label.chars().count() > LABEL_MAX {
        Err("Name must be 100 characters or fewer.".into())
    } else {
        Ok(())
    }
}

/// Checks that `text` is at most `max` characters, naming the field in the message.
pub fn validate_length(field: &str, text: &str, max: usize) -> Result<(), String> {
    if text.chars().count() > max {
        Err(format!("{field} must be {max} characters or fewer."))
    } else {
        Ok(())
    }
}

/// What a diagram is besides its elements and arrows that can change how they're drawn and
/// what they allow: its sub type, such as a C4 diagram's "dynamic", left out at its type's
/// first, and its type's own diagram-level fields, such as a C4 diagram's `compact` (see
/// [`DiagramTypeId::diagram_fields`](crate::model::DiagramTypeId::diagram_fields)).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DiagramSettings {
    pub subtype: Option<String>,
    pub fields: std::collections::BTreeMap<String, Value>,
}

impl DiagramSettings {
    /// Whether the diagram's sub type is `id`.
    pub fn is_subtype(&self, id: &str) -> bool {
        self.subtype.as_deref() == Some(id)
    }

    /// Whether its own field `key` is `true`, such as a C4 diagram's `compact`.
    pub fn flag(&self, key: &str) -> bool {
        self.fields.get(key).and_then(Value::as_bool) == Some(true)
    }
}

/// A diagram being edited: its elements and arrows, their layout, the selection, and what
/// the last change was.
pub struct Engine<T: DiagramType> {
    elements: Vec<El<T>>,
    connections: Vec<Conn<T>>,
    layout: Vec<Laid<T>>,
    colors: T::Colors,
    line_weight: LineWeight,
    /// The diagram's sub type, such as a C4 diagram's "dynamic", and its type's own
    /// diagram-level fields, such as a C4 diagram's `compact`, which can change how it's
    /// drawn and what it allows.
    settings: DiagramSettings,
    /// The selected elements' ids, in the order they were selected.
    pub selection: Vec<ElementId>,
    pub selected_connection: Option<ConnectionId>,
    /// What the last change did, for screen readers and the status line.
    pub announcement: String,
    measure: &'static dyn MeasureText,
    next_id: Box<dyn FnMut() -> String + Send>,
    changes: u64,
    /// The arrows routed as usual but not drawn (see [`Engine::drawing_arrows`]).
    undrawn: HashSet<ConnectionId>,
    /// Whether a moved element goes into the container it's dropped on, though it doesn't fit
    /// yet (see [`Engine::set_rehoming`]).
    rehoming: bool,
    /// Whether the editor shows the diagram small (see [`Engine::set_zoomed_out`]).
    zoomed_out: bool,
    /// The corners of an arrow being bent with the pointer (see [`Engine::set_bend_preview`]).
    bend_preview: Option<(ConnectionId, Vec<Point>)>,
    /// Where an end of an arrow is being dragged to along its element's border (see
    /// [`Engine::set_anchor_preview`]).
    anchor_preview: Option<(ConnectionId, ArrowEnd, ConnectionAnchor)>,
    /// Where a label being dragged along its arrow is (see [`Engine::set_label_preview`]).
    label_preview: Option<(ConnectionId, LabelPart, u8)>,
    /// How far the corners of arrows whose ends are being moved together go with them (see
    /// [`Engine::set_shift_preview`]).
    shift_preview: HashMap<ConnectionId, Point>,
}

/// A label of an arrow that can be moved along its line: which it is, what its position is
/// called, such as "Label position", what it's called in announcements, such as "tag", and where
/// the type puts it, as a position, or `None` for beside the start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MovableLabel {
    pub part: LabelPart,
    pub name: &'static str,
    pub noun: &'static str,
    pub default: Option<u8>,
}

impl<T: DiagramType> Engine<T> {
    /// An engine for existing content.
    pub fn new(elements: Vec<El<T>>, connections: Vec<Conn<T>>, colors: T::Colors) -> Self {
        let mut engine = Self {
            elements,
            connections,
            layout: Vec::new(),
            colors,
            line_weight: T::ID.default_line_weight(),
            settings: DiagramSettings::default(),
            selection: Vec::new(),
            selected_connection: None,
            announcement: String::new(),
            measure: font_metrics(),
            next_id: Box::new(|| uuid::Uuid::new_v4().to_string()),
            changes: 0,
            undrawn: HashSet::new(),
            rehoming: false,
            zoomed_out: false,
            bend_preview: None,
            anchor_preview: None,
            label_preview: None,
            shift_preview: HashMap::new(),
        };
        engine.relayout();
        engine
    }

    /// A copy of the engine for drawing only the elements `keep` accepts, where they're laid
    /// out now, and, with `arrows`, the arrows between two of them. It isn't for editing: its
    /// layout isn't arranged again, and it makes no ids.
    #[must_use]
    pub fn only(&self, keep: impl Fn(&ElementId) -> bool, arrows: bool) -> Self {
        Self {
            elements: self
                .elements
                .iter()
                .filter(|e| keep(&e.id))
                .cloned()
                .collect(),
            connections: if arrows {
                // Those between two it keeps, and those on one of those.
                let between: Vec<&Conn<T>> = self
                    .connections
                    .iter()
                    .filter(|c| keep(&c.source_id) && keep(&c.target_id))
                    .collect();
                let kept = |id: &ElementId| keep(id) || between.iter().any(|c| c.id.0 == id.0);
                self.connections
                    .iter()
                    .filter(|c| kept(&c.source_id) && kept(&c.target_id))
                    .cloned()
                    .collect()
            } else {
                Vec::new()
            },
            layout: self
                .layout
                .iter()
                .filter(|e| keep(&e.el.id))
                .cloned()
                .collect(),
            colors: self.colors.clone(),
            line_weight: self.line_weight,
            settings: self.settings.clone(),
            selection: Vec::new(),
            selected_connection: None,
            announcement: String::new(),
            measure: self.measure,
            next_id: Box::new(String::new),
            changes: self.changes,
            undrawn: HashSet::new(),
            rehoming: self.rehoming,
            zoomed_out: self.zoomed_out,
            bend_preview: self.bend_preview.clone(),
            anchor_preview: self.anchor_preview.clone(),
            label_preview: self.label_preview.clone(),
            shift_preview: self.shift_preview.clone(),
        }
    }

    /// The engine drawing only the arrows `draw` accepts, though every arrow is still routed,
    /// so those drawn go where they would with all of them: for drawing some arrows faint and
    /// the rest not, with none moving.
    #[must_use]
    pub fn drawing_arrows(mut self, draw: impl Fn(&Conn<T>) -> bool) -> Self {
        self.undrawn = self
            .connections
            .iter()
            .filter(|c| !draw(c))
            .map(|c| c.id.clone())
            .collect();
        self
    }

    /// Whether the arrow `id` is drawn: all are, unless [`Engine::drawing_arrows`] says not.
    pub fn draws_arrow(&self, id: &ConnectionId) -> bool {
        !self.undrawn.contains(id)
    }

    /// An engine for a new diagram, with what the type starts with.
    pub fn new_diagram(colors: T::Colors) -> Self {
        let mut engine = Self::new(Vec::new(), Vec::new(), colors);
        let starting = T::starting_elements(&mut engine);
        engine.elements = starting;
        engine.relayout();
        engine
    }

    /// Uses `next` for new ids, such as a counter in tests.
    pub fn with_ids(mut self, next: impl FnMut() -> String + Send + 'static) -> Self {
        self.next_id = Box::new(next);
        self
    }

    /// Uses `measure` for text widths, such as the estimate in tests.
    pub fn with_measure(mut self, measure: &'static dyn MeasureText) -> Self {
        self.measure = measure;
        self.relayout();
        self
    }

    pub fn new_id(&mut self) -> String {
        (self.next_id)()
    }

    pub fn measure(&self) -> &'static dyn MeasureText {
        self.measure
    }

    pub fn elements(&self) -> &[El<T>] {
        &self.elements
    }

    pub fn connections(&self) -> &[Conn<T>] {
        &self.connections
    }

    /// The elements laid out, in drawing order: containers before what they hold.
    pub fn layout(&self) -> &[Laid<T>] {
        &self.layout
    }

    pub fn colors(&self) -> &T::Colors {
        &self.colors
    }

    /// How many changes have been made, so callers can tell whether an action changed anything.
    pub fn changes(&self) -> u64 {
        self.changes
    }

    /// Replaces the content, such as when undoing or when it changed outside the editor. The
    /// selection keeps only what still exists.
    pub fn replace_content(&mut self, elements: Vec<El<T>>, connections: Vec<Conn<T>>) {
        self.elements = elements;
        self.connections = connections;
        self.relayout();
        let ids: HashSet<&ElementId> = self.elements.iter().map(|e| &e.id).collect();
        self.selection.retain(|id| ids.contains(id));
        if let Some(c) = &self.selected_connection
            && !self.connections.iter().any(|x| &x.id == c)
        {
            self.selected_connection = None;
        }
        self.changes += 1;
    }

    pub fn set_colors(&mut self, colors: T::Colors) {
        self.colors = colors;
        self.relayout();
        self.changes += 1;
    }

    /// How thick elements' lines are drawn.
    pub fn line_weight(&self) -> LineWeight {
        self.line_weight
    }

    /// Whether a moved element goes into the innermost container under its centre, as on a
    /// C4 model's deployment view, where what's moved onto a node is deployed there: the node
    /// then grows to hold it. Dragged outwards, it stays in its own container until it's clear
    /// of it. Otherwise an element goes into a container only once it fits in it.
    pub fn set_rehoming(&mut self, rehoming: bool) {
        self.rehoming = rehoming;
    }

    /// Says whether the editor shows the diagram small, zoomed out to 50% or less, where a
    /// type may draw it simpler, as C4 draws it compact. Only the editor sets it, so exports
    /// draw the diagram as it's saved. It isn't a change to the diagram.
    pub fn set_zoomed_out(&mut self, zoomed_out: bool) {
        self.zoomed_out = zoomed_out;
    }

    /// Whether the editor shows the diagram small (see [`Engine::set_zoomed_out`]).
    pub fn zoomed_out(&self) -> bool {
        self.zoomed_out
    }

    /// Draws an arrow through these corners in place of its own while they're dragged with the
    /// pointer, or as it is again with `None`. Only the editor sets it; it isn't a change.
    pub fn set_bend_preview(&mut self, preview: Option<(ConnectionId, Vec<Point>)>) {
        self.bend_preview = preview;
    }

    /// Draws an end of an arrow at this place on its element's border while it's dragged there,
    /// or where it is again with `None`. Only the editor sets it; it isn't a change.
    pub fn set_anchor_preview(
        &mut self,
        preview: Option<(ConnectionId, ArrowEnd, ConnectionAnchor)>,
    ) {
        self.anchor_preview = preview;
    }

    /// Moves the corners of arrows by these amounts while they're drawn, as the editor does for
    /// arrows whose ends are being dragged together, or none with an empty map. Only the editor
    /// sets it; it isn't a change.
    pub fn set_shift_preview(&mut self, shifts: HashMap<ConnectionId, Point>) {
        self.shift_preview = shifts;
    }

    /// An arrow's line style and corners as drawn: the corners being dragged, while they are,
    /// or moved with its ends while those are. Straight with none for a type whose arrows can't
    /// have them.
    pub fn route_of(&self, connection: &Conn<T>) -> ArrowRoute {
        let mut route = T::arrow_route(&connection.props).unwrap_or_default();
        if let Some((id, vertices)) = &self.bend_preview
            && *id == connection.id
        {
            route.vertices.clone_from(vertices);
        } else if let Some(by) = self.shift_preview.get(&connection.id) {
            for v in &mut route.vertices {
                *v = Point::new(v.x + by.x, v.y + by.y);
            }
        }
        if let Some((id, end, anchor)) = &self.anchor_preview
            && *id == connection.id
        {
            route = route.with_anchor(end.line_end(), *anchor);
        }
        route
    }

    /// The arrows whose two ends are drawn moved by the same amount in `after` as in `before`,
    /// such as when they're moved together or their container is, each with that amount: their
    /// corners go with them. An arrow ending on another arrow counts as moved when that one is.
    pub fn moved_arrow_shifts(
        &self,
        before: &[Laid<T>],
        after: &[Laid<T>],
    ) -> HashMap<ConnectionId, Point> {
        let was: HashMap<&str, Point> = before
            .iter()
            .map(|e| (e.id().0.as_str(), e.rect.position()))
            .collect();
        let mut moved: HashMap<&str, Point> = after
            .iter()
            .filter_map(|e| {
                let from = was.get(e.id().0.as_str())?;
                let by = Point::new(e.rect.x - from.x, e.rect.y - from.y);
                (by.x.abs() > 0.001 || by.y.abs() > 0.001).then_some((e.id().0.as_str(), by))
            })
            .collect();
        let mut shifts = HashMap::new();
        if moved.is_empty() {
            return shifts;
        }
        // Again while one is found, for arrows on arrows found in an earlier pass.
        loop {
            let found: Vec<(&Conn<T>, Point)> = self
                .connections
                .iter()
                .filter(|c| !shifts.contains_key(&c.id))
                .filter_map(|c| {
                    let a = moved.get(c.source_id.0.as_str())?;
                    let b = moved.get(c.target_id.0.as_str())?;
                    ((a.x - b.x).abs() < 0.001 && (a.y - b.y).abs() < 0.001).then_some((c, *a))
                })
                .collect();
            if found.is_empty() {
                return shifts;
            }
            for (c, by) in found {
                moved.insert(c.id.0.as_str(), by);
                shifts.insert(c.id.clone(), by);
            }
        }
    }

    /// Shows a label of an arrow being dragged along it where it is, until it's dropped, without
    /// changing the arrow; `None` when it's dropped.
    pub fn set_label_preview(&mut self, preview: Option<(ConnectionId, LabelPart, u8)>) {
        self.label_preview = preview;
    }

    /// How far along its line an arrow's label is drawn: where it's being dragged, while it is.
    pub fn label_position_of(&self, connection: &Conn<T>, part: LabelPart) -> Option<u8> {
        match &self.label_preview {
            Some((id, dragged, at)) if *id == connection.id && *dragged == part => Some(*at),
            _ => T::label_position(&connection.props, part),
        }
    }

    /// Moves an arrow's label to `position` along its line, from 0 to 100, or puts it back where
    /// the type puts it: a position the same as that is left out.
    pub fn set_label_position(&mut self, id: &ConnectionId, part: LabelPart, position: Option<u8>) {
        let Some(connection) = self.connection(id) else {
            return;
        };
        let Some(label) = T::movable_labels(&connection.props)
            .into_iter()
            .find(|l| l.part == part)
        else {
            return;
        };
        let position = position
            .map(|p| p.min(100))
            .filter(|p| Some(*p) != label.default);
        if T::label_position(&connection.props, part) == position {
            return;
        }
        let props = T::with_label_position(&connection.props, part, position);
        let name = self.connection_name(connection);
        self.set_connection_props(id, props);
        self.announcement = match position {
            Some(p) => format!("{name}: {} moved to {p}%.", label.noun),
            None if label.default.is_some() => {
                format!("{name}: {} put back on the middle.", label.noun)
            }
            None => format!("{name}: {} put back beside the start.", label.noun),
        };
    }

    /// Sets an arrow's line style and corners, saying `what` happened, such as "corner added".
    pub fn set_arrow_route(&mut self, id: &ConnectionId, route: ArrowRoute, what: &str) {
        let Some(connection) = self.connection(id) else {
            return;
        };
        if T::arrow_route(&connection.props).as_ref() == Some(&route) {
            return;
        }
        let props = T::with_arrow_route(&connection.props, route);
        let name = self.connection_name(connection);
        self.set_connection_props(id, props);
        self.announcement = format!("{name} {what}.");
    }

    /// Sets an arrow's line style and corners, keeping where its ends were moved to on their
    /// borders, saying `what` happened.
    pub fn set_arrow_corners(
        &mut self,
        id: &ConnectionId,
        routing: Routing,
        vertices: Vec<Point>,
        what: &str,
    ) {
        let Some(route) = self.connection(id).and_then(|c| T::arrow_route(&c.props)) else {
            return;
        };
        self.set_arrow_route(
            id,
            ArrowRoute {
                routing,
                vertices,
                ..route
            },
            what,
        );
    }

    /// Pins `end` of an arrow at `anchor` on its element's border, as dragging it there does.
    pub fn set_arrow_anchor(&mut self, id: &ConnectionId, end: ArrowEnd, anchor: ConnectionAnchor) {
        let Some(connection) = self.connection(id) else {
            return;
        };
        let Some(route) = T::arrow_route(&connection.props) else {
            return;
        };
        if route.anchor(end.line_end()) == Some(anchor) {
            return;
        }
        let name = self.connection_name(connection);
        let element = self.end_label(end.of(connection));
        let props =
            T::with_arrow_route(&connection.props, route.with_anchor(end.line_end(), anchor));
        self.set_connection_props(id, props);
        self.selected_connection = Some(id.clone());
        let which = match end {
            ArrowEnd::Source => "start",
            ArrowEnd::Target => "end",
        };
        self.announcement = format!(
            "{name} {which} moved to the {} edge of {element}.",
            anchor.side.key()
        );
    }

    /// Rehoming, the container an element at `rect`, now in `own`, goes into, of `containers`:
    /// the innermost under its centre, unless that's outwards, to what's round its own or to
    /// none, while it still overlaps its own.
    fn rehomed_parent(
        &self,
        own: Option<&ElementId>,
        rect: &Rect,
        containers: &[&Laid<T>],
    ) -> Option<ElementId> {
        let depth = |id: &ElementId| {
            let mut count = 0;
            let mut at = self.element(id).and_then(|e| e.parent_id.as_ref());
            while let Some(parent) = at {
                count += 1;
                if count > self.elements.len() {
                    break;
                }
                at = self.element(parent).and_then(|e| e.parent_id.as_ref());
            }
            count
        };
        let center = rect.center();
        let dropped = containers
            .iter()
            .filter(|c| c.rect.contains_point(center))
            .max_by_key(|c| depth(c.id()))
            .map(|c| c.id().clone());
        if dropped.as_ref() == own {
            return dropped;
        }
        let Some(own) = own else {
            return dropped;
        };
        // What's round its own container, which it would be moving out to.
        let mut round = Vec::new();
        let mut at = Some(own.clone());
        while let Some(id) = at {
            if round.contains(&id) {
                break;
            }
            at = self.element(&id).and_then(|e| e.parent_id.clone());
            round.push(id);
        }
        let outwards = dropped.as_ref().is_none_or(|d| round.contains(d));
        let overlaps_own = self
            .layout
            .iter()
            .find(|e| e.id() == own)
            .is_some_and(|e| e.rect.overlaps(rect));
        if outwards && overlaps_own {
            Some(own.clone())
        } else {
            dropped
        }
    }

    pub fn set_line_weight(&mut self, weight: LineWeight) {
        if weight != self.line_weight {
            self.line_weight = weight;
            self.changes += 1;
        }
    }

    /// The diagram's sub type, when it isn't its type's first, and its type's own fields.
    pub fn settings(&self) -> &DiagramSettings {
        &self.settings
    }

    /// Sets the diagram's sub type and own fields, such as when they're changed in Settings.
    pub fn set_settings(&mut self, settings: DiagramSettings) {
        if settings != self.settings {
            self.settings = settings;
            // What's shown can change sizes, such as entities' attributes.
            self.relayout();
            self.changes += 1;
        }
    }

    /// The drawing area while editing: what's drawn with room round it, growing and
    /// shrinking with it in every direction (see `canvas_bounds`).
    pub fn canvas(&self) -> Rect {
        canvas_bounds(self.layout.iter().map(|l| l.rect))
    }

    fn relayout(&mut self) {
        let arranged = T::arrange(self, self.elements.clone());
        self.layout = self.lay_out(&arranged);
    }

    /// Stores a new element list, arranged by the type's rules.
    /// An arrow's corners, set by hand, move with its ends when both move by the same amount.
    pub fn set_elements(&mut self, elements: Vec<El<T>>) {
        let before = self.layout.clone();
        self.elements = T::arrange(self, elements);
        self.relayout();
        self.keep_children_below_headers();
        self.shift_corners(&before);
        self.changes += 1;
    }

    /// Moves the corners of each arrow whose ends both moved by the same amount since `before`.
    fn shift_corners(&mut self, before: &[Laid<T>]) {
        let shifts = self.moved_arrow_shifts(before, &self.layout);
        if shifts.is_empty() {
            return;
        }
        for c in &mut self.connections {
            let Some(by) = shifts.get(&c.id) else {
                continue;
            };
            let Some(mut route) = T::arrow_route(&c.props) else {
                continue;
            };
            if route.vertices.is_empty() {
                continue;
            }
            for v in &mut route.vertices {
                *v = Point::new((v.x + by.x).round(), (v.y + by.y).round());
            }
            c.props = T::with_arrow_route(&c.props, route);
        }
    }

    /// Moves what a container holds down, with everything inside it, when its header has grown
    /// over it, such as for a longer description or a larger name, so its children start
    /// below the header again. The container grows to hold them.
    fn keep_children_below_headers(&mut self) {
        // Each pass fixes one container; a nested one can need another pass after its parent.
        for _ in 0..=self.layout.len() {
            let mut highest: HashMap<&ElementId, f64> = HashMap::new();
            for e in &self.layout {
                if let Some(parent) = &e.el.parent_id {
                    let y = highest.entry(parent).or_insert(f64::INFINITY);
                    *y = y.min(e.rect.y);
                }
            }
            let overlapped = self.layout.iter().find_map(|c| {
                let top = c.rect.y + c.header;
                let highest = *highest.get(c.id())?;
                (c.is_container && c.child_count > 0 && highest < top - 0.01)
                    .then(|| (c.id().clone(), top - highest))
            });
            let Some((id, down)) = overlapped else {
                return;
            };
            let moved = descendant_ids(&self.elements, &id);
            let elements: Vec<El<T>> = self
                .elements
                .iter()
                .cloned()
                .map(|mut e| {
                    if moved.contains(&e.id) {
                        e.y += down;
                    }
                    e
                })
                .collect();
            self.elements = T::arrange(self, elements);
            self.relayout();
        }
    }

    pub fn set_connections(&mut self, connections: Vec<Conn<T>>) {
        self.connections = connections;
        if T::ARROWS_ARRANGE {
            self.elements = T::arrange(self, self.elements.clone());
            self.relayout();
        }
        self.changes += 1;
    }

    /// Changes one element.
    pub fn replace(&mut self, id: &ElementId, change: impl FnOnce(El<T>) -> El<T>) {
        let mut change = Some(change);
        let elements = self
            .elements
            .iter()
            .cloned()
            .map(|e| {
                if e.id == *id {
                    (change.take().expect("ids are unique"))(e)
                } else {
                    e
                }
            })
            .collect();
        self.set_elements(elements);
    }

    pub fn element(&self, id: &ElementId) -> Option<&El<T>> {
        self.elements.iter().find(|e| e.id == *id)
    }

    /// Arranges every element again, as Auto Arrange does: in ranks down or across the
    /// canvas, whichever is tidier, or as the diagram's own layout says, each a rank after
    /// what has arrows to it, so arrows run one way and cross as little as they can, with
    /// containers sized to fit what they hold. Elements keep their sizes. It leaves a diagram
    /// alone, saying why in the announcement, where that would make it untidier or it's
    /// already laid out, and returns whether it moved anything.
    pub fn lay_out_again(&mut self) -> bool {
        use crate::auto_layout::{
            DIRECTIONS, LayoutEdge, LayoutNode, LayoutOptions, NODE_SEPARATION, ORIGIN,
            RANK_SEPARATION, tidiest_layout, untidiness_of,
        };
        if self.layout.is_empty() {
            return false;
        }
        let (first, rest): (Vec<&Laid<T>>, Vec<&Laid<T>>) =
            self.layout.iter().partition(|l| T::laid_out_first(&l.el));
        let nodes: Vec<LayoutNode> = first
            .into_iter()
            .chain(rest)
            .map(|l| {
                // A container holding something is sized to fit it.
                let fits = l.is_container && l.child_count > 0;
                LayoutNode {
                    id: l.id().0.clone(),
                    width: if fits { 0.0 } else { l.rect.width },
                    height: if fits { 0.0 } else { l.rect.height },
                    parent_id: l.el.parent_id.as_ref().map(|p| p.0.clone()),
                    header: l.header,
                    padding: l.padding,
                    footer: l.footer,
                }
            })
            .collect();
        let edges: Vec<LayoutEdge> = self
            .connections
            .iter()
            .map(|c| LayoutEdge {
                source_id: c.source_id.0.clone(),
                target_id: c.target_id.0.clone(),
            })
            .collect();
        let own = T::own_layout(&self.settings);
        let spacing = LayoutOptions {
            direction: DIRECTIONS[0],
            rank_separation: own
                .and_then(|o| o.1)
                .map_or(RANK_SEPARATION, |g| g.max(RANK_SEPARATION)),
            node_separation: own
                .and_then(|o| o.2)
                .map_or(NODE_SEPARATION, |g| g.max(NODE_SEPARATION)),
            origin: ORIGIN,
        };
        let directions = own.map_or(DIRECTIONS.to_vec(), |o| vec![o.0]);
        let (placed, untidiness) = tidiest_layout(&nodes, &edges, spacing, &directions);
        let now: HashMap<String, Rect> = self
            .layout
            .iter()
            .map(|l| (l.id().0.clone(), l.rect))
            .collect();
        let containers: HashSet<&str> = self
            .layout
            .iter()
            .filter(|l| l.is_container && l.child_count > 0)
            .map(|l| l.id().0.as_str())
            .collect();
        // Only containers take the sizes placed; the rest keep theirs, which the layout may
        // round to the grid, so only their places count.
        if placed.iter().all(|(id, rect)| {
            now.get(id).is_none_or(|at| {
                at.x == rect.x
                    && at.y == rect.y
                    && (!containers.contains(id.as_str())
                        || (at.width == rect.width && at.height == rect.height))
            })
        }) {
            self.announcement = "The diagram is already laid out.".into();
            return false;
        }
        if untidiness > untidiness_of(&nodes, &edges, &now) {
            self.announcement =
                "Laying the diagram out again would make it untidier, so it’s left as it is."
                    .into();
            return false;
        }
        let elements: Vec<El<T>> = self
            .elements
            .iter()
            .map(|e| {
                let mut e = e.clone();
                if let Some(rect) = placed.get(&e.id.0) {
                    e.x = rect.x;
                    e.y = rect.y;
                    if containers.contains(e.id.0.as_str()) {
                        e.width = Some(rect.width);
                        e.height = Some(rect.height);
                    }
                }
                e
            })
            .collect();
        self.set_elements(elements);
        self.announcement = "Diagram laid out again.".into();
        true
    }

    pub fn laid(&self, id: &ElementId) -> Option<&Laid<T>> {
        self.layout.iter().find(|e| e.el.id == *id)
    }

    pub fn connection(&self, id: &ConnectionId) -> Option<&Conn<T>> {
        self.connections.iter().find(|c| c.id == *id)
    }

    pub fn kind_of(&self, element: &El<T>) -> &'static KindInfo<T::Kind> {
        T::info(element.kind)
    }

    pub fn label_of(&self, id: &ElementId) -> Option<&str> {
        self.element(id).map(|e| e.label.as_str())
    }
}

mod adding;
mod arrows;
mod layout;
mod moving;
mod removing;
mod selection;

#[cfg(test)]
mod tests;
