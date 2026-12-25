//! The app: its pages, the open diagram, autosave, undo and redo, versions, and changes made
//! outside the app.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use hiero_core::export::drawio::Stamp;
use hiero_core::file::{SubDiagram, diagram_with_sub_diagrams_to_zip, file_name};
use hiero_core::history::{DiagramSnapshot, UndoStack};
use hiero_core::model::{
    DiagramId, DiagramTypeId, ElementId, LineWeight, validate_description, validate_name,
};
use hiero_core::stored::{StoredContent, StoredDiagram};
use hiero_core::tags::{
    DiagramScene, DiagramTag, scene_of, scene_problem, tag_name_problem, untag_connections,
    untag_elements,
};
use hiero_editor::theme::Brightness;
use hiero_editor::{DiagramEditor, DiagramRequest};
use hiero_store::locations::Locations;
use hiero_store::{Imported, Record, Status, Store, StoreError, Summary};

use crate::editors::editor_for;
use crate::list_sort::ListSort;
use crate::notifications::Kind;
use crate::worker::{Event, Request, Worker};

/// The file extensions offered when opening or creating a database.
const DATABASE_EXTENSIONS: [&str; 3] = ["sqlite3", "sqlite", "db"];

/// How long typing waits before it's saved.
const TYPING_DELAY: Duration = Duration::from_millis(300);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Page {
    List,
    New,
    Details(DiagramId),
    Editor(DiagramId),
    History(DiagramId),
}

/// What the last action did, shown at the top of the page.
#[derive(Debug, Clone)]
pub struct Outcome {
    pub message: String,
    pub error: bool,
}

impl Outcome {
    pub fn ok(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            error: false,
        }
    }

    pub fn error(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            error: true,
        }
    }
}

/// The diagram being edited.
pub struct OpenDiagram {
    pub record: StoredDiagram,
    pub revision: i64,
    pub editor: Box<dyn DiagramEditor>,
    pub status: Status,
    /// Set while an autosave hasn't been answered.
    pub saving: bool,
    pub save_failed: Option<String>,
    /// Such as "This diagram was changed outside the editor".
    pub notice: Option<(Kind, String)>,
    /// Set once the editor is drawn at the zoom the diagram was last drawn at.
    pub zoom_restored: bool,
    /// While editing: the diagram as it was when editing started, which Cancel puts back.
    pub edit_start: Option<DiagramSnapshot>,
    /// Sub diagrams removed in Settings while editing, deleted when Save keeps the changes and
    /// forgotten on Cancel.
    pub removals: Vec<RemovedSubDiagram>,
    /// While viewing, whether a conceptual diagram's entities' attributes are shown for now,
    /// in place of what the diagram says, from the toolbar. Forgotten when editing starts.
    pub view_attributes: Option<bool>,
}

impl OpenDiagram {
    /// The diagram's settings as the editor draws them: the record's, with the attributes
    /// shown or hidden for now while viewing.
    pub fn shown_settings(&self) -> hiero_core::engine::DiagramSettings {
        let mut settings = self.record.settings();
        if let Some(shown) = self.view_attributes.filter(|_| self.editor.viewing()) {
            if shown {
                settings
                    .fields
                    .insert(SHOW_ENTITY_ATTRIBUTES.into(), serde_json::Value::Bool(true));
            } else {
                settings.fields.remove(SHOW_ENTITY_ATTRIBUTES);
            }
        }
        settings
    }
}

/// A dialog over the page.
pub enum Dialog {
    DeleteDiagram {
        id: DiagramId,
        name: String,
        /// How many sub diagrams, and theirs, go with it.
        sub_diagrams: usize,
    },
    SaveVersion {
        description: String,
        next: i64,
        /// Whether saving it ends editing, as Save does; Cmd+S keeps editing.
        then_view: bool,
    },
    Revert {
        id: DiagramId,
        version: i64,
        unsaved: bool,
        next: i64,
        save_description: String,
        description: String,
    },
    DeleteVersion {
        id: DiagramId,
        version: i64,
    },
    /// How to import a Structurizr workspace.
    StructurizrImport(Box<crate::structurizr_import::StructurizrImportForm>),
    /// The app's version, its settings, and what it keeps, opened from the version.
    About {
        /// Whether the files kept are listed.
        details: bool,
        /// Whether Clear All Data was pressed, so it asks to be sure.
        confirming: bool,
        /// When it opened, for the logo's light, which turns as it opens.
        opened: Option<f64>,
    },
}

