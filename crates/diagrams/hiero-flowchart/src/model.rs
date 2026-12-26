//! The flowchart type, its kinds of element, and what its arrows have.
//!
//! A flowchart maps out a process: where it starts, its steps and decisions, and where it
//! ends. Each kind is drawn in its ISO 5807 shape and a colour of its own, which a step can
//! change. A pool divides it into
//! swimlanes, one for each role, and the steps sit in the lane of whoever does them.

use hiero_core::arrow_path::{ConnectionAnchor, Routing};
use hiero_core::flowchart::FlowShape;
use hiero_core::geometry::{Point, Size};
use hiero_core::model::{KindInfo, Resizable};
use hiero_core::palette::{BLUE, FillColors, GREEN, GREY, ORANGE, RED, YELLOW};
use serde::{Deserialize, Serialize};

/// The flowchart diagram type.
pub struct Flowchart;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FlowchartKind {
    /// Where the flow begins: nothing leads into it.
    Start,
    /// Where a flow ends: nothing leads out of it.
    End,
    /// A step someone or something does.
    Process,
    /// A question with two or more ways out, each labelled.
    Decision,
    /// Data coming in or going out, such as "Receive order".
    InputOutput,
    /// A step mapped out in a flowchart of its own, which it opens.
    Subprocess,
    /// A form, report, or letter made or used.
    Document,
    /// A database or file the flow reads or writes.
    DataStore,
    /// A step done by hand.
    Manual,
    /// Waiting for time to pass or for something to happen.
    Delay,
    /// One end of a jump to another place in the flow, named like its other end.
    Connector,
    /// A comment on an element, linked to it by a dotted line.
    Note,
    /// The frame round a process's swimlanes, named after the process.
    Pool,
    /// A band of a pool for one role, team, or system, holding the steps it does.
    Lane,
}

impl FlowchartKind {
    /// The shape it's drawn as. A pool and a lane are regions instead.
    pub const fn shape(self) -> Option<FlowShape> {
        Some(match self {
            Self::Start | Self::End => FlowShape::Terminal,
            Self::Process => FlowShape::Process,
            Self::Decision => FlowShape::Decision,
            Self::InputOutput => FlowShape::InputOutput,
            Self::Subprocess => FlowShape::Subprocess,
            Self::Document => FlowShape::Document,
            Self::DataStore => FlowShape::DataStore,
            Self::Manual => FlowShape::Manual,
            Self::Delay => FlowShape::Delay,
            Self::Connector => FlowShape::Connector,
            Self::Note => FlowShape::Note,
            Self::Pool | Self::Lane => return None,
        })
    }

    /// Whether it's a swimlane's pool or lane rather than a step.
    pub const fn is_swimlane(self) -> bool {
        matches!(self, Self::Pool | Self::Lane)
    }

    /// The colour a step of this kind is drawn in unless it has its own. Unset for a pool or a
    /// lane, which keep their own colours.
    pub const fn default_color(self) -> Option<FlowColor> {
        Some(match self {
            Self::Start => FlowColor::Green,
            Self::End => FlowColor::Red,
            Self::Decision => FlowColor::Yellow,
            Self::InputOutput => FlowColor::Purple,
            Self::Document | Self::DataStore => FlowColor::Teal,
            Self::Connector => FlowColor::White,
            Self::Note => FlowColor::Cream,
            Self::Process | Self::Subprocess | Self::Manual | Self::Delay => FlowColor::Blue,
            Self::Pool | Self::Lane => return None,
        })
    }

    /// The fill and border it's drawn in unless it has a colour of its own.
    pub const fn colors(self) -> FillColors {
        match (self, self.default_color()) {
            (Self::Pool, _) => POOL,
            (_, Some(color)) => color.colors(),
            _ => LANE,
        }
    }

    /// Whether arrows to and from it carry data rather than the flow: a data store's and a
    /// document's, drawn dashed.
    pub const fn is_data(self) -> bool {
        matches!(self, Self::DataStore | Self::Document)
    }
}

