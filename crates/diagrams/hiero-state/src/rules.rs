//! The state diagram's rules: which transitions there can be, how a bar turns, and how
//! elements and transitions are stored, checked, and read out.

use hiero_core::arrow_path::Routing;
use hiero_core::engine::{
    DiagramType, El, Engine, Laid, MovableLabel, validate_label, validate_length,
};
use hiero_core::file_check::{DescriptionRule, Field, FieldRule, LABEL_POSITION_FIELD};
use hiero_core::geometry::{MOVE_STEP, Rect, Size};
use hiero_core::model::{DiagramTypeId, ElementId, KindInfo, NoColors};
use hiero_core::name_align::NameAlign;
use hiero_core::name_size::validate_font_size;
use hiero_core::text::MeasureText;

use crate::model::{
    DESCRIPTION_MAX, FONT_SIZE, LABEL_MAX, Orientation, PALETTE, State, StateArrow, StateKind,
    StateProps,
};

const FONT_SIZE_FIELD: Field = Field::new("fontSize", FieldRule::FontSize { default: FONT_SIZE });

const STATE_FIELDS: &[Field] = &[
    Field::new(
        "color",
        FieldRule::OneOf {
            values: &["green", "red", "yellow", "grey"],
            default: Some("blue"),
        },
    ),
    FONT_SIZE_FIELD,
];

const GROUP_FIELDS: &[Field] = &[
    Field::new(
        "color",
        FieldRule::OneOf {
            values: &["blue", "green", "red", "yellow"],
            default: Some("grey"),
        },
    ),
    FONT_SIZE_FIELD,
    Field::new(
        "namePosition",
        FieldRule::OneOf {
            values: &["bottom"],
            default: Some("top"),
        },
    )
    .noted("where its name sits"),
    Field::new(
        "nameAlign",
        FieldRule::OneOf {
            values: &["center", "right"],
            default: Some("left"),
        },
    )
    .noted("how its name is aligned across it"),
];

const BAR_FIELDS: &[Field] = &[Field::new(
    "orientation",
    FieldRule::OneOf {
        values: &["vertical"],
        default: Some("horizontal"),
    },
)
.noted("which way the bar runs")];

/// A transition's own fields: what a file can have in them, and what agents are told.
const ARROW_FIELDS: &[Field] = &[
    Field::new(
        "label",
        FieldRule::Text {
            name: "Action",
            max: LABEL_MAX,
        },
    )
    .noted("the action that causes it, shown along the line"),
    LABEL_POSITION_FIELD,
];

/// The properties as stored: only those its kind has, and each left out at its default.
pub fn kept(kind: StateKind, props: StateProps) -> StateProps {
    let group = kind == StateKind::Group;
    StateProps {
        color: props
            .color
            .filter(|c| kind.default_color().is_some_and(|d| d != *c)),
        font_size: props
            .font_size
            .filter(|s| kind.shows_name() && *s != FONT_SIZE),
        name_position: props.name_position.filter(|_| group),
        name_align: props.name_align.filter(|_| group),
        orientation: props.orientation.filter(|_| kind.is_bar()),
    }
}

/// A transition as stored: its action trimmed, and left out when blank.
pub fn normalized_arrow(arrow: StateArrow) -> StateArrow {
    StateArrow {
        label: arrow
            .label
            .map(|t| t.trim().to_owned())
            .filter(|t| !t.is_empty()),
        ..arrow
    }
}

/// A bar's area turned the other way round its middle, in steps as elements move, and still on
/// the canvas.
fn turned(rect: Rect) -> Rect {
    let middle = rect.center();
    let (width, height) = (rect.height, rect.width);
    let stepped = |at: f64| ((at / MOVE_STEP).round() * MOVE_STEP).max(0.0);
    Rect::new(
        stepped(middle.x - width / 2.0),
        stepped(middle.y - height / 2.0),
        width,
        height,
    )
}