/// Why a diagram couldn't be opened.
#[derive(Debug)]
enum OpenError {
    /// The diagram open before couldn't be saved, so it's still open, showing why.
    Unsaved,
    /// The diagram couldn't be read.
    Load(String),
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

/// An ArchiMate diagram's field saying it shows its elements' domain letters.
pub const DOMAIN_LETTERS: &str = "showDomainLetters";
pub use hiero_core::entity_attributes::SHOW_ENTITY_ATTRIBUTES;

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
    /// The sub diagrams removed, deleted when the diagram's changes are saved.
    pub removed: Vec<RemovedSubDiagram>,
    /// Whether Settings was opened while viewing, to go back to viewing when nothing's changed.
    pub from_viewing: bool,
}

/// The database in use and the ones used before it.
pub struct Databases {
    pub path: PathBuf,
    pub locations: Locations,
    /// Unset when `ARCH_HIERO_DB` chose the database, so a test run leaves the user's list alone.
    pub remember: bool,
    /// The undo histories of diagrams in the databases used earlier in this run. Sample diagrams
    /// have the same ids in every database, so each keeps its own.
    undo_elsewhere: HashMap<PathBuf, HashMap<DiagramId, UndoStack<DiagramSnapshot>>>,
}

impl Databases {
    pub fn new(path: PathBuf, locations: Locations, remember: bool) -> Self {
        Self {
            path,
            locations,
            remember,
            undo_elsewhere: HashMap::new(),
        }
    }
}

pub struct App {
    pub store: Store,
    pub worker: Worker,
    pub page: Page,
    pub back: Vec<Page>,
    pub list: Vec<Summary>,
    /// How the list is sorted, after a column's header is clicked; unset, it's by name.
    pub list_sort: Option<ListSort>,
    pub outcome: Option<Outcome>,
    /// The toasts showing, which outcomes, notices, and failed saves are shown as.
    pub toasts: crate::notifications::Notifications,
    /// The toast saying the open diagram's last change couldn't be saved, while it shows.
    save_failed_toast: Option<u64>,
    pub open: Option<OpenDiagram>,
    /// Each diagram's undo history, for as long as the app runs.
    pub undo: HashMap<DiagramId, UndoStack<DiagramSnapshot>>,
    pub dialog: Option<Dialog>,
    pub form: DetailsForm,
    pub save_due: Option<Instant>,
    pub theme: egui::ThemePreference,
    /// How much lighter or darker than designed the accent and the text are, in each theme, the
    /// prototype's foreground brightness. Kept with the theme.
    pub accent_brightness: Brightness,
    /// How much lighter or darker than designed the backgrounds are, in each theme.
    pub background_brightness: Brightness,
    /// The type a new diagram starts as: the type of the last diagram added, or else the first
    /// offered. Kept with the theme.
    pub new_type: DiagramTypeId,
    pub databases: Databases,
    /// Whether each diagram was last viewed rather than edited, to open it the same way when
    /// going back to it.
    pub viewed: HashMap<DiagramId, bool>,
    /// The diagrams whose sub diagrams the list shows.
    pub expanded: BTreeSet<DiagramId>,
}

impl App {
    pub fn new(
        store: Store,
        worker: Worker,
        theme: egui::ThemePreference,
        new_type: DiagramTypeId,
        databases: Databases,
    ) -> Self {
        let mut app = Self {
            store,
            worker,
            page: Page::List,
            back: Vec::new(),
            list: Vec::new(),
            list_sort: None,
            outcome: None,
            toasts: crate::notifications::Notifications::default(),
            save_failed_toast: None,
            open: None,
            undo: HashMap::new(),
            dialog: None,
            form: DetailsForm::default(),
            save_due: None,
            theme,
            accent_brightness: Brightness::default(),
            background_brightness: Brightness::default(),
            new_type,
            databases,
            viewed: HashMap::new(),
            expanded: BTreeSet::new(),
        };
        app.refresh_list();
        app
    }

