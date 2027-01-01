//! The state diagram type, its kinds of element, and what they and its transitions have.

use hiero_core::arrow_path::{ConnectionAnchor, Routing};
use hiero_core::geometry::{Point, Size};
use hiero_core::model::{KindInfo, Resizable};
use hiero_core::name_align::NameAlign;
use hiero_core::palette::{BLUE, FillColors, GREEN, GREY, RED, YELLOW};
use hiero_core::state_shapes::StateShape;
use serde::{Deserialize, Serialize};

/// The state diagram type.
pub struct State;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StateKind {
    /// A state something can be in, such as an order that's paid: a box with its name, and an
    /// optional description under a line.
    State,
    /// Where it starts: a solid circle.
    Start,
    /// Where it ends: a ring round a dot.
    End,
    /// A bar one transition leads to, and several leave at once.
    Fork,
    /// A bar several transitions lead to, and one leaves once they all have.
    Join,
    /// A see-through area laid over states that belong together. It holds nothing.
    Group,
}

impl StateKind {
    /// The colour it's drawn in unless it has its own, for a kind that can have one.
    pub const fn default_color(self) -> Option<Color> {
        match self {
            Self::State => Some(Color::Blue),
            Self::Group => Some(Color::Grey),
            Self::Start | Self::End | Self::Fork | Self::Join => None,
        }
    }

    /// Whether it's a fork or a join, which can stand upright.
    pub const fn is_bar(self) -> bool {
        matches!(self, Self::Fork | Self::Join)
    }

    /// Whether its name is drawn: a state's and a group's.
    pub const fn shows_name(self) -> bool {
        matches!(self, Self::State | Self::Group)
    }
}

/// A colour a state or group is drawn in: a light fill with a darker border.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Color {
    Blue,
    Green,
    Red,
    Yellow,
    Grey,
}

impl Color {
    /// Every choice, in the order offered.
    pub const CHOICES: [Self; 5] = [Self::Blue, Self::Green, Self::Red, Self::Yellow, Self::Grey];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Blue => "Blue",
            Self::Green => "Green",
            Self::Red => "Red",
            Self::Yellow => "Yellow",
            Self::Grey => "Grey",
        }
    }

    /// The fill and border it's drawn in.
    pub const fn colors(self) -> FillColors {
        match self {
            Self::Blue => BLUE,
            Self::Green => GREEN,
            Self::Red => RED,
            Self::Yellow => YELLOW,
            Self::Grey => GREY,
        }
    }
}

/// Which way a fork's or join's bar runs. Unset means across.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Orientation {
    Vertical,
}

impl Orientation {
    /// Every choice, horizontal first.
    pub const CHOICES: [Option<Self>; 2] = [None, Some(Self::Vertical)];

    pub const fn label(orientation: Option<Self>) -> &'static str {
        match orientation {
            None => "Horizontal",
            Some(Self::Vertical) => "Vertical",
        }
    }
}

/// Where a group's name sits. Unset means along its top.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NamePosition {
    Bottom,
}

/// The size of a name unless it has its own.
pub const FONT_SIZE: u32 = 16;
/// The longest a state's description can be.
pub const DESCRIPTION_MAX: usize = 500;
/// The longest a transition's action can be.
pub const LABEL_MAX: usize = 100;

/// What an element has beyond the common fields. Each is left out at its default, so every
/// look has one spelling.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StateProps {
    /// A state's or group's colour. Unset is blue for a state and grey for a group.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
    /// The size of a state's or group's name, in pixels. Unset is 16.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size: Option<u32>,
    /// Where a group's name sits. Unset means along its top.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_position: Option<NamePosition>,
    /// How a group's name is aligned across it. Unset means left.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_align: Option<NameAlign>,
    /// Which way a fork's or join's bar runs. Unset means across.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orientation: Option<Orientation>,
}

impl StateProps {
    /// The colour an element of `kind` is drawn in, if it has one.
    pub fn color_of(&self, kind: StateKind) -> Option<Color> {
        kind.default_color()
            .map(|default| self.color.unwrap_or(default))
    }

    pub fn font_size(&self) -> u32 {
        self.font_size.unwrap_or(FONT_SIZE)
    }

    /// The shape an element of `kind` is drawn as, for one that isn't a box.
    pub fn shape_of(&self, kind: StateKind) -> Option<StateShape> {
        match kind {
            StateKind::Start => Some(StateShape::Start),
            StateKind::End => Some(StateShape::End),
            StateKind::Fork | StateKind::Join => Some(StateShape::Bar {
                vertical: self.orientation.is_some(),
            }),
            StateKind::State | StateKind::Group => None,
        }
    }
}