/// A colour a step can be drawn in: a light fill with a darker border, in the other types'
/// hues.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FlowColor {
    Blue,
    Green,
    Red,
    Yellow,
    Orange,
    Purple,
    Teal,
    Cream,
    Grey,
    White,
}

impl FlowColor {
    /// Every choice, in the order offered.
    pub const CHOICES: [Self; 10] = [
        Self::Blue,
        Self::Green,
        Self::Red,
        Self::Yellow,
        Self::Orange,
        Self::Purple,
        Self::Teal,
        Self::Cream,
        Self::Grey,
        Self::White,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Blue => "Blue",
            Self::Green => "Green",
            Self::Red => "Red",
            Self::Yellow => "Yellow",
            Self::Orange => "Orange",
            Self::Purple => "Purple",
            Self::Teal => "Teal",
            Self::Cream => "Cream",
            Self::Grey => "Grey",
            Self::White => "White",
        }
    }

    /// As stored and in files.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Blue => "blue",
            Self::Green => "green",
            Self::Red => "red",
            Self::Yellow => "yellow",
            Self::Orange => "orange",
            Self::Purple => "purple",
            Self::Teal => "teal",
            Self::Cream => "cream",
            Self::Grey => "grey",
            Self::White => "white",
        }
    }

    /// The fill and border it's drawn in.
    pub const fn colors(self) -> FillColors {
        match self {
            Self::Blue => BLUE,
            Self::Green => GREEN,
            Self::Red => RED,
            Self::Yellow => YELLOW,
            Self::Orange => ORANGE,
            Self::Purple => PURPLE,
            Self::Teal => TEAL,
            Self::Cream => CREAM,
            Self::Grey => GREY,
            Self::White => WHITE,
        }
    }
}

/// Input and output's purple.
pub const PURPLE: FillColors = FillColors {
    fill: "#e1d5e7",
    border: "#6c4fb3",
};
/// Documents' and data stores' teal.
pub const TEAL: FillColors = FillColors {
    fill: "#d9eef1",
    border: "#22727d",
};
/// A connector's white.
pub const WHITE: FillColors = FillColors {
    fill: "#ffffff",
    border: "#333333",
};
/// A note's cream.
pub const CREAM: FillColors = FillColors {
    fill: "#fbf8e3",
    border: "#8f8640",
};

/// A pool's header and frame, and the darker of its lanes' alternating fills.
pub const POOL: FillColors = FillColors {
    fill: "#e6e9f0",
    border: "#333333",
};
/// The lighter of a pool's lanes' alternating fills.
pub const LANE: FillColors = FillColors {
    fill: "#ffffff",
    border: "#333333",
};
/// Every other lane's fill.
pub const LANE_ALTERNATE: &str = "#f3f5f8";

/// Which way a pool's lanes run. Unset means horizontally: lanes are rows, one under the
/// other, and the flow goes right.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Orientation {
    /// Lanes are columns, side by side, and the flow goes down.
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

/// How a pool's or lane's title is aligned across its top. Unset means left.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NameAlign {
    Center,
    Right,
}

impl NameAlign {
    /// Every choice, left first.
    pub const CHOICES: [Option<Self>; 3] = [None, Some(Self::Center), Some(Self::Right)];

    pub const fn label(align: Option<Self>) -> &'static str {
        match align {
            None => "Left",
            Some(Self::Center) => "Center",
            Some(Self::Right) => "Right",
        }
    }
}

/// What a flowchart element has beyond the common fields.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FlowchartProps {
    /// Which way a pool's lanes run: unset is horizontally.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orientation: Option<Orientation>,
    /// How a pool's or lane's title is aligned across its top: unset is left.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_align: Option<NameAlign>,
    /// A step's colour: unset is its kind's own. A pool and a lane have none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<FlowColor>,
}

impl FlowchartProps {
    /// The colour a step of `kind` is drawn in: its own, or its kind's. Unset for a pool or a
    /// lane.
    pub fn color_of(&self, kind: FlowchartKind) -> Option<FlowColor> {
        kind.default_color()
            .map(|default| self.color.unwrap_or(default))
    }

