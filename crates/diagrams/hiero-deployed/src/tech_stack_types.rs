//! Data types for the deployed component tech stack catalogue.

/// The kinds of technology a tech stack is grouped into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TechCategory {
    Cloud,
    OperatingSystem,
    Database,
    Middleware,
    Framework,
    Language,
    Browser,
}

impl TechCategory {
    /// Every category, in the order offered and in which a component's logos run.
    pub const ALL: [Self; 7] = [
        Self::Cloud,
        Self::OperatingSystem,
        Self::Database,
        Self::Middleware,
        Self::Framework,
        Self::Language,
        Self::Browser,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Cloud => "Cloud",
            Self::OperatingSystem => "Operating System",
            Self::Database => "Database",
            Self::Middleware => "Middleware",
            Self::Framework => "Frameworks",
            Self::Language => "Languages",
            Self::Browser => "Browsers",
        }
    }
}

/// A technology: its stable id (as stored), label, category, and 18 × 18 PNG logo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TechItem {
    pub id: &'static str,
    pub label: &'static str,
    pub category: TechCategory,
    pub png: &'static [u8],
}