    pub fn refresh_list(&mut self) {
        match self.store.list() {
            Ok(list) => {
                self.list = list;
                self.share_diagram_names();
            }
            Err(e) => {
                self.outcome = Some(Outcome::error(format!(
                    "The diagrams couldn't be loaded. {e}"
                )));
            }
        }
    }

    pub fn go(&mut self, page: Page) {
        if self.page != page {
            self.back.push(self.page.clone());
            self.page = page;
        }
    }

    /// Tells the open diagram's editor the names of the diagrams there are, for the elements
    /// that open one.
    fn share_diagram_names(&mut self) {
        if let Some(open) = &mut self.open {
            // Not the open one: an element can't open the diagram it's in.
            let names = self
                .list
                .iter()
                .filter(|s| s.meta.id != open.record.meta.id)
                .map(|s| (s.meta.id.clone(), s.meta.name.clone()))
                .collect();
            open.editor.set_diagram_names(names);
        }
    }

    /// Goes back to the diagram at `index` in the back list, as a step in the path to the open
    /// diagram (see `trail`), leaving the pages after it behind.
    pub fn go_back_to(&mut self, index: usize) {
        self.back.truncate(index + 1);
        self.go_back();
    }

    pub fn go_back(&mut self) {
        let target = self.back.pop().unwrap_or(Page::List);
        // Going back to a diagram another was opened from opens it again, as it was.
        if let Page::Editor(id) = &target
            && self.open.as_ref().is_none_or(|o| o.record.meta.id != *id)
        {
            let viewing = self.viewed.get(id).copied().unwrap_or(true);
            match self.load_open(id, viewing) {
                Ok(()) => {}
                // The diagram being left couldn't be saved: stay on it, showing why.
                Err(OpenError::Unsaved) => {
                    self.back.push(target);
                    return;
                }
                Err(OpenError::Load(e)) => {
                    self.outcome = Some(Outcome::error(e));
                    self.page = Page::List;
                    self.back.clear();
                    self.flush_save();
                    self.refresh_list();
                    return;
                }
            }
        }
        self.page = target;
        if self.page == Page::List {
            self.back.clear();
            self.flush_save();
            self.refresh_list();
        }
    }
}

impl App {
    /// Exports a C4 model: as SVG, the view showing; as draw.io, every view, a page each; as
    /// Structurizr DSL or JSON, its workspace, as its DSL and JSON tabs show it.
    fn export_model(
        &mut self,
        diagram: &StoredDiagram,
        name: &str,
        version: Option<i64>,
        format: ExportFormat,
    ) {
        use hiero_registry::c4_model::{model_drawio, model_dsl, source_workspace, workspace_of};
        let workspace = source_workspace(
            &workspace_of(diagram),
            &diagram.meta.name,
            diagram.meta.description.as_deref(),
        );
        let result: Result<(String, Vec<u8>, Vec<String>), String> = match format {
            ExportFormat::Svg => {
                // The view showing, when it's the current model's; else its context.
                let showing = (version.is_none())
                    .then(|| {
                        self.open
                            .as_mut()
                            .filter(|o| o.record.meta.id == diagram.meta.id)
                            .and_then(|o| o.editor.as_any_mut())
                            .and_then(|a| a.downcast_mut::<crate::c4_model::ModelEditor>())
                            .and_then(|m| m.drawn().map(|d| d.diagram.clone()))
                    })
                    .flatten();
                let drawn = showing.or_else(|| {
                    let choice = hiero_core::structurizr::model::views::all_views(&workspace)
                        .into_iter()
                        .next()?;
                    hiero_registry::c4_model::model_view(
                        &workspace,
                        &choice,
                        &diagram.meta.updated_at,
                    )
                    .map(|d| d.diagram)
                });
                match drawn {
                    Some(view) => hiero_registry::ops(DiagramTypeId::C4)
                        .to_svg(&view, None)
                        .map(|svg| (view.meta.name.clone(), svg.into_bytes(), Vec::new()))
                        .map_err(|e| e.0),
                    None => Err("The model has no views to export yet.".to_owned()),
                }
            }
            ExportFormat::Drawio => model_drawio(&workspace, &diagram.meta.updated_at)
                .map(|file| (name.to_owned(), file.into_bytes(), Vec::new()))
                .map_err(|e| e.0),
            ExportFormat::StructurizrDsl => {
                let (dsl, warnings) = model_dsl(&workspace);
                Ok((name.to_owned(), dsl.into_bytes(), warnings))
            }
            ExportFormat::StructurizrJson => Ok((
                name.to_owned(),
                hiero_core::structurizr::write_workspace_json(&workspace).into_bytes(),
                Vec::new(),
            )),
            ExportFormat::Zip | ExportFormat::SequenceDsl => return,
        };
        match result {
            Ok((file, bytes, report)) => {
                self.save_file(&file, format.extension(), &bytes);
                if !report.is_empty()
                    && let Some(Outcome { message, .. }) = self.outcome.as_mut()
                    && message.starts_with("Saved ")
                {
                    message.push_str(&not_as_drawn(report.len()));
                }
            }
            Err(e) => {
                self.outcome = Some(Outcome::error(format!(
                    "The model couldn't be exported. {e}"
                )));
            }
        }
    }

