//! The Add diagram and Settings forms, and Settings' tabs.

use std::collections::{BTreeMap, BTreeSet};

use hiero_core::icon_packs::IconPack;
use hiero_core::model::{DiagramId, DiagramTypeId, ElementId, LineWeight};
use hiero_core::stored::StoredContent;
use hiero_core::tags::{DiagramScene, DiagramTag, scene_problem, tag_name_problem};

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
    pub c4: crate::structurizr_tab::C4Form,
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
