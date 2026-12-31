//! The Add diagram and Settings forms, and Settings' tabs.

use std::collections::{BTreeMap, BTreeSet};

use hiero_core::icon_packs::IconPack;
use hiero_core::model::{DiagramId, DiagramTypeId, ElementId, LineWeight};
use hiero_core::stored::{StoredContent, StoredDiagram};
use hiero_core::tags::{DiagramScene, DiagramTag, scene_problem, tag_name_problem};
use serde_json::{Map, Value, json};

/// The most a rank's or a node's gap can be, in Structurizr's pixels.
pub const MAX_SEPARATION: i64 = 2000;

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
pub fn scope_label(subtype: &str) -> Option<&'static str> {
    match subtype {
        "" | "context" | "container" => Some("System"),
        "component" => Some("Container"),
        _ => None,
    }
}

/// The sections of a diagram's Settings page, each a tab in the list on its left.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DetailsTab {
    #[default]
    Details,
    Appearance,
    SubDiagrams,
    Scenes,
    Tags,
    /// Only for C4 diagrams.
    Structurizr,
    About,
}

impl DetailsTab {
    pub const ALL: [Self; 7] = [
        Self::Details,
        Self::Appearance,
        Self::SubDiagrams,
        Self::Scenes,
        Self::Tags,
        Self::Structurizr,
        Self::About,
    ];

    /// Whether a diagram of `diagram_type` has the tab: only a C4 diagram has Structurizr.
    pub fn applies_to(self, diagram_type: DiagramTypeId) -> bool {
        match self {
            Self::Structurizr => diagram_type == DiagramTypeId::C4,
            // What a C4 model shows is in its workspace's views, and its styles on its Styles
            // tab; its Appearance has only Compact and the line thickness.
            Self::Tags | Self::Scenes => diagram_type != DiagramTypeId::C4Model,
            _ => true,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Details => "Details",
            Self::Appearance => "Appearance",
            Self::SubDiagrams => "Sub Diagrams",
            Self::Tags => "Tags",
            Self::Scenes => "Scenes",
            Self::Structurizr => "Structurizr",
            Self::About => "About",
        }
    }
}

/// The Tags and Scenes tabs' draft: the tags and scenes as changed on the Settings page, with
/// their names as typed, applied with the rest by Back; and what's being typed to add one.
#[derive(Debug, Clone, Default)]
pub struct TagsForm {
    pub tags: Vec<DiagramTag>,
    pub scenes: Vec<DiagramScene>,
    /// The name of a tag to add, and what's wrong with it.
    pub new_tag: String,
    pub new_tag_error: Option<String>,
    /// The tag whose deletion is being confirmed.
    pub confirming: Option<String>,
    /// The scene to add: its name and the tags it shows, none for a tag of its own, and
    /// what's wrong with its name.
    pub scene_name: String,
    pub scene_tags: BTreeSet<String>,
    pub scene_name_error: Option<String>,
}

impl TagsForm {
    /// What's wrong with each tag's name as typed, by tag.
    pub fn tag_problems(&self) -> BTreeMap<String, String> {
        self.tags
            .iter()
            .filter_map(|t| {
                tag_name_problem(&t.name, &self.tags, Some(&t.id)).map(|p| (t.id.clone(), p))
            })
            .collect()
    }

    /// What's wrong with each scene as changed in its row, its name's problem and its tags', by
    /// scene.
    pub fn scene_problems(&self) -> BTreeMap<String, (Option<String>, Option<String>)> {
        self.scenes
            .iter()
            .filter_map(|s| {
                scene_problem(&s.name, &s.tags, &self.scenes, Some(&s.id))
                    .map(|p| (s.id.clone(), p))
            })
            .collect()
    }
}

/// A sub diagram removed on the Settings page, deleted when the changes are saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemovedSubDiagram {
    pub id: DiagramId,
    pub name: String,
    /// How many sub diagrams of its own go with it.
    pub sub_diagrams: usize,
}

/// The fields of the Add diagram and Settings forms.
#[derive(Debug, Clone, Default)]
pub struct DetailsForm {
    pub name: String,
    pub diagram_type: Option<DiagramTypeId>,
    pub description: String,
    pub colors: BTreeMap<String, String>,
    /// How thick elements' lines are. Unset while adding a diagram.
    pub line_weight: Option<LineWeight>,
    /// The kind of diagram within its type, such as a C4 diagram's level, by id. Unset means
    /// the type's first, and for a type without sub types.
    pub subtype: Option<String>,
    /// What a diagram added for an element starts with, such as a boundary round it, and the
    /// type that's for: it's used only if the diagram is still of that type.
    pub starting: Option<(DiagramTypeId, StoredContent)>,
    pub tried: bool,
    pub error: Option<String>,
    /// While adding a diagram for an element: the diagram it's in, and the element.
    pub opened_from: Option<(DiagramId, ElementId)>,
    /// Whether the Name field takes focus when it's next shown, as when the Add diagram page
    /// opens.
    pub focus_name: bool,
    /// The Settings section showing.
    pub tab: DetailsTab,
    pub tags: TagsForm,
    /// A C4 diagram's own settings: Compact, and its Structurizr view.
    pub c4: C4Form,
    /// Whether an ArchiMate diagram shows each element's domain letter.
    pub domain_letters: bool,
    /// For a conceptual diagram whose entities have attributes, whether it shows them; None
    /// for any other, which offers no choice.
    pub entity_attributes: Option<bool>,
    /// The icon packs in a physical diagram's palette.
    pub icon_packs: Vec<IconPack>,
    /// The sub diagrams removed, deleted when the diagram's changes are saved.
    pub removed: Vec<RemovedSubDiagram>,
    /// Whether Settings was opened while viewing, to go back to viewing when nothing's changed.
    pub from_viewing: bool,
}