    /// Saves each of the open C4 model's views, as it's drawn now, as a C4 diagram of its own,
    /// in a tree of sub diagrams under the model, its context view at the top.
    pub fn take_snapshot(&mut self) {
        let Some(open) = &self.open else {
            return;
        };
        let model = open.record.meta.id.clone();
        let workspace = hiero_registry::c4_model::workspace_of(&open.record);
        let name = open.record.meta.name.clone();
        let now = hiero_core::model::now_rfc3339();
        let today = jiff::Zoned::now().strftime("%Y-%m-%d").to_string();
        let Some(snapshot) =
            hiero_registry::c4_model::model_snapshot(&workspace, &name, &now, &today, &mut || {
                DiagramId::new_v4().0
            })
        else {
            self.outcome = Some(Outcome::error(
                "The model has no views to take a snapshot of yet.",
            ));
            return;
        };
        let mut made = 0;
        let mut first = None;
        let parents = std::iter::once((snapshot.diagram.clone(), model)).chain(
            snapshot
                .sub_diagrams
                .iter()
                .map(|s| (s.diagram.clone(), s.parent.clone())),
        );
        for (diagram, parent) in parents {
            let (reply, answer) = std::sync::mpsc::channel();
            self.worker.send(Request::Create {
                diagram,
                parent: Some(parent),
                reply,
            });
            match answer.recv() {
                Ok(Ok(record)) => {
                    made += 1;
                    first.get_or_insert(record.diagram.meta.name.clone());
                }
                Ok(Err(e)) => {
                    self.outcome = Some(Outcome::error(format!(
                        "The snapshot couldn't be saved. {e}"
                    )));
                    return;
                }
                Err(_) => return,
            }
        }
        self.outcome = Some(Outcome::ok(format!(
            "Saved “{}”, with {} sub diagrams, under the model.",
            first.unwrap_or_default(),
            made - 1
        )));
    }

    /// The stamp for the legend of an export of a diagram as it is now: today, and the
    /// version it matches or follows.
    fn export_stamp(&self, id: &DiagramId) -> Stamp {
        let status = match self.open.as_ref().filter(|o| o.record.meta.id == *id) {
            Some(open) => Some(open.status),
            None => self.store.status(id).ok(),
        };
        Stamp::today(status.map_or_else(|| "Draft".into(), Status::version_text))
    }

    /// The sub diagrams in `tree` as they are now, each under its parent, with links to
    /// diagrams that are gone left out.
    fn sub_diagrams_to_export(
        &self,
        tree: &[(DiagramId, DiagramId)],
    ) -> Result<Vec<SubDiagram>, String> {
        tree.iter()
            .filter_map(|(id, parent)| Some((self.current(id)?, parent)))
            .map(|(mut diagram, parent)| {
                self.store
                    .drop_dead_links(&mut diagram.content)
                    .map_err(|e| e.to_string())?;
                Ok(SubDiagram {
                    parent: parent.clone(),
                    diagram,
                })
            })
            .collect()
    }
}

