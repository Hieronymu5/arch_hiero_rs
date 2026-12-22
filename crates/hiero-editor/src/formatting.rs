//! The formatting controls the toolbar shows while editing, for what's selected: an element's
//! text alignment, font size, colour, and an ArchiMate element's symbol notation, as its type
//! offers them, and an arrow's line style.

use hiero_core::archimate::ArchimateIcon;
use hiero_core::arrow_path::Routing;

/// Where an element's name sits across it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

impl TextAlign {
    pub const ALL: [Self; 3] = [Self::Left, Self::Center, Self::Right];

    /// Its button's name, such as "Align left".
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Left => "Align left",
            Self::Center => "Align center",
            Self::Right => "Align right",
        }
    }
}

/// A colour offered for an element: its value as the type keeps it, its name, and its light
/// fill and border, as `#rrggbb`, for its swatch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColorChoice {
    pub value: String,
    pub label: String,
    pub fill: String,
    pub border: String,
}

/// The formatting an element's type offers for it, each left out when it has none.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ElementFormatting {
    /// Where its name sits, such as a lane's.
    pub align: Option<TextAlign>,
    /// Its font size, and the sizes to choose from, each with its name.
    pub font_size: Option<(u32, Vec<(u32, String)>)>,
    /// Its colour, and the colours to choose from.
    pub color: Option<(String, Vec<ColorChoice>)>,
    /// Whether an ArchiMate element is drawn as its symbol, for one that can be, and its
    /// kind's corner symbol, for the button.
    pub symbol: Option<(bool, ArchimateIcon)>,
}

/// The formatting controls for what's selected: an element's, or an arrow's line style.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Formatting {
    pub element: ElementFormatting,
    pub routing: Option<Routing>,
}

impl Formatting {
    /// Whether there's any control to show.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.element.align.is_none()
            && self.element.font_size.is_none()
            && self.element.color.is_none()
            && self.element.symbol.is_none()
            && self.routing.is_none()
    }
}

/// A formatting control used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Format {
    Align(TextAlign),
    FontSize(u32),
    Color(String),
    /// Drawn as its symbol, or as a box.
    Symbol(bool),
    Routing(Routing),
}