/// The size of a description under a name in `size`: a little smaller, such as 15 under 16.
pub fn description_size(size: u32) -> f64 {
    (f64::from(size) * 0.94).round().max(11.0)
}

/// A transition: the action that takes it from one state to another, and its line.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StateArrow {
    /// Its action, such as "Cancel", shown along the line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// How the line is shaped. Unset means straight.
    #[serde(default, skip_serializing_if = "Routing::is_straight")]
    pub routing: Routing,
    /// The corners the line passes through, set by hand, in canvas pixels, from its start.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub vertices: Vec<Point>,
    /// Where its start was moved to on its element's border. Unset means where it's routed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_anchor: Option<ConnectionAnchor>,
    /// Where its end was moved to on its element's border. Unset means where it's routed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_anchor: Option<ConnectionAnchor>,
    /// How far along the line its action has been moved; unset, the middle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_position: Option<u8>,
}

use StateKind as K;

/// What a transition can lead to. A start only has them lead away, and a group has none.
const TARGETS: &[StateKind] = &[K::State, K::Fork, K::Join, K::End];

const TERMINAL_SIZE: Size = Size::new(40.0, 40.0);
/// A bar's area across, in the middle of which it's drawn.
const BAR_SIZE: Size = Size::new(120.0, 20.0);
/// The smallest a bar's area can be, either way it runs.
const BAR_MIN: Size = Size::new(20.0, 20.0);

/// The drawing order: groups behind everything else.
const GROUPS: i32 = 0;
const STATES: i32 = 1;

const fn bar(kind: StateKind, label: &'static str) -> KindInfo<StateKind> {
    KindInfo {
        size: Some(BAR_SIZE),
        min_size: Some(BAR_MIN),
        connects_to: TARGETS,
        resizable: Resizable::Both,
        layer: STATES,
        ..KindInfo::new(kind, label)
    }
}

/// The elements offered in the palette.
pub static PALETTE: [KindInfo<StateKind>; 6] = [
    KindInfo {
        size: Some(Size::new(160.0, 80.0)),
        has_description: true,
        connects_to: TARGETS,
        resizable: Resizable::Both,
        layer: STATES,
        ..KindInfo::new(K::State, "State")
    },
    KindInfo {
        size: Some(TERMINAL_SIZE),
        connects_to: TARGETS,
        layer: STATES,
        ..KindInfo::new(K::Start, "Start")
    },
    KindInfo {
        size: Some(TERMINAL_SIZE),
        layer: STATES,
        ..KindInfo::new(K::End, "End")
    },
    bar(K::Fork, "Fork"),
    bar(K::Join, "Join"),
    KindInfo {
        size: Some(Size::new(320.0, 200.0)),
        resizable: Resizable::Both,
        layer: GROUPS,
        ..KindInfo::new(K::Group, "Group")
    },
];

/// What agents can put in an element's and an arrow's `props`. The arrows' own come from
/// `ARROW_FIELDS` in `rules.rs`.
pub const PROPS_DOC: &str = concat!(
    "A State diagram shows the states one thing can be in, such as an order, and the actions that take it from one to another. ",
    "A state (160 × 80) has a bold name and an optional description (at most 500 characters), which is drawn in its lower half under a line. ",
    "A start (a solid circle) and an end (a ring round a dot) are 40 × 40, and a fork and a join are bars (120 × 20); their names aren't drawn. ",
    "A group (320 × 200) is a dashed, see-through area with a name, laid over the states it's about by where it's put and how large it is: it holds nothing, so give no element a parent_id. ",
    "Element props: a state {@state.color@, @state.fontSize@}; a group {@group.color@, @group.fontSize@, @group.namePosition@, @group.nameAlign@}; a fork or a join {@fork.orientation@}; a start and an end have none. ",
    "Changing a bar's orientation swaps its width and height round its middle, so move it afterwards if it must be somewhere in particular. ",
    "Transitions go from a state, start, fork, or join to a state, fork, join, or end, as many as needed between the same two. ",
    "A fork takes only one in, and a join only one out. Only a state can lead to itself, in a loop round one of its corners, such as to retry. ",
    "Arrow props: {@arrow@}. ",
    hiero_core::arrow_routing_doc!(),
);
