//! The result: the parsed workspace as Structurizr JSON.

use super::{AnyView, Map, Parser, Value, ViewKind, json};

impl Parser<'_> {
    pub(super) fn to_json(&self) -> Value {
        let model = &self.model;
        let of = |kind: ViewKind| -> Value {
            Value::Array(
                self.views
                    .iter()
                    .filter_map(|v| match v {
                        AnyView::Model(m) if m.kind == kind => Some(m.to_json(model)),
                        _ => None,
                    })
                    .collect(),
            )
        };
        let filtered: Vec<Value> = self
            .views
            .iter()
            .filter_map(|v| match v {
                AnyView::Filtered(f) => Some(f.to_json()),
                _ => None,
            })
            .collect();
        let images: Vec<Value> = self
            .views
            .iter()
            .filter_map(|v| match v {
                AnyView::Image(i) => Some(i.to_json(model)),
                _ => None,
            })
            .collect();
        let mut workspace = Map::new();
        workspace.insert("name".into(), json!(self.workspace.name));
        workspace.insert("description".into(), json!(self.workspace.description));
        if !self.workspace.properties.is_empty() {
            workspace.insert(
                "properties".into(),
                super::super::views::properties_json(&self.workspace.properties),
            );
        }
        let info = &self.workspace;
        if info.scope.is_some() || info.visibility.is_some() || !info.users.is_empty() {
            let mut configuration = Map::new();
            if let Some(scope) = info.scope {
                configuration.insert("scope".into(), json!(scope));
            }
            if let Some(visibility) = info.visibility {
                configuration.insert("visibility".into(), json!(visibility));
            }
            if !info.users.is_empty() {
                configuration.insert(
                    "users".into(),
                    Value::Array(
                        info.users
                            .iter()
                            .map(|(u, r)| json!({"username": u, "role": r}))
                            .collect(),
                    ),
                );
            }
            workspace.insert("configuration".into(), Value::Object(configuration));
        }
        workspace.insert("model".into(), model.to_json());
        let mut configuration = Map::new();
        if !self.element_styles.is_empty() || !self.relationship_styles.is_empty() {
            configuration.insert(
                "styles".into(),
                json!({"elements": self.element_styles, "relationships": self.relationship_styles}),
            );
        }
        if !self.themes.is_empty() {
            configuration.insert("themes".into(), json!(self.themes));
        }
        if !self.terminology.is_empty() {
            configuration.insert(
                "terminology".into(),
                Value::Object(
                    self.terminology
                        .iter()
                        .map(|(k, v)| ((*k).to_owned(), json!(v)))
                        .collect(),
                ),
            );
        }
        if let Some(symbols) = self.metadata_symbols {
            configuration.insert("metadataSymbols".into(), json!(symbols));
        }
        if let Some(default) = &self.default_view {
            configuration.insert("defaultView".into(), json!(default));
        }
        if !self.view_properties.is_empty() {
            configuration.insert(
                "properties".into(),
                super::super::views::properties_json(&self.view_properties),
            );
        }
        workspace.insert(
            "views".into(),
            json!({
                "systemLandscapeViews": of(ViewKind::SystemLandscape),
                "systemContextViews": of(ViewKind::SystemContext),
                "containerViews": of(ViewKind::Container),
                "componentViews": of(ViewKind::Component),
                "dynamicViews": of(ViewKind::Dynamic),
                "deploymentViews": of(ViewKind::Deployment),
                "customViews": of(ViewKind::Custom),
                "filteredViews": filtered,
                "imageViews": images,
                "configuration": Value::Object(configuration),
            }),
        );
        Value::Object(workspace)
    }
}
