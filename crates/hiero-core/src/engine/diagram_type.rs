//! The `DiagramType` trait and its supporting layout/editing types.

use super::{
    ArrowRoute, ColorScheme, Conn, Connection, ConnectionId, ContainerRect, Debug, DescriptionRule,
    DeserializeOwned, DiagramSettings, DiagramTypeId, El, Element, ElementId, Engine, Field, GRID,
    Hash, HashSet, KindInfo, LabelPart, MOVE_STEP, Map, MeasureText, MovableLabel, Point, Rect,
    Serialize, Size, Value, validate_label,
};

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
pub(super) fn list_of(labels: &[String]) -> String {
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

    /// Whether dragging from an element, or an arrow's end, and letting go on the arrow's own
    /// element draws an arrow to itself, for a type with `SELF_ARROWS`. A table relates to
    /// itself from its properties only, so letting go of a short drag inside it does nothing.
    const SELF_ARROWS_BY_DRAG: bool = true;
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

    /// Why `container` takes nothing, though its kind holds others, such as a zone that's only an
    /// overlay over what's under it. `None` when it does.
    fn takes_nothing(_container: &El<Self>) -> Option<&'static str> {
        None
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

    /// Why an arrow can't go from `source` to `target` beside `others`, each an arrow's ends,
    /// though `can_connect` allows it: such as a state diagram's fork, which only one
    /// transition leads to. Files and agents are told it in these words. None when it can.
    fn arrow_problem(
        _source: (&str, Self::Kind),
        _target: (&str, Self::Kind),
        _others: &mut dyn Iterator<Item = (&str, &str)>,
    ) -> Option<&'static str> {
        None
    }

    /// What `target` is called in the list of elements `source` can draw an arrow to: its
    /// label, with its kind when `source` can draw arrows to more than one.
    fn arrow_target_label(source: &Laid<Self>, target: &Laid<Self>) -> String {
        if source.id() == target.id() {
            format!("{} (itself)", target.el.label)
        } else if source.info.connects_to.len() > 1 {
            format!("{} ({})", target.el.label, target.info.label)
        } else {
            target.el.label.clone()
        }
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

    /// What agents can put in an element's and an arrow's `props`, co-located with the type's
    /// model so struct fields and agent docs stay together.
    const PROPS_DOC: &'static str = "";

    /// `PROPS_DOC` with its marks filled in from the tables that check the fields.
    fn props_doc() -> String {
        crate::props_doc::fill(Self::PROPS_DOC, |owner| match owner {
            "arrow" => Self::ARROW_FIELDS,
            "extra" => Self::EXTRA_FIELDS,
            _ => Self::kinds()
                .into_iter()
                .find(|k| serde_json::to_value(k.kind).is_ok_and(|name| name == owner))
                .map_or(&[][..], |k| Self::file_fields(k.kind)),
        })
    }

    /// Any fields only some elements of a kind have, checked by `more_file_fields`.
    const EXTRA_FIELDS: &'static [Field] = &[];

    /// Every element and arrow property key declared by this type's `file_check` tables, in
    /// order, deduplicated. Used to verify `PROPS_DOC` coverage without parsing source text.
    fn declared_prop_keys() -> Vec<&'static str> {
        let mut keys: Vec<&'static str> = Vec::new();
        let mut push = |k: &'static str| {
            if !keys.contains(&k) {
                keys.push(k);
            }
        };
        for kind in Self::kinds() {
            for f in Self::file_fields(kind.kind) {
                push(f.key);
            }
        }
        for &k in Self::ELEMENT_CHECKED_KEYS {
            push(k);
        }
        for f in Self::ARROW_FIELDS {
            push(f.key);
        }
        for &k in Self::ARROW_CHECKED_KEYS {
            push(k);
        }
        if Self::HAS_ARROW_ROUTING {
            for f in crate::field_rules::ARROW_ROUTING_FIELDS {
                push(f.key);
            }
        }
        for f in Self::EXTRA_FIELDS {
            push(f.key);
        }
        keys
    }

    /// Whether arrows of this type can be shaped with `routing`, `vertices`, `sourceAnchor`,
    /// and `targetAnchor` (checked automatically in `file_check`).
    const HAS_ARROW_ROUTING: bool = false;

    /// Whether elements of this type can carry perspectives (badges shown while viewing).
    const HAS_PERSPECTIVES: bool = false;

    /// The perspectives on an element, for types with `HAS_PERSPECTIVES = true`.
    fn element_perspectives(_props: &Self::Props) -> &[crate::perspectives::Perspective] {
        &[]
    }

    /// Whether an element of `kind` is faded when a perspective is active and it has no value
    /// for that perspective. Container/boundary kinds return `false`.
    fn fades_without_perspective(_kind: Self::Kind) -> bool {
        true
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
