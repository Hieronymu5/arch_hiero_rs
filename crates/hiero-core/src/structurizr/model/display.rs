//! How a C4 model's views are drawn, beyond its styles: kept as custom properties of its
//! workspace's view configuration, so they travel with its JSON and DSL, where Structurizr keeps
//! them as it does any other property.

use crate::model::LineWeight;
use crate::structurizr::Workspace;

pub const COMPACT_PROPERTY: &str = "archhiero.compact";
pub const LINE_WEIGHT_PROPERTY: &str = "archhiero.lineWeight";

/// How a C4 model's views are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelDisplay {
    /// Whether descriptions are left out, and names drawn larger, so a view reads at a glance.
    pub compact: bool,
    /// How thick elements' lines are.
    pub line_weight: LineWeight,
}

impl Default for ModelDisplay {
    fn default() -> Self {
        Self {
            compact: false,
            line_weight: LineWeight::Medium,
        }
    }
}

/// How `workspace`'s views are drawn. A value it doesn't know is the default.
pub fn display_of(workspace: &Workspace) -> ModelDisplay {
    let properties = workspace
        .views
        .as_ref()
        .and_then(|v| v.configuration.as_ref())
        .and_then(|c| c.properties.as_ref());
    let get = |key: &str| properties.and_then(|p| p.get(key)).map(String::as_str);
    ModelDisplay {
        compact: get(COMPACT_PROPERTY) == Some("true"),
        line_weight: get(LINE_WEIGHT_PROPERTY)
            .and_then(LineWeight::parse)
            .unwrap_or(LineWeight::Medium),
    }
}

/// `workspace` drawn as `display` says, each setting kept as a property of its view
/// configuration, and left out at its default.
pub fn with_display(workspace: &Workspace, display: ModelDisplay) -> Workspace {
    if display_of(workspace) == display {
        return workspace.clone();
    }
    let mut next = workspace.clone();
    let configuration = next
        .views
        .get_or_insert_with(Default::default)
        .configuration
        .get_or_insert_with(Default::default);
    let mut properties = configuration.properties.take().unwrap_or_default();
    properties.remove(COMPACT_PROPERTY);
    properties.remove(LINE_WEIGHT_PROPERTY);
    if display.compact {
        properties.insert(COMPACT_PROPERTY.into(), "true".into());
    }
    if display.line_weight != LineWeight::Medium {
        properties.insert(
            LINE_WEIGHT_PROPERTY.into(),
            display.line_weight.as_str().into(),
        );
    }
    configuration.properties = (!properties.is_empty()).then_some(properties);
    next
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_display_as_view_configuration_properties() {
        let w = Workspace::default();
        assert_eq!(display_of(&w), ModelDisplay::default());
        let shown = ModelDisplay {
            compact: true,
            line_weight: LineWeight::Thick,
        };
        let with = with_display(&w, shown);
        assert_eq!(display_of(&with), shown);
        assert_eq!(
            with_display(&with, ModelDisplay::default())
                .views
                .unwrap()
                .configuration
                .unwrap()
                .properties,
            None
        );
    }
}
