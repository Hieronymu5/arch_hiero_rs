//! A C4 diagram's own settings on its Settings page: Compact, on Appearance, and the Structurizr
//! tab, which says how the diagram is exported as a Structurizr view: its key, a deployment
//! diagram's environment, the system or container it's of, and its automatic layout. Each left
//! blank is worked out from the diagram on export. They're kept in the diagram's `fields`.

use std::collections::BTreeMap;

use egui::{RichText, Ui};
use hiero_core::stored::StoredDiagram;
use hiero_editor::fonts;
use hiero_editor::theme::{field_label, form_style};
use serde_json::{Map, Value, json};

use crate::app::App;
use crate::pages::error_text;

/// The directions an automatic layout can run, as Structurizr names them, and their labels.
const DIRECTIONS: [(&str, &str); 4] = [
    ("TopBottom", "Top to bottom"),
    ("BottomTop", "Bottom to top"),
    ("LeftRight", "Left to right"),
    ("RightLeft", "Right to left"),
];
/// The most a rank's or a node's gap can be, in Structurizr's pixels.
const MAX_SEPARATION: i64 = 2000;

/// A C4 diagram's own settings as they're edited on the Settings page.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct C4Form {
    pub compact: bool,
    pub key: String,
    pub environment: String,
    /// The element the view is of, by id: none to work it out.
    pub scope: Option<String>,
    /// Whether the view lays itself out in Structurizr.
    pub lays_out: bool,
    pub direction: String,
    pub rank_separation: String,
    pub node_separation: String,
}

impl C4Form {
    /// The settings `diagram` has.
    pub fn of(diagram: &StoredDiagram) -> Self {
        let fields = &diagram.fields;
        let view = fields.get("structurizrView").and_then(Value::as_object);
        let text = |key: &str| {
            view.and_then(|v| v.get(key))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        let layout = view
            .and_then(|v| v.get("automaticLayout"))
            .and_then(Value::as_object);
        let gap = |key: &str| {
            layout
                .and_then(|l| l.get(key))
                .map(ToString::to_string)
                .unwrap_or_default()
        };
        Self {
            compact: fields.get("compact").and_then(Value::as_bool) == Some(true),
            key: text("key"),
            environment: text("environment"),
            scope: view
                .and_then(|v| v.get("scopeId"))
                .and_then(Value::as_str)
                .map(str::to_owned),
            lays_out: layout.is_some(),
            direction: layout
                .and_then(|l| l.get("rankDirection"))
                .and_then(Value::as_str)
                .unwrap_or("TopBottom")
                .to_owned(),
            rank_separation: gap("rankSeparation"),
            node_separation: gap("nodeSeparation"),
        }
    }

    /// What's wrong with the view key, if anything.
    pub fn key_problem(&self) -> Option<String> {
        let key = self.key.trim();
        if key.chars().count() > 100 {
            Some("A view key must be 100 characters or fewer.".into())
        } else if !key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            Some("A view key can only have letters, digits, hyphens and underscores.".into())
        } else {
            None
        }
    }

    /// What's wrong with the environment, if anything.
    pub fn environment_problem(&self) -> Option<String> {
        (self.environment.trim().chars().count() > 100)
            .then(|| "An environment must be 100 characters or fewer.".into())
    }

    /// What's wrong with a gap as typed, if anything.
    pub fn gap_problem(&self, typed: &str) -> Option<String> {
        let typed = typed.trim();
        if !self.lays_out || typed.is_empty() {
            return None;
        }
        (!typed
            .parse::<i64>()
            .is_ok_and(|v| (0..=MAX_SEPARATION).contains(&v)))
        .then(|| format!("Enter a whole number from 0 to {MAX_SEPARATION}."))
    }

    /// Whether everything typed is valid, so it can be saved.
    pub fn is_valid(&self) -> bool {
        self.key_problem().is_none()
            && self.environment_problem().is_none()
            && self.gap_problem(&self.rank_separation).is_none()
            && self.gap_problem(&self.node_separation).is_none()
    }

    /// The diagram's own fields with these settings, for a diagram of `subtype` whose elements
    /// have `ids`: each left out when it's blank, or doesn't apply to the sub type.
    pub fn fields(&self, subtype: &str, ids: &[&str]) -> BTreeMap<String, Value> {
        let mut fields = BTreeMap::new();
        if self.compact {
            fields.insert("compact".into(), Value::Bool(true));
        }
        let mut view = Map::new();
        let key = self.key.trim();
        if !key.is_empty() {
            view.insert("key".into(), json!(key));
        }
        let environment = self.environment.trim();
        if subtype == "deployment" && !environment.is_empty() {
            view.insert("environment".into(), json!(environment));
        }
        if let Some(scope) = self
            .scope
            .as_deref()
            .filter(|s| scope_label(subtype).is_some() && ids.contains(s))
        {
            view.insert("scopeId".into(), json!(scope));
        }
        if self.lays_out {
            let mut layout = Map::new();
            layout.insert("rankDirection".into(), json!(self.direction));
            for (key, typed) in [
                ("rankSeparation", &self.rank_separation),
                ("nodeSeparation", &self.node_separation),
            ] {
                if let Ok(value) = typed.trim().parse::<i64>() {
                    layout.insert(key.into(), json!(value));
                }
            }
            view.insert("automaticLayout".into(), Value::Object(layout));
        }
        if !view.is_empty() {
            fields.insert("structurizrView".into(), Value::Object(view));
        }
        fields
    }
}

