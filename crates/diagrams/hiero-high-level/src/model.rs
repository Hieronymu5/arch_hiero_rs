//! The high level conceptual diagram type, its two kinds of element, and what they and its
//! arrows have.
//!
//! A diagram is blocks and groups: a group holds blocks and other groups, or
//! nothing, as a boundary to show something without its parts. Wide arrows join any two of
//! them, where the picture needs one.

use hiero_core::geometry::Size;
use hiero_core::model::{ContainerLook, KindInfo, Resizable};
use hiero_core::palette::{BLUE, FillColors, GREEN, GREY, ORANGE, PURPLE, RED, TEAL, YELLOW};
use hiero_core::perspectives::Perspective;
use serde::{Deserialize, Serialize};

/// The high level conceptual diagram type.
pub struct HighLevel;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HighLevelKind {
    /// A block: an application, a concept, a chapter, or anything else shown as a box with its
    /// name inside, and an optional description under it. Stored as `application` before it was renamed; still read that way.
    #[serde(alias = "application")]
    Block,
    /// A boundary round blocks and other groups, or an empty one, with an optional
    /// description under its name.
    Group,
    /// People, such as stakeholders or a team: three actors, one in front of two, with their
    /// name and an optional description under them.
    Actors,
}

impl HighLevelKind {
    /// The colour it's drawn in unless it has its own: blocks and actors blue, groups
    /// grey.
    pub const fn default_color(self) -> Color {
        match self {
            Self::Block | Self::Actors => Color::Blue,
            Self::Group => Color::Grey,
        }
    }

    /// The size of its name unless it has its own.
    pub const fn default_font_size(self) -> u32 {
        match self {
            Self::Block | Self::Actors => 14,
            Self::Group => 16,
        }
    }
}

/// A colour a block or group is drawn in: a light fill with a darker border.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Color {
    Blue,
    Green,
    Red,
    Yellow,
    Orange,
    Purple,
    Teal,
    Grey,
}

impl Color {
    /// Every choice, in the order offered.
    pub const CHOICES: [Self; 8] = [
        Self::Blue,
        Self::Green,
        Self::Red,
        Self::Yellow,
        Self::Orange,
        Self::Purple,
        Self::Teal,
        Self::Grey,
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
            Self::Grey => "Grey",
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
            Self::Grey => "grey",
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
            Self::Grey => GREY,
        }
    }
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// What a block or group has beyond the common fields. Each is left out at its kind's
/// default, so every look has one spelling.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HighLevelProps {
    /// Unset is the kind's colour: blue for a block, grey for a group.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
    /// The size of its name, in pixels. Unset is the kind's: 14 for a block, 16 for a
    /// group.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size: Option<u32>,
    /// A dashed border, rather than a solid one. Actors have no border.
    #[serde(default, skip_serializing_if = "is_false")]
    pub dashed: bool,
    /// Views of it from one angle each, such as "Security", shown while the diagram is
    /// viewed from one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub perspectives: Vec<Perspective>,
}

impl HighLevelProps {
    /// The colour it's drawn in, as an element of `kind`.
    pub fn color_of(&self, kind: HighLevelKind) -> Color {
        self.color.unwrap_or(kind.default_color())
    }

    /// The size of its name, as an element of `kind`.
    pub fn font_size_of(&self, kind: HighLevelKind) -> u32 {
        self.font_size.unwrap_or(kind.default_font_size())
    }
}

/// A wide arrow between two elements.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockArrow {
    /// A head at each end, for elements that work both ways.
    #[serde(default, skip_serializing_if = "is_false")]
    pub two_way: bool,
}

pub use hiero_core::name_size::{FONT_SIZE_MAX, FONT_SIZE_MIN, FONT_SIZES};

/// The longest an element's description can be.
pub const DESCRIPTION_MAX: usize = 500;

pub const BLOCK_SIZE: Size = Size::new(160.0, 80.0);
pub const GROUP_SIZE: Size = Size::new(400.0, 240.0);
pub const ACTORS_SIZE: Size = Size::new(160.0, 120.0);

/// The drawing order of elements not in a group: groups at the back.
const GROUPS: i32 = 0;
const BLOCKS: i32 = 1;

use HighLevelKind as K;

/// Arrows join any two elements, and a group holds any.
const EVERYTHING: &[HighLevelKind] = &[K::Block, K::Group, K::Actors];

/// The elements offered in the palette: actors first, as the prototype's.
pub static PALETTE: [KindInfo<HighLevelKind>; 3] = [
    KindInfo {
        connects_to: EVERYTHING,
        has_description: true,
        layer: BLOCKS,
        resizable: Resizable::Both,
        size: Some(ACTORS_SIZE),
        ..KindInfo::new(K::Actors, "Actors")
    },
    KindInfo {
        connects_to: EVERYTHING,
        has_description: true,
        layer: BLOCKS,
        resizable: Resizable::Both,
        size: Some(BLOCK_SIZE),
        ..KindInfo::new(K::Block, "Block")
    },
    KindInfo {
        can_contain: EVERYTHING,
        connects_to: EVERYTHING,
        container_look: ContainerLook::Region,
        has_description: true,
        layer: GROUPS,
        size: Some(GROUP_SIZE),
        ..KindInfo::new(K::Group, "Group")
    },
];

/// What agents can put in an element's and an arrow's `props`.
pub const PROPS_DOC: &str = concat!(
    "A Conceptual - High Level diagram shows a landscape at a glance: blocks (boxes, 160 × 80: an application, a concept, a chapter, or anything else; ",
    "the kind was called \"application\" before, which is still accepted) and actors (people, such as stakeholders or a team: three person figures, one in front of two, 160 × 120) in groups, and wide arrows between them where they're needed. ",
    "A group holds blocks, actors, and other groups, set with parent_id, and grows to hold them; it can also be empty, as a boundary for something shown without its parts. ",
    "Names are bold. ",
    "A group's name sits at its top, or in its middle while it's empty; a block's is in its middle, and actors' under their figures; ",
    "any element's optional description (at most 500 characters, keeping line breaks) is under the name in a smaller regular font; ",
    "in a group's header it wraps to at most three lines, in a smaller font (down to 8 px) when it needs more, never cut short, and the header grows to fit it, moving what the group holds down; ",
    "in an empty group it shrinks (down to 8 px) to fit under the name instead of being cut. ",
    "Element props: a block or actors {@block.color@, @block.fontSize@}; a group {@group.color@, @group.fontSize@}; and a block or a group {@block.dashed@}. Arrows join any two elements except a group and anything inside it, and are drawn as wide grey block arrows between their facing sides. ",
    "Arrow props: {@arrow@}. ",
    hiero_core::perspectives_doc!(),
    "blocks and actors without it.",
);
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_was_once_an_application_and_still_reads_as_one() {
        let kind = |text: &str| serde_json::from_value::<HighLevelKind>(text.into()).unwrap();
        assert_eq!(kind("block"), HighLevelKind::Block);
        assert_eq!(kind("application"), HighLevelKind::Block);
        // It's written under its new name.
        assert_eq!(serde_json::to_value(HighLevelKind::Block).unwrap(), "block");
    }
}