/// What changed in the look of an element now called `label`, to announce, such as "Paid set
/// to green."
fn look_change(kind: StateKind, label: &str, old: &StateProps, new: &StateProps) -> Option<String> {
    if new.color != old.color {
        let color = new.color_of(kind)?.label().to_lowercase();
        Some(format!("{label} set to {color}."))
    } else if new.font_size != old.font_size {
        Some(format!("{label} font size set to {} px.", new.font_size()))
    } else if new.name_align != old.name_align {
        let align = NameAlign::label(new.name_align).to_lowercase();
        Some(format!("{label} label aligned {align}."))
    } else if new.name_position != old.name_position {
        let place = new.name_position.map_or("top", |_| "bottom");
        Some(format!("{label} label moved to {place}."))
    } else if new.orientation != old.orientation {
        let way = Orientation::label(new.orientation).to_lowercase();
        Some(format!("{label} is now {way}."))
    } else {
        None
    }
}

/// Applies an edited element with its properties as stored, turning a bar whose orientation
/// changed, and says what changed in its look.
fn apply_element(
    eng: &mut Engine<State>,
    id: &ElementId,
    mut with: El<State>,
    parent_id: Option<ElementId>,
) {
    let Some(before) = eng.laid(id) else {
        return;
    };
    let kind = before.el.kind;
    with.props = kept(kind, with.props);
    let said = look_change(kind, &with.label, &before.el.props, &with.props);
    if with.props.orientation != before.el.props.orientation {
        let rect = turned(before.rect);
        (with.x, with.y) = (rect.x, rect.y);
        (with.width, with.height) = (Some(rect.width), Some(rect.height));
    }
    eng.apply_changes(id, with, parent_id);
    if let Some(said) = said {
        eng.announcement = said;
    }
}

/// Such as "State (green)" or "Fork (vertical)": the kind, and how it differs from the usual.
fn kind_description(element: &Laid<State>) -> String {
    let props = &element.el.props;
    let details: Vec<String> = [
        props.color.map(|c| c.label().to_lowercase()),
        props
            .orientation
            .map(|o| Orientation::label(Some(o)).to_lowercase()),
        props.font_size.map(|s| format!("{s} px")),
    ]
    .into_iter()
    .flatten()
    .collect();
    if details.is_empty() {
        element.info.label.to_owned()
    } else {
        format!("{} ({})", element.info.label, details.join(", "))
    }
}

/// Such as "transition to Paid: Pay", for screen readers.
fn extra_details(eng: &Engine<State>, element: &Laid<State>) -> Vec<String> {
    eng.arrows_of(element.id())
        .into_iter()
        .map(|(c, outgoing, other)| {
            let way = if outgoing { "to" } else { "from" };
            let other = if c.source_id == c.target_id {
                "itself"
            } else {
                &other
            };
            format!("transition {way} {other}{}", saying(&c.props))
        })
        .collect()
}

/// Such as "To Paid: Pay", in a list of an element's transitions.
pub fn arrow_title(arrow: &StateArrow, outgoing: bool, other: &str) -> String {
    let way = if outgoing { "To" } else { "From" };
    format!("{way} {other}{}", saying(arrow))
}

/// A transition's action, after what it leads to, such as ": Pay".
fn saying(arrow: &StateArrow) -> String {
    arrow
        .label
        .as_ref()
        .map_or_else(String::new, |label| format!(": {label}"))
}

impl DiagramType for State {
    const PROPS_DOC: &'static str = crate::model::PROPS_DOC;
    const ID: DiagramTypeId = DiagramTypeId::State;
    type Kind = StateKind;
    type Props = StateProps;
    type Arrow = StateArrow;
    type Colors = NoColors;

    const ARROW_FIELDS: &'static [Field] = ARROW_FIELDS;
    const DESCRIPTION: DescriptionRule = DescriptionRule {
        max: DESCRIPTION_MAX,
        max_lines: None,
    };
    /// Such as to pay by card or by bank.
    const REPEATED_ARROWS: bool = true;
    const SELF_ARROWS: bool = true;
    const SELF_ARROWS_BY_DRAG: bool = false;

