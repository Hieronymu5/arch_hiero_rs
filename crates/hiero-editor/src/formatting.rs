//! The formatting controls the toolbar shows while editing, for what's selected: an element's
//! text alignment, font size, colour, and an ArchiMate element's symbol notation, as its type
//! offers them, and an arrow's line style, and its type's dropdowns and toggles.

use hiero_core::archimate::ArchimateIcon;
use hiero_core::arrow_path::Routing;
use hiero_core::arrow_style::LinePreview;
use hiero_core::model::ArrowPayload;
use hiero_core::name_align::NameAlign;
use hiero_core::name_size::font_size_choices;
use hiero_core::palette::FillColors;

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

/// Unset, a name is aligned left.
impl From<Option<NameAlign>> for TextAlign {
    fn from(align: Option<NameAlign>) -> Self {
        match align {
            None => Self::Left,
            Some(NameAlign::Center) => Self::Center,
            Some(NameAlign::Right) => Self::Right,
        }
    }
}

impl From<TextAlign> for Option<NameAlign> {
    fn from(align: TextAlign) -> Self {
        match align {
            TextAlign::Left => None,
            TextAlign::Center => Some(NameAlign::Center),
            TextAlign::Right => Some(NameAlign::Right),
        }
    }
}

/// Whether an element's name sits along its top or its bottom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerticalAlign {
    Top,
    Bottom,
}

impl VerticalAlign {
    pub const ALL: [Self; 2] = [Self::Top, Self::Bottom];

    /// Its button's name, such as "Align top".
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Top => "Align top",
            Self::Bottom => "Align bottom",
        }
    }
}

/// Drawn over the next one of its kind, or under the one before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayerOrder {
    Backward,
    Forward,
}

impl LayerOrder {
    pub const ALL: [Self; 2] = [Self::Backward, Self::Forward];

    /// Its button's name, such as "Bring forward".
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Backward => "Send backward",
            Self::Forward => "Bring forward",
        }
    }
}

/// Which ways an element can go in the order it's drawn in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OrderChoices {
    pub backward: bool,
    pub forward: bool,
}

impl OrderChoices {
    /// Whether it can go the way `order` does.
    #[must_use]
    pub const fn allows(self, order: LayerOrder) -> bool {
        match order {
            LayerOrder::Backward => self.backward,
            LayerOrder::Forward => self.forward,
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

impl ColorChoice {
    /// The colour called `label`, which is also its value.
    #[must_use]
    pub fn new(label: &str, colors: FillColors) -> Self {
        Self {
            value: label.to_owned(),
            label: label.to_owned(),
            fill: colors.fill.to_owned(),
            border: colors.border.to_owned(),
        }
    }
}

/// The font sizes offered for a name now `current` pixels, each with its name, such as
/// "16 px".
#[must_use]
pub fn font_sizes(current: u32) -> Vec<(u32, String)> {
    font_size_choices(current)
        .into_iter()
        .map(|s| (s, format!("{s} px")))
        .collect()
}

/// The formatting an element's type offers for it, each left out when it has none.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ElementFormatting {
    /// Where its name sits, such as a lane's.
    pub align: Option<TextAlign>,
    /// Whether its name is along its top or its bottom, such as a physical zone's.
    pub vertical_align: Option<VerticalAlign>,
    /// Its font size, and the sizes to choose from, each with its name.
    pub font_size: Option<(u32, Vec<(u32, String)>)>,
    /// Its colour, and the colours to choose from.
    pub color: Option<(String, Vec<ColorChoice>)>,
    /// Whether an ArchiMate element is drawn as its symbol, for one that can be, and its
    /// kind's corner symbol, for the button.
    pub symbol: Option<(bool, ArchimateIcon)>,
    /// Whether it's an overlay, for one that can be, such as a physical zone outside a network.
    pub overlay: Option<bool>,
    /// Which ways it can go in the order it's drawn in, such as a physical zone's.
    pub order: Option<OrderChoices>,
}

/// One choice in an arrow's dropdown, such as a kind of relationship: its value as the type
/// keeps it, its name, the heading it's under, and its line drawn small.
#[derive(Debug, Clone, PartialEq)]
pub struct ArrowChoice {
    pub value: String,
    pub label: String,
    pub group: Option<&'static str>,
    pub preview: LinePreview,
}

/// A dropdown for the selected arrow, such as an ArchiMate relationship's kind: what it's
/// called, the current choice, the arrow as it's drawn, and the choices.
#[derive(Debug, Clone, PartialEq)]
pub struct ArrowMenu {
    pub id: &'static str,
    pub title: std::borrow::Cow<'static, str>,
    pub value: String,
    pub preview: LinePreview,
    pub options: Vec<ArrowChoice>,
}

/// The controls an arrow's type offers for it, each left out when it has none.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ArrowFormatting {
    /// Its dropdowns, such as an ArchiMate relationship's kind or a conceptual arrow's type.
    pub menus: Vec<ArrowMenu>,
    /// Whether it goes both ways, such as a conceptual arrow's.
    pub bidirectional: Option<bool>,
    /// What it carries, such as a conceptual arrow's e-mail or file.
    pub payload: Option<ArrowPayload>,
}

impl ArrowFormatting {
    /// Whether there's any control to show.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.menus.is_empty() && self.bidirectional.is_none() && self.payload.is_none()
    }
}

/// The formatting controls for what's selected: an element's, or an arrow's line style and its
/// type's own controls.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Formatting {
    pub element: ElementFormatting,
    pub routing: Option<Routing>,
    pub arrow: ArrowFormatting,
}

impl Formatting {
    /// Whether there's any control to show.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.element.align.is_none()
            && self.element.vertical_align.is_none()
            && self.element.font_size.is_none()
            && self.element.color.is_none()
            && self.element.symbol.is_none()
            && self.element.overlay.is_none()
            && self.element.order.is_none()
            && self.routing.is_none()
            && self.arrow.is_empty()
    }
}

/// A formatting control used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Format {
    Align(TextAlign),
    VerticalAlign(VerticalAlign),
    FontSize(u32),
    Color(String),
    /// Drawn as its symbol, or as a box.
    Symbol(bool),
    /// Made an overlay, or solid.
    Overlay(bool),
    /// Drawn over the next one, or under the one before.
    Order(LayerOrder),
    Routing(Routing),
    /// A choice in the arrow dropdown with this id.
    ArrowMenu(&'static str, String),
    /// The arrow made to go both ways, or one.
    Bidirectional(bool),
    /// What the arrow carries.
    Payload(ArrowPayload),
}

impl Format {
    /// Whether it's for an arrow's type to apply, rather than an element's or the line style.
    #[must_use]
    pub const fn is_arrow(&self) -> bool {
        matches!(
            self,
            Self::ArrowMenu(..) | Self::Bidirectional(_) | Self::Payload(_)
        )
    }
}