    /// The fill and border an element of `kind` is drawn in.
    pub fn colors_of(&self, kind: FlowchartKind) -> FillColors {
        self.color_of(kind).map_or(kind.colors(), FlowColor::colors)
    }
}

/// An arrow: the flow from one step to the next, data read or written, or a note's link.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FlowchartArrow {
    /// Such as "Yes" or "No" out of a decision, shown near its start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// How the arrow's line is shaped. Unset means straight.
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
}

/// The longest arrow label.
pub const LABEL_MAX: usize = 40;
/// The longest connector name.
pub const CONNECTOR_NAME_MAX: usize = 3;

/// Every height is a multiple of 40, so on the 20 px grid any two elements can be centred
/// level with each other and an arrow between them runs straight into a diamond's point.
pub const TERMINAL_SIZE: Size = Size::new(160.0, 40.0);
pub const STEP_SIZE: Size = Size::new(160.0, 80.0);
pub const DECISION_SIZE: Size = Size::new(160.0, 120.0);
pub const DATA_STORE_SIZE: Size = Size::new(120.0, 80.0);
/// The smallest a start or end pill can be resized to: as short as it starts.
pub const TERMINAL_MIN_SIZE: Size = Size::new(80.0, 40.0);
pub const CONNECTOR_SIZE: Size = Size::new(40.0, 40.0);
/// A pool with its header and two lanes.
pub const POOL_SIZE: Size = Size::new(1200.0, 440.0);
/// A lane in a pool of horizontal lanes: as wide as the pool, which it fills.
pub const LANE_SIZE: Size = Size::new(1200.0, 200.0);
/// How wide a lane added to a pool of vertical lanes starts.
pub const COLUMN_WIDTH: f64 = 300.0;
/// The band across a pool's top holding its name, and across a lane's top holding its.
pub const POOL_HEADER: f64 = 40.0;
pub const LANE_HEADER: f64 = 40.0;
/// The lanes a new pool starts with.
pub const STARTING_LANES: [&str; 2] = ["Lane 1", "Lane 2"];

use FlowchartKind as K;

/// Where the flow can go next: any step but a start, and not a note.
const FLOW_TARGETS: &[FlowchartKind] = &[
    K::End,
    K::Process,
    K::Decision,
    K::InputOutput,
    K::Subprocess,
    K::Document,
    K::DataStore,
    K::Manual,
    K::Delay,
    K::Connector,
];

/// What a data store gives data to: the steps that do something.
const DATA_TARGETS: &[FlowchartKind] = &[
    K::Process,
    K::Decision,
    K::InputOutput,
    K::Subprocess,
    K::Manual,
    K::Delay,
];

/// What a note can be about: anything but another note.
const NOTE_TARGETS: &[FlowchartKind] = &[
    K::Start,
    K::End,
    K::Process,
    K::Decision,
    K::InputOutput,
    K::Subprocess,
    K::Document,
    K::DataStore,
    K::Manual,
    K::Delay,
    K::Connector,
];

const fn step(
    kind: FlowchartKind,
    label: &'static str,
    size: Size,
    connects_to: &'static [FlowchartKind],
) -> KindInfo<FlowchartKind> {
    KindInfo {
        connects_to,
        resizable: Resizable::Both,
        size: Some(size),
        layer: 1,
        ..KindInfo::new(kind, label)
    }
}

