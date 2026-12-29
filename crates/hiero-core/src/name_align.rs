//! How a name is aligned across what it's on, such as a flowchart lane's title or a physical
//! zone's name.

use serde::{Deserialize, Serialize};

/// How a name is aligned across its element. Unset means left.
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