/// What importing a file did, such as "Imported “Shop” from shop.zip as a new diagram, with
/// 2 sub diagrams."
fn import_message(first: &Imported, sub_diagrams: usize, file: &str) -> String {
    let name = &first.record.diagram.meta.name;
    let with = match sub_diagrams {
        0 => String::new(),
        1 => ", with its sub diagram".to_owned(),
        n => format!(", with its {n} sub diagrams"),
    };
    if first.replaced {
        format!("Updated “{name}” from {file}{with}.")
    } else {
        format!("Imported “{name}” from {file} as a new diagram{with}.")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Zip,
    Svg,
    Drawio,
    /// A C4 diagram and its sub diagrams, or a C4 model, as Structurizr DSL.
    StructurizrDsl,
    /// A C4 diagram and its sub diagrams, or a C4 model, as a Structurizr `workspace.json`,
    /// which holds where each element is.
    StructurizrJson,
    /// A sequence diagram in js-sequence-diagrams DSL.
    SequenceDsl,
}

/// How many things a Structurizr export couldn't hold as they're drawn, said after where it was
/// saved.
fn not_as_drawn(count: usize) -> String {
    if count == 1 {
        " 1 thing wasn’t exported as drawn.".to_owned()
    } else {
        format!(" {count} things weren’t exported as drawn.")
    }
}

impl ExportFormat {
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Zip => "zip",
            Self::StructurizrDsl => "dsl",
            Self::StructurizrJson => "json",
            Self::Svg => "svg",
            Self::Drawio => "drawio",
            Self::SequenceDsl => "txt",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Zip => "Diagram file (.zip)",
            Self::Svg => "SVG image (.svg)",
            Self::Drawio => "draw.io file (.drawio)",
            Self::StructurizrDsl => "Structurizr DSL (.dsl)",
            Self::StructurizrJson => "Structurizr workspace (.json)",
            Self::SequenceDsl => "js-sequence-diagrams DSL (.txt)",
        }
    }
}

/// Whether `record` is a conceptual diagram with an entity that has attributes.
pub fn has_entity_attributes(record: &StoredDiagram) -> bool {
    record.meta.diagram_type == DiagramTypeId::Conceptual
        && record.content.elements.iter().any(|e| {
            e.kind == "entity"
                && e.props
                    .get("attributes")
                    .and_then(serde_json::Value::as_array)
                    .is_some_and(|a| !a.is_empty())
        })
}

/// Whether `open`'s entities' attributes are drawn, while it's a conceptual diagram with
/// some; None otherwise.
pub fn shown_entity_attributes(open: &OpenDiagram) -> Option<bool> {
    has_entity_attributes(&open.record).then(|| open.shown_settings().flag(SHOW_ENTITY_ATTRIBUTES))
}

/// What the toolbar offers of `record`'s own look while nothing is selected: its line
/// thickness, a C4 model's from its workspace, and a conceptual diagram's every colour; and
/// `entity_attributes`, whether its entities' attributes are shown (see
/// [`shown_entity_attributes`]).
pub fn diagram_look(
    record: &StoredDiagram,
    entity_attributes: Option<bool>,
) -> crate::format_bar::DiagramLook {
    let line_weight = if record.meta.diagram_type == DiagramTypeId::C4Model {
        let workspace = hiero_registry::c4_model::workspace_of(record);
        hiero_core::structurizr::model::display::display_of(&workspace).line_weight
    } else {
        record.line_weight()
    };
    crate::format_bar::DiagramLook {
        line_weight,
        colors: (record.meta.diagram_type == DiagramTypeId::Conceptual)
            .then(|| hiero_core::color_schemes::colors_with(&record.colors)),
        domain_letters: (record.meta.diagram_type == DiagramTypeId::Archimate)
            .then(|| record.fields.get(DOMAIN_LETTERS) == Some(&serde_json::Value::Bool(true))),
        entity_attributes,
    }
}

mod databases;
mod diagrams;
mod exports;
mod opening;
mod versions;

#[cfg(test)]
mod tests;
