//! How thick a diagram's lines are.

use serde::{Deserialize, Serialize};

/// How thick elements' lines are drawn: their borders, outlines, figures, and the boxes and
/// tags on arrows, all alike. Arrows' lines keep their own width.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LineWeight {
    Thin,
    Medium,
    Thick,
}

impl LineWeight {
    pub const ALL: [Self; 3] = [Self::Thin, Self::Medium, Self::Thick];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Thin => "thin",
            Self::Medium => "medium",
            Self::Thick => "thick",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Thin => "Thin",
            Self::Medium => "Medium",
            Self::Thick => "Thick",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|w| w.as_str() == text)
    }

    /// The width of every line it applies to.
    pub const fn width(self) -> f64 {
        match self {
            Self::Thin => 1.0,
            Self::Medium => 1.5,
            Self::Thick => 2.0,
        }
    }
}