/// The elements offered in a flowchart's palette.
pub static PALETTE: [KindInfo<FlowchartKind>; 14] = [
    KindInfo {
        min_size: Some(TERMINAL_MIN_SIZE),
        ..step(K::Start, "Start", TERMINAL_SIZE, FLOW_TARGETS)
    },
    KindInfo {
        min_size: Some(TERMINAL_MIN_SIZE),
        ..step(K::End, "End", TERMINAL_SIZE, &[])
    },
    step(K::Process, "Process", STEP_SIZE, FLOW_TARGETS),
    step(K::Decision, "Decision", DECISION_SIZE, FLOW_TARGETS),
    step(K::InputOutput, "Input / Output", STEP_SIZE, FLOW_TARGETS),
    step(K::Subprocess, "Subprocess", STEP_SIZE, FLOW_TARGETS),
    step(K::Document, "Document", STEP_SIZE, FLOW_TARGETS),
    step(K::DataStore, "Data Store", DATA_STORE_SIZE, DATA_TARGETS),
    step(K::Manual, "Manual Step", STEP_SIZE, FLOW_TARGETS),
    step(K::Delay, "Delay", STEP_SIZE, FLOW_TARGETS),
    KindInfo {
        min_size: Some(CONNECTOR_SIZE),
        ..step(K::Connector, "Connector", CONNECTOR_SIZE, FLOW_TARGETS)
    },
    KindInfo {
        // Notes sit in front of the steps they're about.
        layer: 2,
        ..step(K::Note, "Note", STEP_SIZE, NOTE_TARGETS)
    },
    // A pool and its lanes, behind everything, under a heading of their own.
    KindInfo {
        can_contain: &[K::Lane],
        header: Some(POOL_HEADER),
        padding: Some(0.0),
        size: Some(POOL_SIZE),
        palette_heading: Some("Swimlanes"),
        ..KindInfo::new(K::Pool, "Pool")
    },
    KindInfo {
        can_contain: LANE_HOLDS,
        header: Some(LANE_HEADER),
        size: Some(LANE_SIZE),
        ..KindInfo::new(K::Lane, "Lane")
    },
];

/// What a lane holds: every step, and notes and connectors.
const LANE_HOLDS: &[FlowchartKind] = &[
    K::Start,
    K::End,
    K::Process,
    K::Decision,
    K::InputOutput,
    K::Subprocess,
    K::Document,
    K::DataStore,
    K::Manual,
    K::Delay,
    K::Connector,
    K::Note,
];

/// What agents can put in an element's and an arrow's `props`.
pub const PROPS_DOC: &str = concat!(
    "A flowchart maps out a process. ",
    "A new one starts with a start and an end. ",
    "Elements have a name, drawn inside their shape: start and end (pills; nothing leads into a start or out of an end), process (box), decision (diamond; ",
    "its name is a question, and each arrow out is labelled), input-output (parallelogram), subprocess (box with doubled sides; ",
    "it can open another flowchart), document (wavy bottom), data-store (cylinder), manual (trapezoid), delay (D shape), connector (40 × 40 circle; ",
    "its name is at most 3 characters, such as \"A\", and matches its other end), note (folded corner; linked to at most one element). ",
    "For swimlanes, add a pool (a frame named after the process; it starts with two lanes, \"Lane 1\" and \"Lane 2\") and name its lanes after who does the steps; put each step in its lane with parent_id. ",
    "A lane added with parent_id of a pool goes after its last lane; lanes fill their pool and stack in order, so positions only set their order. ",
    "Pool props: {orientation: \"vertical\" (lanes are columns and the flow goes down; omit for rows, the flow going right)}; changing it turns the lanes and keeps each step's place along the flow. ",
    "Pool and lane props: {nameAlign: \"center\" | \"right\" (how the title is aligned across its top; omit, or \"left\", for left)}. ",
    "Step props: {color: \"blue\" | \"green\" | \"red\" | \"yellow\" | \"orange\" | \"purple\" | \"teal\" | \"cream\" | \"grey\" | \"white\" (omit for the kind's own: green for a start, red for an end, yellow for a decision, purple for input-output, teal for a document or data store, white for a connector, cream for a note, and blue for the others)}; ",
    "a flowchart can mix steps in lanes with steps outside any pool. ",
    "Pools and lanes take no arrows. ",
    "Arrow props: {label (≤ 40), such as \"Yes\" or \"No\"}; a decision's first two arrows out start as Yes and No, and a decision's arrows meet its diamond at its points. ",
    hiero_core::arrow_routing_doc!(),
    " Arrows to or from a data store or document are drawn dashed (data), and a note's dotted with no head.",
);