    hiero_core::arrow_route_methods!(StateArrow);

    hiero_core::arrow_label_position_methods!(StateArrow);

    fn palette() -> &'static [KindInfo<StateKind>] {
        &PALETTE
    }

    fn file_fields(kind: StateKind) -> &'static [Field] {
        match kind {
            StateKind::State => STATE_FIELDS,
            StateKind::Group => GROUP_FIELDS,
            StateKind::Fork | StateKind::Join => BAR_FIELDS,
            StateKind::Start | StateKind::End => &[],
        }
    }

    /// An upright bar is as tall as one across is wide.
    fn natural_size(
        element: &El<Self>,
        info: &'static KindInfo<StateKind>,
        _measure: &dyn MeasureText,
    ) -> Size {
        let size = info.size();
        if element.props.orientation.is_some() {
            Size::new(size.height, size.width)
        } else {
            size
        }
    }

    /// Its kinds; which transitions are already there is in `arrow_problem`.
    fn can_connect(_eng: &Engine<Self>, source: &Laid<Self>, target: &Laid<Self>) -> bool {
        source.info.connects_to.contains(&target.el.kind)
    }

    fn arrow_problem(
        source: (&str, StateKind),
        target: (&str, StateKind),
        others: &mut dyn Iterator<Item = (&str, &str)>,
    ) -> Option<&'static str> {
        if source.0 == target.0 && source.1 != StateKind::State {
            return Some("A transition can’t point to the element it starts from.");
        }
        let forks = target.1 == StateKind::Fork;
        let joins = source.1 == StateKind::Join;
        for (from, to) in others {
            if forks && to == target.0 {
                return Some("A Fork can only have one incoming transition.");
            }
            if joins && from == source.0 {
                return Some("A Join can only have one outgoing transition.");
            }
        }
        None
    }

    fn arrow_target_label(source: &Laid<Self>, target: &Laid<Self>) -> String {
        if source.id() == target.id() {
            format!("{} (itself)", target.el.label)
        } else {
            target.el.label.clone()
        }
    }

    /// One from a state to itself is elbowed, as it's drawn.
    fn new_arrow(_eng: &Engine<Self>, source: &ElementId, target: &ElementId) -> StateArrow {
        StateArrow {
            routing: if source == target {
                Routing::Elbow
            } else {
                Routing::Straight
            },
            ..StateArrow::default()
        }
    }

    fn normalized_arrow(arrow: StateArrow) -> StateArrow {
        normalized_arrow(arrow)
    }

    fn movable_labels(arrow: &StateArrow) -> Vec<MovableLabel> {
        MovableLabel::caption(arrow.label.is_some())
    }

    /// Transitions meet a bar, which is thinner than its area.
    fn arrow_rect(_eng: &Engine<Self>, element: &Laid<Self>) -> Rect {
        element
            .el
            .props
            .shape_of(element.el.kind)
            .map_or(element.rect, |shape| shape.drawn_rect(element.rect))
    }

    fn kind_description(_eng: &Engine<Self>, element: &Laid<Self>) -> String {
        kind_description(element)
    }

    fn extra_details(eng: &Engine<Self>, element: &Laid<Self>) -> Vec<String> {
        extra_details(eng, element)
    }

    fn apply_element(
        eng: &mut Engine<Self>,
        id: &ElementId,
        with: El<Self>,
        parent_id: Option<ElementId>,
    ) {
        apply_element(eng, id, with, parent_id);
    }

    fn validate_element(element: &El<Self>) -> Result<(), String> {
        validate_label(&element.label)?;
        validate_length(
            "Description",
            element.description.as_deref().unwrap_or_default(),
            DESCRIPTION_MAX,
        )?;
        validate_font_size(element.props.font_size())
    }

    fn validate_arrow(arrow: &StateArrow) -> Result<(), String> {
        let label = arrow.label.as_deref().unwrap_or_default();
        validate_length("Action", label, LABEL_MAX)
    }
}