/// What the view of a diagram of `subtype` is of, named: a system for a context or container
/// view, a container for a component view, and nothing for the others.
fn scope_label(subtype: &str) -> Option<&'static str> {
    match subtype {
        "" | "context" | "container" => Some("System"),
        "component" => Some("Container"),
        _ => None,
    }
}

impl App {
    /// Compact, on a C4 diagram's Appearance tab.
    pub fn compact_field(&mut self, ui: &mut Ui) {
        ui.add_space(14.0);
        field_label(ui, "Compact", false);
        ui.label(
            RichText::new(
                "Leaves out descriptions, and draws names, technologies, and relationships’ text larger, so the diagram reads at a glance.",
            )
            .weak(),
        );
        ui.checkbox(&mut self.form.c4.compact, "Compact");
    }

    /// The Structurizr tab of a C4 diagram's Settings page.
    pub fn structurizr_tab(&mut self, ui: &mut Ui) {
        ui.heading(RichText::new("Structurizr").font(fonts::bold(18.0)));
        ui.label(
            RichText::new(
                "How the diagram is exported as a Structurizr view. Left blank, each is worked out from the diagram.",
            )
            .weak(),
        );
        ui.add_space(8.0);
        form_style(ui);
        let subtype = self.form.subtype.clone().unwrap_or_default();
        let elements: Vec<(String, String)> = self
            .open
            .as_ref()
            .map(|open| {
                let ofs_containers = subtype == "component";
                open.record
                    .content
                    .elements
                    .iter()
                    .filter(|e| {
                        let boundary_type = e.props.get("boundaryType").and_then(Value::as_str);
                        if ofs_containers {
                            e.kind == "container"
                                || (e.kind == "boundary" && boundary_type == Some("container"))
                        } else {
                            e.kind == "system" || (e.kind == "boundary" && boundary_type.is_none())
                        }
                    })
                    .map(|e| (e.id.0.clone(), e.label.clone()))
                    .collect()
            })
            .unwrap_or_default();
        let form = &mut self.form.c4;
        field_label(ui, "View key", false);
        ui.add(egui::TextEdit::singleline(&mut form.key).desired_width(260.0));
        ui.label(
            RichText::new(
                "Letters, digits, hyphens and underscores. A workspace's layout is matched to its views by their keys. Left blank, it's made from the diagram's name.",
            )
            .weak()
            .small(),
        );
        if let Some(problem) = form.key_problem() {
            ui.label(error_text(ui, &problem));
        }
        if subtype == "deployment" {
            ui.add_space(8.0);
            field_label(ui, "Environment", false);
            ui.add(egui::TextEdit::singleline(&mut form.environment).desired_width(260.0));
            ui.label(
                RichText::new("Such as Live. Left blank, it's taken from the diagram's name.")
                    .weak()
                    .small(),
            );
            if let Some(problem) = form.environment_problem() {
                ui.label(error_text(ui, &problem));
            }
        }
        if let Some(label) = scope_label(&subtype) {
            ui.add_space(8.0);
            field_label(ui, label, false);
            let chosen = form
                .scope
                .as_ref()
                .and_then(|id| elements.iter().find(|(e, _)| e == id))
                .map_or("Worked out from its boundaries", |(_, name)| name.as_str());
            egui::ComboBox::from_id_salt("view-scope")
                .width(260.0)
                .selected_text(chosen)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut form.scope, None, "Worked out from its boundaries");
                    for (id, name) in &elements {
                        ui.selectable_value(&mut form.scope, Some(id.clone()), name);
                    }
                });
            ui.label(RichText::new("The element the view is of.").weak().small());
        }
        ui.add_space(12.0);
        field_label(ui, "Automatic layout", false);
        ui.checkbox(
            &mut form.lays_out,
            "Lays itself out in Structurizr, which Auto Arrange here follows",
        );
        if form.lays_out {
            ui.add_space(6.0);
            field_label(ui, "Direction", false);
            let chosen = DIRECTIONS
                .iter()
                .find(|(v, _)| *v == form.direction)
                .map_or("Top to bottom", |(_, l)| l);
            egui::ComboBox::from_id_salt("view-direction")
                .width(260.0)
                .selected_text(chosen)
                .show_ui(ui, |ui| {
                    for (value, label) in DIRECTIONS {
                        ui.selectable_value(&mut form.direction, value.to_owned(), label);
                    }
                });
            for (label, which) in [
                ("Gap between ranks", 0),
                ("Gap between elements in a rank", 1),
            ] {
                ui.add_space(6.0);
                field_label(ui, label, false);
                let typed = if which == 0 {
                    &mut form.rank_separation
                } else {
                    &mut form.node_separation
                };
                ui.add(
                    egui::TextEdit::singleline(typed)
                        .desired_width(120.0)
                        .hint_text("300"),
                );
                let typed = typed.clone();
                if let Some(problem) = form.gap_problem(&typed) {
                    ui.label(error_text(ui, &problem));
                }
            }
        }
    }
}
