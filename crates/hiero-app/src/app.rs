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

    // Opening and saving

    /// Opens a diagram in the editor, to view or to edit, keeping its undo history from
    /// earlier in the session.
    pub fn open_diagram(&mut self, id: &DiagramId, viewing: bool) {
        match self.load_open(id, viewing) {
            Ok(()) => self.go(Page::Editor(id.clone())),
            // The diagram open before couldn't be saved: show it, with why.
            Err(OpenError::Unsaved) => {
                if let Some(open) = &self.open {
                    let id = open.record.meta.id.clone();
                    self.go(Page::Editor(id));
                }
            }
            Err(OpenError::Load(e)) => self.outcome = Some(Outcome::error(e)),
        }
    }

    /// Makes `id` the open diagram, to view or to edit, saving the one open before. If that
    /// one can't be saved, it stays open, showing why.
    fn load_open(&mut self, id: &DiagramId, viewing: bool) -> Result<(), OpenError> {
        if let Some(open) = self.open.as_mut().filter(|o| o.record.meta.id == *id) {
            open.editor.set_viewing(viewing);
            return Ok(());
        }
        if !self.save_before_leaving() {
            return Err(OpenError::Unsaved);
        }
        let mut open = self.load(id).map_err(OpenError::Load)?;
        open.editor.set_viewing(viewing);
        if let Some(before) = &self.open {
            self.viewed
                .insert(before.record.meta.id.clone(), before.editor.viewing());
        }
        self.worker.send(Request::Reloaded {
            id: id.clone(),
            revision: open.revision,
        });
        self.open = Some(open);
        self.share_diagram_names();
        Ok(())
    }

    /// Saves the open diagram and waits for the answer, before another diagram takes its
    /// place: once it's gone, a conflict or failure couldn't be shown with it. Returns whether
    /// it's saved; if not, it's left showing why, as an autosave would.
    fn save_before_leaving(&mut self) -> bool {
        let due = self.save_due.take().is_some();
        let Some(open) = &mut self.open else {
            return true;
        };
        if !due && !open.saving {
            return true;
        }
        let diagram = open.record.clone();
        let expected = open.revision;
        match self.worker.call(|reply| Request::SaveNow {
            diagram,
            expected,
            reply,
        }) {
            Ok(record) => {
                open.revision = record.revision;
                open.saving = false;
                open.save_failed = None;
                true
            }
            Err(StoreError::Conflict) => {
                let id = open.record.meta.id.clone();
                self.conflict(&id);
                false
            }
            Err(e) => {
                open.saving = false;
                open.save_failed = Some(e.to_string());
                false
            }
        }
    }

    /// Does what the open diagram's editor asked: opens the diagram an element opens, or
    /// starts adding one for an element.
    pub fn editor_request(&mut self) {
        let Some(open) = &mut self.open else {
            return;
        };
        let Some(request) = open.editor.take_request() else {
            return;
        };
        let from = open.record.meta.id.clone();
        let diagram_type = open.record.meta.diagram_type;
        match request {
            DiagramRequest::Open { diagram, viewing } => self.open_diagram(&diagram, viewing),
            DiagramRequest::EditTags => {
                self.start_details();
                self.form.tab = DetailsTab::Tags;
            }
            DiagramRequest::Add { element, name } => {
                // A sub diagram starts as the same type as the diagram it's in. Its type may
                // say what it starts as for this element, such as a C4 container diagram with a
                // boundary round a system; otherwise it's one level more detailed, where the
                // type has levels.
                let start = open
                    .editor
                    .content()
                    .elements
                    .iter()
                    .find(|e| e.id == element)
                    .and_then(|e| hiero_registry::ops(diagram_type).sub_diagram_start(e));
                let subtypes = diagram_type.subtypes();
                let current = subtypes
                    .iter()
                    .position(|s| s.id == open.record.subtype())
                    .unwrap_or_default();
                let subtype = match &start {
                    Some(start) => Some(start.subtype.to_owned()),
                    None => subtypes
                        .get(current + 1)
                        .or_else(|| subtypes.get(current))
                        .map(|s| s.id.to_owned()),
                };
                self.form = DetailsForm {
                    name,
                    diagram_type: Some(diagram_type),
                    subtype,
                    starting: start.map(|s| (diagram_type, s.content)),
                    opened_from: Some((from, element)),
                    focus_name: true,
                    ..DetailsForm::default()
                };
                self.go(Page::New);
            }
        }
    }

    /// Asks before deleting a diagram, with its sub diagrams and theirs.
    pub fn ask_delete(&mut self, id: &DiagramId) {
        let name = self
            .list
            .iter()
            .find(|s| s.meta.id == *id)
            .map_or_else(|| id.to_string(), |s| s.meta.name.clone());
        let sub_diagrams = self.store.sub_diagrams(id).map_or(0, |s| s.len());
        self.dialog = Some(Dialog::DeleteDiagram {
            id: id.clone(),
            name,
            sub_diagrams,
        });
    }

    fn load(&self, id: &DiagramId) -> Result<OpenDiagram, String> {
        let record = self
            .store
            .get(id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| StoreError::NotFound.to_string())?;
        let editor = editor_for(&record.diagram)
            .map_err(|e| format!("The diagram couldn't be opened. {e}"))?;
        let status = self.store.status(id).map_err(|e| e.to_string())?;
        Ok(OpenDiagram {
            record: record.diagram,
            revision: record.revision,
            editor,
            status,
            saving: false,
            save_failed: None,
            notice: None,
            zoom_restored: false,
            edit_start: None,
            removals: Vec::new(),
            view_attributes: None,
        })
    }

    pub fn undo_stack(&mut self, id: &DiagramId) -> &mut UndoStack<DiagramSnapshot> {
        self.undo.entry(id.clone()).or_default()
    }

    /// Takes the editor's changes: each goes on the undo history, and the content is saved.
    pub fn collect_changes(&mut self) {
        let Some(open) = &mut self.open else {
            return;
        };
        if let Some(notice) = open.editor.take_notice() {
            open.notice = Some((Kind::Warning, notice));
        }
        let renamed = open.editor.take_name();
        let details = open.editor.take_details();
        let changes = open.editor.take_changes();
        if changes.is_empty() && renamed.is_none() && details.is_none() {
            return;
        }
        let id = open.record.meta.id.clone();
        let mut typing = false;
        let mut befores = Vec::new();
        // The name and description typed in the properties: typing in either is one step.
        if let Some(details) = &details {
            typing = true;
            befores.push((
                DiagramSnapshot::of(&open.record),
                Some(details.group.clone()),
            ));
        }
        // A new name alone is a step of its own.
        if changes.is_empty() && details.is_none() {
            befores.push((DiagramSnapshot::of(&open.record), None));
        }
        for change in changes {
            let mut snapshot = DiagramSnapshot::of(&open.record);
            snapshot.content = change.before;
            if let Some(fields) = change.fields {
                snapshot.fields = fields;
            }
            typing |= change.group.is_some();
            befores.push((snapshot, change.group));
            // The record's content moves on after each.
        }
        open.record.content = open.editor.content();
        if let Some(fields) = open.editor.fields() {
            open.record.fields = fields;
        }
        if let Some(details) = details {
            open.record.meta.name = details.name;
            open.record.meta.description = details.description;
        }
        if let Some(name) = renamed {
            open.record.meta.name = name;
            open.editor.set_meta(
                &open.record.meta.name,
                open.record.meta.description.as_deref(),
            );
        }
        open.notice = None;
        let stack = self.undo.entry(id).or_default();
        for (snapshot, group) in befores {
            match group {
                Some(g) => stack.push_keyed(snapshot, Some(g)),
                None => {
                    stack.break_group();
                    stack.push(snapshot);
                }
            }
        }
        let due = Instant::now() + if typing { TYPING_DELAY } else { Duration::ZERO };
        self.save_due = Some(self.save_due.map_or(due, |d| d.min(due)));
    }

    /// Saves the open diagram if it's due.
    pub fn save_if_due(&mut self) {
        if self.save_due.is_some_and(|due| Instant::now() >= due) {
            self.flush_save();
        }
    }

    /// Saves the open diagram now if there's anything waiting.
    pub fn flush_save(&mut self) {
        if self.save_due.take().is_none() {
            return;
        }
        if let Some(open) = &mut self.open {
            open.saving = true;
            self.worker.send(Request::Save {
                diagram: open.record.clone(),
                expected: open.revision,
            });
        }
    }

    /// Puts `snapshot` into the open diagram, as undo, redo, and outside changes do.
    fn show_snapshot(&mut self, snapshot: &DiagramSnapshot) {
        let Some(open) = &mut self.open else {
            return;
        };
        snapshot.apply_to(&mut open.record);
        if let Err(e) = open.editor.replace_content(&open.record.content) {
            open.save_failed = Some(e.to_string());
        }
        open.editor.set_colors(&open.record.colors);
        open.editor.set_line_weight(open.record.line_weight());
        open.editor.set_settings(open.shown_settings());
        open.editor.set_tags(&open.record.tags, &open.record.scenes);
        open.editor.set_fields(&open.record.fields);
        open.editor.set_meta(
            &open.record.meta.name,
            open.record.meta.description.as_deref(),
        );
    }

    /// Shows what's happened as toasts: the outcome of what was done, a notice about the open
    /// diagram, and while its changes can't be saved, an error, closed once one is.
    pub fn post_messages(&mut self) {
        if let Some(outcome) = self.outcome.take() {
            if outcome.error {
                self.toasts.error(outcome.message);
            } else {
                self.toasts.info(outcome.message);
            }
        }
        let Some(open) = &mut self.open else {
            if let Some(id) = self.save_failed_toast.take() {
                self.toasts.dismiss(id);
            }
            return;
        };
        if let Some((kind, notice)) = open.notice.take() {
            self.toasts.show(kind, notice);
        }
        match (&open.save_failed, self.save_failed_toast) {
            (Some(message), None) => {
                self.save_failed_toast = Some(self.toasts.error(format!(
                    "Your last change couldn't be saved. Make another change to try again. ({message})"
                )));
            }
            (None, Some(id)) => {
                self.toasts.dismiss(id);
                self.save_failed_toast = None;
            }
            // Closed by hand while it still fails: shown again with the next failure.
            (Some(_), Some(id)) if !self.toasts.showing(id) => {}
            _ => {}
        }
    }

    /// Starts editing the open diagram, remembering it as it is for Cancel.
    pub fn start_editing(&mut self) {
        if let Some(open) = &mut self.open {
            open.edit_start = Some(DiagramSnapshot::of(&open.record));
            open.editor.set_viewing(false);
        }
    }

    /// Notes the diagram as it is when editing starts, however it starts, such as on a new
    /// diagram opened for editing; and forgets it while viewing.
    pub fn track_editing(&mut self) {
        if let Some(open) = &mut self.open {
            if open.editor.viewing() {
                open.edit_start = None;
            } else {
                if open.edit_start.is_none() {
                    open.edit_start = Some(DiagramSnapshot::of(&open.record));
                }
                // Attributes shown or hidden while viewing are only for then.
                if open.view_attributes.take().is_some() {
                    open.editor.set_settings(open.record.settings());
                }
            }
        }
    }

    /// Ends editing, keeping the changes. Every change is saved as it's made; this records
    /// them as a version too, asking for its description, unless nothing has changed since
    /// editing started. (The version status can lag the last change, until its autosave is
    /// answered, so it isn't asked.)
    pub fn save_editing(&mut self) {
        if !self.apply_typed() {
            return;
        }
        self.flush_save();
        let Some(open) = &mut self.open else {
            return;
        };
        let unchanged = open.edit_start.as_ref() == Some(&DiagramSnapshot::of(&open.record));
        if unchanged {
            if self.delete_removals()
                && let Some(open) = &mut self.open
            {
                open.edit_start = None;
                open.editor.set_viewing(true);
            }
            return;
        }
        let id = open.record.meta.id.clone();
        let next = self.next_version(&id);
        self.dialog = Some(Dialog::SaveVersion {
            description: String::new(),
            next,
            then_view: true,
        });
    }

    /// Applies what's typed in the open diagram's editor and not yet applied, such as a
    /// sequence diagram's DSL, taking it as a change; false when it can't be.
    pub fn apply_typed(&mut self) -> bool {
        let applied = self.open.as_mut().is_none_or(|o| o.editor.apply_typed());
        if applied {
            self.collect_changes();
        }
        applied
    }

    /// Ends editing, keeping the changes without recording a version: they're saved, as every
    /// change is, and the diagram stays a Draft until a version is saved.
    pub fn save_as_draft(&mut self) {
        self.flush_save();
        if self.delete_removals()
            && let Some(open) = &mut self.open
        {
            open.edit_start = None;
            open.editor.set_viewing(true);
        }
    }

    /// Ends editing, putting the diagram back as it was when editing started, as one step Undo
    /// takes back.
    pub fn cancel_editing(&mut self) {
        let Some(open) = &mut self.open else {
            return;
        };
        let start = open.edit_start.take();
        open.removals.clear();
        let current = DiagramSnapshot::of(&open.record);
        open.editor.set_viewing(true);
        let Some(start) = start.filter(|s| *s != current) else {
            return;
        };
        let id = open.record.meta.id.clone();
        let stack = self.undo_stack(&id);
        stack.break_group();
        stack.push(current);
        self.show_snapshot(&start);
        self.save_due = Some(Instant::now());
        if let Some(open) = &mut self.open {
            open.editor
                .set_announcement("The changes were undone.".into());
        }
    }

    /// Records a version from the Save prompt, and when it came from Save, ends editing, unless
    /// the version couldn't be saved.
    pub fn save_version_then(&mut self, description: &str, then_view: bool) {
        self.save_version(description);
        if self.open.as_ref().is_some_and(|o| o.save_failed.is_some()) || !self.delete_removals() {
            return;
        }
        if then_view && let Some(open) = &mut self.open {
            open.edit_start = None;
            open.editor.set_viewing(true);
        }
    }

    pub fn undo(&mut self) {
        self.step(true);
    }

    pub fn redo(&mut self) {
        self.step(false);
    }

    fn step(&mut self, back: bool) {
        let Some(open) = &self.open else {
            return;
        };
        let id = open.record.meta.id.clone();
        let current = DiagramSnapshot::of(&open.record);
        let stack = self.undo.entry(id).or_default();
        let next = if back {
            stack.undo(current)
        } else {
            stack.redo(current)
        };
        if let Some(snapshot) = next {
            self.show_snapshot(&snapshot);
            if let Some(open) = &mut self.open {
                open.editor.set_announcement(if back {
                    "Undone.".into()
                } else {
                    "Redone.".into()
                });
            }
            self.save_due = Some(Instant::now());
        }
    }

    pub fn can_undo(&self) -> bool {
        self.open
            .as_ref()
            .and_then(|o| self.undo.get(&o.record.meta.id))
            .is_some_and(UndoStack::can_undo)
    }

    pub fn can_redo(&self) -> bool {
        self.open
            .as_ref()
            .and_then(|o| self.undo.get(&o.record.meta.id))
            .is_some_and(UndoStack::can_redo)
    }

    /// Handles what the store thread says.
    pub fn handle_events(&mut self) {
        while let Ok(event) = self.worker.events.try_recv() {
            match event {
                Event::Saved { id, revision } => {
                    if let Some(open) = self.open.as_mut().filter(|o| o.record.meta.id == id) {
                        open.revision = revision;
                        open.saving = false;
                        open.save_failed = None;
                        if let Ok(status) = self.store.status(&id) {
                            open.status = status;
                        }
                    }
                }
                Event::SaveFailed { id, message } => {
                    if let Some(open) = self.open.as_mut().filter(|o| o.record.meta.id == id) {
                        open.saving = false;
                        open.save_failed = Some(message);
                    }
                }
                Event::Conflict { id } => self.conflict(&id),
                Event::External => {
                    self.refresh_list();
                    self.reload_if_changed();
                }
            }
        }
    }

    /// Our save was overtaken by a change made elsewhere: show theirs, and keep ours on Redo.
    fn conflict(&mut self, id: &DiagramId) {
        let Some(open) = self.open.as_ref().filter(|o| o.record.meta.id == *id) else {
            return;
        };
        let mine = DiagramSnapshot::of(&open.record);
        let Ok(Some(record)) = self.store.get(id) else {
            return;
        };
        self.undo_stack(id).push_redo(mine);
        self.accept_external(record, Kind::Warning, "This diagram was changed outside the editor, so it was reloaded. Your last change is on Redo.");
    }

    /// Shows a change made outside the app, as one undo step.
    fn reload_if_changed(&mut self) {
        let Some(open) = &self.open else {
            return;
        };
        let id = open.record.meta.id.clone();
        if open.saving || self.save_due.is_some() {
            return;
        }
        match self.store.get(&id) {
            Ok(Some(record)) if record.revision != open.revision => {
                let before = DiagramSnapshot::of(&open.record);
                let stack = self.undo_stack(&id);
                stack.break_group();
                stack.push(before);
                self.accept_external(record, Kind::Info, "This diagram was changed outside the editor, such as by an agent. Undo takes the change back out.");
                if let Some(open) = &mut self.open {
                    open.editor
                        .set_announcement("Changes from an agent.".into());
                }
            }
            Ok(None) => {
                self.open = None;
                self.page = Page::List;
                self.outcome = Some(Outcome::error(
                    "The diagram was deleted outside the editor.",
                ));
            }
            _ => {}
        }
    }

    fn accept_external(&mut self, record: Record, kind: Kind, notice: &str) {
        let id = record.diagram.meta.id.clone();
        self.show_snapshot(&DiagramSnapshot::of(&record.diagram));
        if let Some(open) = &mut self.open {
            open.record.meta = record.diagram.meta.clone();
            open.revision = record.revision;
            open.saving = false;
            open.notice = Some((kind, notice.to_owned())).filter(|(_, n)| !n.is_empty());
            if let Ok(status) = self.store.status(&id) {
                open.status = status;
            }
        }
        self.worker.send(Request::Reloaded {
            id,
            revision: record.revision,
        });
    }

    // Diagrams

    pub fn create(&mut self) {
        let form = self.form.clone();
        let Some(diagram_type) = form.diagram_type else {
            return;
        };
        let mut diagram =
            hiero_registry::new_diagram(diagram_type, &form.name, Some(form.description.clone()));
        if let Some(subtype) = &form.subtype {
            diagram.set_subtype(subtype);
        }
        if let Some((for_type, content)) = &form.starting
            && Some(*for_type) == form.diagram_type
        {
            diagram.content = content.clone();
        }
        // A diagram added for an element is a sub diagram of the element's diagram.
        let parent = form.opened_from.as_ref().map(|(from, _)| from.clone());
        match self.worker.call(|reply| Request::Create {
            diagram,
            parent,
            reply,
        }) {
            Ok(record) => {
                // The next diagram added starts as this type.
                self.new_type = diagram_type;
                let id = record.diagram.meta.id;
                let mut unlinked = false;
                match form.opened_from {
                    // The element it's for opens it, and Back goes back to the element's
                    // diagram.
                    Some((from, element)) => {
                        // The element may have gone while the form was open, such as by an agent.
                        unlinked = !self
                            .open
                            .as_mut()
                            .filter(|o| o.record.meta.id == from)
                            .is_some_and(|o| o.editor.link_diagram(&element, Some(id.clone())));
                        // Opening the new diagram saves this one first.
                        self.collect_changes();
                        self.page = self.back.pop().unwrap_or(Page::List);
                    }
                    None => {
                        self.back.clear();
                        self.page = Page::List;
                    }
                }
                self.refresh_list();
                self.open_diagram(&id, false);
                if unlinked
                    && let Some(open) = self.open.as_mut().filter(|o| o.record.meta.id == id)
                {
                    open.notice = Some((
                        Kind::Warning,
                        "The element this diagram was for is gone, so nothing opens it.".into(),
                    ));
                }
            }
            Err(e) => self.form.error = Some(format!("The diagram couldn't be saved. {e}")),
        }
    }

    /// The open diagram with the Settings page's changes: its details, appearance, tags, and
    /// scenes as they are there, and its elements taken out of the tags deleted there.
    pub fn settings_applied(&self) -> Option<StoredDiagram> {
        let form = &self.form;
        let open = self.open.as_ref()?;
        let mut record = open.record.clone();
        let ops = hiero_registry::ops(record.meta.diagram_type);
        record.meta.name = form.name.trim().to_owned();
        record.meta.description =
            Some(form.description.trim().to_owned()).filter(|d| !d.is_empty());
        record.colors = ops.normalize_colors(&form.colors);
        if let Some(weight) = form.line_weight
            && record.meta.diagram_type != DiagramTypeId::C4Model
        {
            record.set_line_weight(weight);
        }
        // A C4 model's Compact and line thickness are kept in its workspace.
        if record.meta.diagram_type == DiagramTypeId::C4Model {
            use hiero_core::structurizr::model::display::{ModelDisplay, with_display};
            use hiero_core::structurizr::model::{WORKSPACE_FIELD, to_stored};
            let workspace = hiero_registry::c4_model::workspace_of(&record);
            let display = ModelDisplay {
                compact: form.c4.compact,
                line_weight: form
                    .line_weight
                    .unwrap_or(hiero_core::model::LineWeight::Medium),
            };
            let next = with_display(&workspace, display);
            if next != workspace {
                record
                    .fields
                    .insert(WORKSPACE_FIELD.to_owned(), to_stored(&next));
            }
        }
        if let Some(subtype) = &form.subtype {
            record.set_subtype(subtype);
        }
        // A C4 diagram's own settings, from Appearance and the Structurizr tab.
        if record.meta.diagram_type == DiagramTypeId::C4 {
            let ids: Vec<&str> = record
                .content
                .elements
                .iter()
                .map(|e| e.id.0.as_str())
                .collect();
            let fields = form.c4.fields(record.subtype(), &ids);
            record.fields = fields;
        }
        if let Some(shown) = form.entity_attributes {
            if shown {
                record
                    .fields
                    .insert(SHOW_ENTITY_ATTRIBUTES.into(), serde_json::Value::Bool(true));
            } else {
                record.fields.remove(SHOW_ENTITY_ATTRIBUTES);
            }
        }
        if record.meta.diagram_type == DiagramTypeId::Archimate {
            if form.domain_letters {
                record
                    .fields
                    .insert(DOMAIN_LETTERS.into(), serde_json::Value::Bool(true));
            } else {
                record.fields.remove(DOMAIN_LETTERS);
            }
        }
        for gone in open
            .record
            .tags
            .iter()
            .filter(|t| !form.tags.tags.iter().any(|kept| kept.id == t.id))
        {
            untag_elements(&mut record.content.elements, &gone.id);
            untag_connections(&mut record.content.connections, &gone.id);
        }
        record.tags = form
            .tags
            .tags
            .iter()
            .map(|t| DiagramTag {
                id: t.id.clone(),
                name: t.name.trim().to_owned(),
            })
            .collect();
        record.scenes = form
            .tags
            .scenes
            .iter()
            .map(|s| scene_of(s.id.clone(), &s.name, &s.tags, &record.tags))
            .collect();
        Some(record)
    }

    /// Whether anything has been changed on the Settings page since it was opened, which Back
    /// applies.
    pub fn settings_changed(&self) -> bool {
        self.open.as_ref().is_some_and(|open| {
            self.form.removed != open.removals
                || self.settings_applied().is_some_and(|applied| {
                    DiagramSnapshot::of(&applied) != DiagramSnapshot::of(&open.record)
                })
        })
    }

    /// The first section of the Settings page with something that isn't valid, if any.
    pub fn settings_problem(&self) -> Option<DetailsTab> {
        let form = &self.form;
        if validate_name(&form.name).is_err() || validate_description(&form.description).is_err() {
            Some(DetailsTab::Details)
        } else if !form.tags.tag_problems().is_empty() {
            Some(DetailsTab::Tags)
        } else if !form.tags.scene_problems().is_empty() {
            Some(DetailsTab::Scenes)
        } else if !form.c4.is_valid() {
            Some(DetailsTab::Structurizr)
        } else {
            None
        }
    }

    /// Goes back to the diagram from its Settings page. Every section's changes are applied to
    /// it as one undo step, once they're all valid, and kept as the diagram's other changes
    /// are: Save on the diagram records them in a version, and deletes the sub diagrams
    /// removed; Cancel puts them all back. If a section isn't valid, it shows, saying what to
    /// fix. Opened while viewing with nothing changed, it goes back to viewing.
    pub fn leave_settings(&mut self) {
        if !self.settings_changed() {
            if self.form.from_viewing
                && let Some(open) = &mut self.open
                && open.removals.is_empty()
                && open.edit_start.as_ref() == Some(&DiagramSnapshot::of(&open.record))
            {
                open.edit_start = None;
                open.editor.set_viewing(true);
            }
            self.go_back();
            return;
        }
        self.form.tried = true;
        self.form.error = None;
        if let Some(tab) = self.settings_problem() {
            self.form.tab = tab;
            return;
        }
        let Some(applied) = self.settings_applied() else {
            return;
        };
        let Some(open) = &mut self.open else {
            return;
        };
        let id = open.record.meta.id.clone();
        let before = DiagramSnapshot::of(&open.record);
        open.removals.clone_from(&self.form.removed);
        if DiagramSnapshot::of(&applied) != before {
            let content_changed = applied.content != open.record.content;
            open.record = applied;
            open.editor.set_colors(&open.record.colors);
            open.editor.set_line_weight(open.record.line_weight());
            open.editor.set_fields(&open.record.fields);
            open.editor.set_settings(open.shown_settings());
            open.editor.set_meta(
                &open.record.meta.name,
                open.record.meta.description.as_deref(),
            );
            if content_changed && let Err(e) = open.editor.replace_content(&open.record.content) {
                open.save_failed = Some(e.to_string());
            }
            open.editor.set_tags(&open.record.tags, &open.record.scenes);
            let stack = self.undo_stack(&id);
            stack.break_group();
            stack.push(before);
            self.save_due = Some(Instant::now());
        }
        self.go_back();
    }

    /// Changes the open diagram's look from the toolbar, as its Settings would, as one undo
    /// step: its line thickness, kept in a C4 model's workspace, or its colours.
    pub fn restyle(&mut self, restyle: crate::format_bar::Restyle) {
        use crate::format_bar::Restyle;
        // While viewing, attributes are shown or hidden only for now.
        if let Restyle::EntityAttributes(shown) = restyle
            && let Some(open) = &mut self.open
            && open.editor.viewing()
        {
            open.view_attributes = Some(shown);
            open.editor.set_settings(open.shown_settings());
            return;
        }
        let Some(open) = &self.open else {
            return;
        };
        let id = open.record.meta.id.clone();
        let before = DiagramSnapshot::of(&open.record);
        let mut record = open.record.clone();
        match restyle {
            Restyle::LineWeight(weight) if record.meta.diagram_type == DiagramTypeId::C4Model => {
                use hiero_core::structurizr::model::display::{display_of, with_display};
                use hiero_core::structurizr::model::{WORKSPACE_FIELD, to_stored};
                let workspace = hiero_registry::c4_model::workspace_of(&record);
                let display = display_of(&workspace);
                let next = with_display(
                    &workspace,
                    hiero_core::structurizr::model::display::ModelDisplay {
                        line_weight: weight,
                        ..display
                    },
                );
                record
                    .fields
                    .insert(WORKSPACE_FIELD.to_owned(), to_stored(&next));
            }
            Restyle::LineWeight(weight) => record.set_line_weight(weight),
            Restyle::Colors(colors) => {
                record.colors =
                    hiero_registry::ops(record.meta.diagram_type).normalize_colors(&colors);
            }
            Restyle::DomainLetters(shown) => {
                if shown {
                    record
                        .fields
                        .insert(DOMAIN_LETTERS.into(), serde_json::Value::Bool(true));
                } else {
                    record.fields.remove(DOMAIN_LETTERS);
                }
            }
            Restyle::EntityAttributes(shown) => {
                if shown {
                    record
                        .fields
                        .insert(SHOW_ENTITY_ATTRIBUTES.into(), serde_json::Value::Bool(true));
                } else {
                    record.fields.remove(SHOW_ENTITY_ATTRIBUTES);
                }
            }
        }
        if DiagramSnapshot::of(&record) == before {
            return;
        }
        let Some(open) = &mut self.open else {
            return;
        };
        open.record = record;
        open.editor.set_colors(&open.record.colors);
        open.editor.set_line_weight(open.record.line_weight());
        open.editor.set_fields(&open.record.fields);
        open.editor.set_settings(open.shown_settings());
        let stack = self.undo_stack(&id);
        stack.break_group();
        stack.push(before);
        self.save_due = Some(Instant::now());
    }

    /// Deletes the sub diagrams removed in the open diagram's Settings, as its changes are
    /// kept. One at a time, each taken off the list once it's gone, so trying again skips it.
    /// False, saying so, when one couldn't be deleted.
    fn delete_removals(&mut self) -> bool {
        let removals = self
            .open
            .as_ref()
            .map(|o| o.removals.clone())
            .unwrap_or_default();
        if removals.is_empty() {
            return true;
        }
        for child in removals {
            match self.worker.call(|reply| Request::Delete {
                id: child.id.clone(),
                reply,
            }) {
                Ok(deleted) => {
                    for gone in &deleted {
                        self.undo.remove(gone);
                        self.expanded.remove(gone);
                        self.viewed.remove(gone);
                    }
                    if let Some(open) = &mut self.open {
                        open.removals.retain(|r| r.id != child.id);
                    }
                }
                Err(e) => {
                    self.outcome = Some(Outcome::error(format!(
                        "“{}” couldn't be deleted, so the changes weren't all saved. {e}",
                        child.name
                    )));
                    self.refresh_list();
                    return false;
                }
            }
        }
        self.refresh_list();
        true
    }

    pub fn delete(&mut self, id: &DiagramId, name: &str) {
        match self.worker.call(|reply| Request::Delete {
            id: id.clone(),
            reply,
        }) {
            Ok(deleted) => {
                if self
                    .open
                    .as_ref()
                    .is_some_and(|o| deleted.contains(&o.record.meta.id))
                {
                    self.open = None;
                    self.save_due = None;
                }
                for gone in &deleted {
                    self.undo.remove(gone);
                    self.expanded.remove(gone);
                    self.viewed.remove(gone);
                }
                let message = match deleted.len() - 1 {
                    0 => format!("Deleted “{name}”."),
                    1 => format!("Deleted “{name}” and its sub diagram."),
                    n => format!("Deleted “{name}” and its {n} sub diagrams."),
                };
                self.outcome = Some(Outcome::ok(message));
            }
            Err(e) => {
                self.outcome = Some(Outcome::error(format!("“{name}” couldn't be deleted. {e}")));
            }
        }
        self.refresh_list();
    }

    /// Deletes every diagram in the database in use, with its sub diagrams and history, and
    /// puts every setting back to its default, as the About dialog's Clear All Data does.
    pub fn clear_all_data(&mut self, ctx: &egui::Context) {
        let tops: Vec<DiagramId> = self
            .list
            .iter()
            .filter(|s| s.parent.is_none())
            .map(|s| s.meta.id.clone())
            .collect();
        let mut failed = None;
        for id in tops {
            match self.worker.call(|reply| Request::Delete {
                id: id.clone(),
                reply,
            }) {
                Ok(deleted) => {
                    for gone in &deleted {
                        self.undo.remove(gone);
                    }
                }
                Err(e) => failed = Some(e),
            }
        }
        self.open = None;
        self.save_due = None;
        self.expanded.clear();
        self.viewed.clear();
        self.theme = egui::ThemePreference::System;
        ctx.set_theme(self.theme);
        self.accent_brightness = hiero_editor::theme::Brightness::default();
        hiero_editor::theme::set_accent_brightness(ctx, self.accent_brightness);
        self.background_brightness = hiero_editor::theme::Brightness::default();
        hiero_editor::theme::set_background_brightness(ctx, self.background_brightness);
        hiero_editor::editor::set_grid_mode(ctx, hiero_editor::editor::GridMode::default());
        hiero_editor::editor::set_panels(ctx, hiero_editor::editor::Panels::default());
        crate::zoom_memory::clear(ctx);
        self.new_type = DiagramTypeId::by_label()[0];
        self.outcome = Some(match failed {
            None => Outcome::ok("Cleared Arch Hiero's data."),
            Some(e) => Outcome::error(format!("Some diagrams couldn't be deleted. {e}")),
        });
        self.refresh_list();
    }

    /// Asks for a zip and imports it, over the diagram with its id or as a new one.
    /// Adds the sample diagrams, which the list offers while it's empty.
    pub fn load_samples(&mut self) {
        self.outcome = Some(
            match self.worker.call(|reply| Request::LoadSamples { reply }) {
                Ok(n) => Outcome::ok(format!(
                    "Loaded {n} sample {}.",
                    if n == 1 { "diagram" } else { "diagrams" }
                )),
                Err(e) => Outcome::error(format!("The sample diagrams couldn’t be loaded. {e}")),
            },
        );
        self.refresh_list();
    }

    /// Imports a diagram's zip, an Open Group ArchiMate model exchange file (`.xml`), whose views
    /// become diagrams, or a Structurizr workspace, asking how to import it first. A
    /// workspace's DSL can be picked with the files it includes, and the `workspace.json`
    /// that holds its layout.
    pub fn import(&mut self) {
        let Some(paths) = rfd::FileDialog::new()
            .add_filter(
                "Diagram, ArchiMate XML, or Structurizr workspace",
                &["zip", "xml", "json", "dsl"],
            )
            .add_filter("All files", &["*"])
            .set_title("Import diagram")
            .pick_files()
        else {
            return;
        };
        self.import_paths(&paths);
    }

    /// Imports the file at `path`, as Import Diagram does once it's picked.
    pub fn import_path(&mut self, path: &Path) {
        self.import_paths(&[path.to_owned()]);
    }

    /// Imports the files at `paths`, as Import Diagram does once they're picked.
    pub fn import_paths(&mut self, paths: &[PathBuf]) {
        let name_of = |path: &Path| {
            path.file_name()
                .map_or_else(String::new, |f| f.to_string_lossy().into_owned())
        };
        let file = paths
            .iter()
            .map(|p| name_of(p))
            .find(|n| n.to_ascii_lowercase().ends_with(".dsl"))
            .or_else(|| paths.first().map(|p| name_of(p)))
            .unwrap_or_default();
        let files: Result<Vec<(String, Vec<u8>)>, String> = paths
            .iter()
            .map(|p| {
                std::fs::read(p)
                    .map(|bytes| (name_of(p), bytes))
                    .map_err(|e| format!("{} couldn’t be read: {e}", name_of(p)))
            })
            .collect();
        let result =
            files.and_then(|files| hiero_registry::import_files::read_import_files(&files));
        match result {
            Ok(hiero_registry::import_files::ImportSource::Diagram(read, warnings)) => {
                self.import_files(*read, &file, &[]);
                // What wasn't imported as it was, such as an ArchiMate XML's unknown types.
                if let Some(Outcome {
                    message,
                    error: false,
                }) = self.outcome.as_mut()
                    && let Some(first) = warnings.first()
                {
                    message.push_str(&match warnings.len() {
                        1 => format!(" 1 thing wasn’t imported as it was: {first}"),
                        n => {
                            format!(" {n} things weren’t imported as they were, the first: {first}")
                        }
                    });
                }
            }
            Ok(hiero_registry::import_files::ImportSource::Workspace(source)) => {
                self.dialog = Some(Dialog::StructurizrImport(Box::new(
                    crate::structurizr_import::StructurizrImportForm::new(*source),
                )));
            }
            Err(reason) => {
                self.outcome = Some(Outcome::error(format!("{file} wasn’t imported. {reason}")));
            }
        }
    }

    /// Imports `read`, from `file`: each diagram replaces the one with its id, which Undo
    /// brings back, or is added. `report` says what wasn't imported as it was.
    pub fn import_files(
        &mut self,
        read: hiero_registry::DiagramFile,
        file: &str,
        report: &[String],
    ) {
        let ids: Vec<DiagramId> = std::iter::once(&read.diagram)
            .chain(read.sub_diagrams.iter().map(|s| &s.diagram))
            .map(|d| d.meta.id.clone())
            .collect();
        let before: Vec<Option<StoredDiagram>> = ids
            .iter()
            .map(|id| self.store.get(id).ok().flatten().map(|r| r.diagram))
            .collect();
        match self.worker.call(|reply| Request::Import {
            diagram: read.diagram,
            sub_diagrams: read.sub_diagrams,
            reply,
        }) {
            Ok(imported) => {
                // Each diagram replaced can be undone back to what it was.
                for (imported, before) in imported.iter().zip(before) {
                    let id = &imported.record.diagram.meta.id;
                    if let Some(before) = before {
                        let stack = self.undo_stack(id);
                        stack.break_group();
                        stack.push(DiagramSnapshot::of(&before));
                    }
                    if self.open.as_ref().is_some_and(|o| o.record.meta.id == *id) {
                        self.accept_external(
                            imported.record.clone(),
                            Kind::Info,
                            "This diagram was replaced by an import. Undo brings back what it was.",
                        );
                    }
                }
                self.outcome = imported.first().map(|first| {
                    let mut message = import_message(first, imported.len() - 1, file);
                    // The dialog listed what, before importing.
                    if !report.is_empty() {
                        message.push_str(" Some of it wasn’t imported as it was.");
                    }
                    Outcome::ok(message)
                });
            }
            Err(e) => self.outcome = Some(Outcome::error(format!("{file} wasn’t imported. {e}"))),
        }
        self.refresh_list();
    }

    // Databases

    /// Switches to the database at `path`, creating it if it's new. The open diagram is saved
    /// first, and the list of diagrams shows the new database's.
    pub fn use_database(&mut self, path: &Path, ctx: &egui::Context) {
        if path == self.databases.path {
            return;
        }
        self.flush_save();
        let started = Store::open(path)
            .and_then(|store| Ok((store, Worker::start(path.to_owned(), ctx.clone())?)));
        let (store, worker) = match started {
            Ok(started) => started,
            Err(e) => {
                self.outcome = Some(Outcome::error(format!(
                    "The diagrams at {} couldn’t be opened. {e}",
                    path.display()
                )));
                return;
            }
        };
        // The old store thread writes what it was sent, then stops.
        self.store = store;
        self.worker = worker;
        let old = std::mem::replace(&mut self.databases.path, path.to_owned());
        let undo = std::mem::take(&mut self.undo);
        self.databases.undo_elsewhere.insert(old, undo);
        self.undo = self
            .databases
            .undo_elsewhere
            .remove(path)
            .unwrap_or_default();
        self.open = None;
        self.dialog = None;
        self.back.clear();
        self.page = Page::List;
        self.databases.locations.use_path(path);
        self.outcome = Some(Outcome::ok(format!(
            "Using the diagrams in {}.",
            path.display()
        )));
        self.remember_locations();
        self.refresh_list();
    }

    /// Asks for an Arch Hiero database and switches to it.
    pub fn open_database(&mut self, ctx: &egui::Context) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Arch Hiero database", &DATABASE_EXTENSIONS)
            .set_title("Open database")
            .pick_file()
        {
            self.use_database(&path, ctx);
        }
    }

    /// Asks where to keep a new database and switches to it. Choosing an Arch Hiero database
    /// that's already there opens it as it is.
    pub fn new_database(&mut self, ctx: &egui::Context) {
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name("diagrams.sqlite3")
            .add_filter("Arch Hiero database", &DATABASE_EXTENSIONS)
            .set_title("New database")
            .save_file()
        {
            self.use_database(&path, ctx);
        }
    }

    /// Takes databases off the recent list.
    pub fn forget_databases(&mut self, paths: &[PathBuf]) {
        for path in paths {
            self.databases.locations.forget(path);
        }
        self.remember_locations();
    }

    /// Saves the database list, unless `ARCH_HIERO_DB` chose the database.
    pub fn remember_locations(&mut self) {
        if self.databases.remember
            && let Err(e) = self.databases.locations.save()
        {
            self.outcome = Some(Outcome::error(format!(
                "The list of recent databases couldn’t be saved. {e}"
            )));
        }
    }

    // Versions

    pub fn status_of(&self, id: &DiagramId) -> Option<Status> {
        if let Some(open) = self.open.as_ref().filter(|o| o.record.meta.id == *id) {
            return Some(open.status);
        }
        self.store.status(id).ok()
    }

    /// The number the next saved version will get.
    pub fn next_version(&self, id: &DiagramId) -> i64 {
        self.store
            .list_versions(id)
            .ok()
            .and_then(|v| v.first().map(|f| f.version))
            .unwrap_or(0)
            + 1
    }

    /// Records the open diagram as a new version.
    pub fn save_version(&mut self, description: &str) {
        self.save_due = None;
        let Some(open) = &mut self.open else {
            return;
        };
        let diagram = open.record.clone();
        let expected = open.revision;
        let description = Some(description.trim().to_owned()).filter(|d| !d.is_empty());
        match self.worker.call(|reply| Request::SaveVersion {
            diagram,
            expected,
            description,
            reply,
        }) {
            Ok((record, version)) => {
                // Saving drops links to deleted diagrams, so show what was saved.
                if record.diagram.content != open.record.content {
                    let snapshot = DiagramSnapshot::of(&record.diagram);
                    self.show_snapshot(&snapshot);
                }
                let Some(open) = &mut self.open else {
                    return;
                };
                open.revision = record.revision;
                open.saving = false;
                if let Ok(status) = self.store.status(&record.diagram.meta.id) {
                    open.status = status;
                }
                open.editor.set_announcement(match version {
                    Some(v) => format!("Saved as version {v}."),
                    None => "Already saved.".into(),
                });
            }
            Err(e) => open.save_failed = Some(format!("The version couldn't be saved. {e}")),
        }
        self.refresh_list();
    }

    /// Reverts a diagram to a version, recording that as a new version; undoable.
    pub fn revert(&mut self, id: &DiagramId, version: i64, description: &str) {
        let before = self
            .open
            .as_ref()
            .filter(|o| o.record.meta.id == *id)
            .map(|o| DiagramSnapshot::of(&o.record))
            .or_else(|| {
                self.store
                    .get(id)
                    .ok()
                    .flatten()
                    .map(|r| DiagramSnapshot::of(&r.diagram))
            });
        self.flush_save();
        let description = Some(description.trim().to_owned()).filter(|d| !d.is_empty());
        match self.worker.call(|reply| Request::Revert {
            id: id.clone(),
            version,
            description,
            reply,
        }) {
            Ok((record, new_version)) => {
                if let Some(before) = before {
                    let stack = self.undo_stack(id);
                    stack.break_group();
                    stack.push(before);
                }
                if self.open.as_ref().is_some_and(|o| o.record.meta.id == *id) {
                    self.accept_external(record, Kind::Info, "");
                    if let Some(open) = &mut self.open {
                        open.notice = None;
                        open.editor.set_announcement(format!(
                            "Reverted to v{version}, saved as v{new_version}."
                        ));
                    }
                }
                self.outcome = Some(Outcome::ok(format!(
                    "Reverted to v{version}, saved as v{new_version}."
                )));
            }
            Err(e) => {
                self.outcome = Some(Outcome::error(format!(
                    "The diagram couldn't be reverted. {e}"
                )));
            }
        }
        self.refresh_list();
    }

    pub fn delete_version(&mut self, id: &DiagramId, version: i64) {
        match self.worker.call(|reply| Request::DeleteVersion {
            id: id.clone(),
            version,
            reply,
        }) {
            Ok(()) => self.outcome = Some(Outcome::ok(format!("Deleted v{version}."))),
            Err(e) => {
                self.outcome = Some(Outcome::error(format!(
                    "v{version} couldn't be deleted. {e}"
                )));
            }
        }
        if let Some(open) = self.open.as_mut().filter(|o| o.record.meta.id == *id)
            && let Ok(status) = self.store.status(id)
        {
            open.status = status;
        }
        self.refresh_list();
    }

    // Exports

    /// Asks where to save `bytes`, starting with `name`.
    fn save_file(&mut self, name: &str, extension: &str, bytes: &[u8]) {
        let Some(path) = rfd::FileDialog::new()
            .set_file_name(file_name(name, extension))
            .add_filter(extension, &[extension])
            .save_file()
        else {
            return;
        };
        match std::fs::write(&path, bytes) {
            Ok(()) => {
                let shown = path
                    .file_name()
                    .map_or_else(String::new, |f| f.to_string_lossy().into_owned());
                self.outcome = Some(Outcome::ok(format!("Saved {shown}.")));
            }
            Err(e) => {
                self.outcome = Some(Outcome::error(format!("The file couldn't be saved. {e}")));
            }
        }
    }

    fn current(&self, id: &DiagramId) -> Option<StoredDiagram> {
        if let Some(open) = self.open.as_ref().filter(|o| o.record.meta.id == *id) {
            return Some(open.record.clone());
        }
        self.store.get(id).ok().flatten().map(|r| r.diagram)
    }

    pub fn export(&mut self, id: &DiagramId, version: Option<i64>, format: ExportFormat) {
        let diagram = match version {
            Some(v) => self.store.get_version(id, v).ok().flatten(),
            None => self.current(id),
        };
        let Some(mut diagram) = diagram else {
            self.outcome = Some(Outcome::error("That diagram doesn't exist."));
            return;
        };
        // Exports leave out links to diagrams that are gone.
        if let Err(e) = self.store.drop_dead_links(&mut diagram.content) {
            self.outcome = Some(Outcome::error(format!(
                "The diagram couldn't be exported. {e}"
            )));
            return;
        }
        let name = match version {
            Some(v) => format!("{} v{v}", diagram.meta.name),
            None => diagram.meta.name.clone(),
        };
        // The current diagram comes with its sub diagrams, and theirs; a saved version comes
        // alone, as it was.
        let tree = match version {
            Some(_) => Vec::new(),
            None => self.store.sub_diagram_tree(id).unwrap_or_default(),
        };
        // For the legend: today, and the version exported, or the one the diagram matches or
        // follows.
        let stamp = match version {
            Some(v) => Stamp::today(format!("Version {v}")),
            None => self.export_stamp(id),
        };
        let ops = hiero_registry::ops(diagram.meta.diagram_type);
        // What a Structurizr export couldn't hold as drawn.
        let mut report: Vec<String> = Vec::new();
        // A C4 model's exports are of its workspace: its views, drawn from it.
        if diagram.meta.diagram_type == DiagramTypeId::C4Model && format != ExportFormat::Zip {
            self.export_model(&diagram, &name, version, format);
            return;
        }
        let result: Result<Vec<u8>, String> = match format {
            // One workspace of the diagram and its sub diagrams: as DSL, every view laid out
            // automatically, as it holds no positions; as JSON, with where each element is.
            ExportFormat::StructurizrDsl | ExportFormat::StructurizrJson => {
                self.sub_diagrams_to_export(&tree).map(|subs| {
                    let dsl = format == ExportFormat::StructurizrDsl;
                    let export = hiero_registry::structurizr_export::diagrams_to_workspace(
                        &hiero_registry::DiagramFile {
                            diagram: diagram.clone(),
                            sub_diagrams: subs,
                        },
                        dsl,
                    );
                    report = export.report;
                    if dsl {
                        let written =
                            hiero_core::structurizr::dsl::writer::write_dsl(&export.workspace);
                        report.extend(written.warnings);
                        written.dsl.into_bytes()
                    } else {
                        hiero_core::structurizr::write_workspace_json(&export.workspace)
                            .into_bytes()
                    }
                })
            }
            ExportFormat::Zip => self
                .sub_diagrams_to_export(&tree)
                .map(|subs| diagram_with_sub_diagrams_to_zip(&diagram, &subs)),
            ExportFormat::SequenceDsl => {
                hiero_registry::sequence_dsl::write_stored(&diagram.meta.name, &diagram.content)
                    .map(String::into_bytes)
                    .map_err(|e| e.0)
            }
            ExportFormat::Svg => ops
                .to_svg(&diagram, Some(&stamp))
                .map(String::into_bytes)
                .map_err(|e| e.0),
            // The current diagram comes with the diagrams its elements open, and its sub
            // diagrams, as more pages; a saved version comes alone, as it was.
            ExportFormat::Drawio => match version {
                Some(_) => ops.to_drawio(&diagram, Some(&stamp)),
                None => {
                    let subs: Vec<DiagramId> = tree.iter().map(|(id, _)| id.clone()).collect();
                    hiero_registry::drawio_with_sub_diagrams(&diagram, Some(&stamp), &subs, |id| {
                        Some((self.current(id)?, Some(self.export_stamp(id))))
                    })
                }
            }
            .map(String::into_bytes)
            .map_err(|e| e.0),
        };
        match result {
            Ok(bytes) => {
                self.save_file(&name, format.extension(), &bytes);
                if !report.is_empty()
                    && let Some(Outcome { message, .. }) = self.outcome.as_mut()
                    && message.starts_with("Saved ")
                {
                    message.push_str(&not_as_drawn(report.len()));
                }
            }
            Err(e) => {
                self.outcome = Some(Outcome::error(format!(
                    "The diagram couldn't be exported. {e}"
                )));
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn tag(id: &str, name: &str) -> DiagramTag {
        DiagramTag {
            id: id.into(),
            name: name.into(),
        }
    }

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            use std::sync::atomic::{AtomicU64, Ordering};
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let base = std::env::temp_dir();
            let pid = std::process::id();
            loop {
                let n = COUNTER.fetch_add(1, Ordering::Relaxed);
                let path = base.join(format!("arch-hiero-app-test-{pid}-{n}"));
                if std::fs::create_dir(&path).is_ok() {
                    return Self(path);
                }
            }
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// An app on a database of its own, with a physical diagram open for viewing, which starts
    /// with zones to change.
    fn app_viewing() -> (App, TempDir) {
        let dir = TempDir::new();
        let path = dir.path().join("test.sqlite3");
        let mut store = Store::open(&path).unwrap();
        let diagram = hiero_registry::new_diagram(DiagramTypeId::Physical, "Infra", None);
        let id = store.create(&diagram).unwrap().diagram.meta.id;
        let worker = crate::worker::Worker::start(path.clone(), egui::Context::default()).unwrap();
        let databases = Databases::new(path, hiero_store::locations::Locations::default(), false);
        let mut app = App::new(
            store,
            worker,
            egui::ThemePreference::Light,
            DiagramTypeId::Physical,
            databases,
        );
        app.open_diagram(&id, true);
        (app, dir)
    }

    /// Changes the open diagram as an edit would: its last element goes.
    fn change(app: &mut App) {
        let open = app.open.as_mut().unwrap();
        let before = DiagramSnapshot::of(&open.record);
        open.record.content.elements.pop();
        open.editor.replace_content(&open.record.content).unwrap();
        app.undo_stack(&open_id(app)).push(before);
    }

    fn open_id(app: &App) -> DiagramId {
        app.open.as_ref().unwrap().record.meta.id.clone()
    }

    fn elements(app: &App) -> usize {
        app.open.as_ref().unwrap().record.content.elements.len()
    }

    #[test]
    fn cancel_puts_back_the_diagram_as_it_was_when_editing_started() {
        let (mut app, _dir) = app_viewing();
        let count = elements(&app);
        app.start_editing();
        assert!(!app.open.as_ref().unwrap().editor.viewing());
        change(&mut app);
        change(&mut app);
        assert_eq!(elements(&app), count - 2);
        app.cancel_editing();
        let open = app.open.as_ref().unwrap();
        assert!(open.editor.viewing() && open.edit_start.is_none());
        assert_eq!(elements(&app), count);
        // Undo takes the Cancel back.
        app.undo();
        assert_eq!(elements(&app), count - 2);
    }

    #[test]
    fn settings_changes_are_part_of_the_edit() {
        let (mut app, _dir) = app_viewing();
        let id = open_id(&app);
        let child = hiero_registry::new_diagram(DiagramTypeId::Physical, "Racks", None);
        let child = app
            .store
            .create_under(&child, Some(&id))
            .unwrap()
            .diagram
            .meta
            .id;
        // Opened while viewing, Settings starts editing; Back with nothing changed goes back to
        // viewing.
        app.start_details();
        assert!(!app.open.as_ref().unwrap().editor.viewing());
        app.leave_settings();
        assert!(app.open.as_ref().unwrap().editor.viewing());
        // Back applies the changes, and holds the sub diagram removed until Save.
        app.start_editing();
        app.start_details();
        app.form.name = "Network".into();
        app.form.removed.push(RemovedSubDiagram {
            id: child.clone(),
            name: "Racks".into(),
            sub_diagrams: 0,
        });
        app.leave_settings();
        let open = app.open.as_ref().unwrap();
        assert!(!open.editor.viewing());
        assert_eq!(open.record.meta.name, "Network");
        assert_eq!(open.removals.len(), 1);
        assert!(app.store.get(&child).unwrap().is_some());
        // Opened again, the removal is still marked.
        app.start_details();
        assert_eq!(app.form.removed.len(), 1);
        app.leave_settings();
        // Cancel puts the name back and keeps the sub diagram.
        app.cancel_editing();
        let open = app.open.as_ref().unwrap();
        assert_eq!(open.record.meta.name, "Infra");
        assert!(open.removals.is_empty());
        assert!(app.store.get(&child).unwrap().is_some());
        // Removed again, Save deletes it.
        app.start_editing();
        app.start_details();
        app.form.removed.push(RemovedSubDiagram {
            id: child.clone(),
            name: "Racks".into(),
            sub_diagrams: 0,
        });
        app.leave_settings();
        app.save_editing();
        assert!(app.open.as_ref().unwrap().editor.viewing());
        assert!(app.store.get(&child).unwrap().is_none());
    }

    #[test]
    fn the_toolbar_restyles_the_diagram_as_one_undo_step() {
        use crate::format_bar::Restyle;
        use hiero_core::model::LineWeight;
        let (mut app, _dir) = app_viewing();
        app.start_editing();
        let before = app.open.as_ref().unwrap().record.line_weight();
        assert_ne!(before, LineWeight::Thick);
        app.restyle(Restyle::LineWeight(LineWeight::Thick));
        assert_eq!(
            app.open.as_ref().unwrap().record.line_weight(),
            LineWeight::Thick
        );
        assert_eq!(
            diagram_look(&app.open.as_ref().unwrap().record, None).line_weight,
            LineWeight::Thick
        );
        // The same again changes nothing, so isn't a step.
        app.restyle(Restyle::LineWeight(LineWeight::Thick));
        app.undo();
        assert_eq!(app.open.as_ref().unwrap().record.line_weight(), before);
        assert!(!app.can_undo());
    }

    #[test]
    fn save_asks_for_a_version_only_when_something_changed() {
        let (mut app, _dir) = app_viewing();
        app.start_editing();
        app.save_editing();
        assert!(app.dialog.is_none());
        assert!(app.open.as_ref().unwrap().editor.viewing());
        app.start_editing();
        change(&mut app);
        app.save_editing();
        assert!(matches!(
            app.dialog,
            Some(Dialog::SaveVersion {
                then_view: true,
                ..
            })
        ));
        // Saving it records the version and goes back to viewing.
        app.dialog = None;
        app.save_version_then("Removed a zone", true);
        let open = app.open.as_ref().unwrap();
        assert!(open.editor.viewing() && open.status.saved);
    }

    #[test]
    fn saving_a_sequence_diagrams_dsl_puts_it_in_the_diagrams_place() {
        let (mut app, _dir) = app_viewing();
        let diagram = hiero_registry::new_diagram(DiagramTypeId::Sequence, "Flow", None);
        let id = app.store.create(&diagram).unwrap().diagram.meta.id;
        app.open_diagram(&id, true);
        fn page(app: &mut App) -> &mut crate::sequence_page::SequencePage {
            app.open
                .as_mut()
                .unwrap()
                .editor
                .as_any_mut()
                .and_then(|a| a.downcast_mut::<crate::sequence_page::SequencePage>())
                .unwrap()
        }
        page(&mut app).show_tab_named("dsl");
        app.start_editing();
        // What can't be read keeps it editing, and changes nothing.
        page(&mut app).type_dsl("User-->Application: Hi");
        app.save_editing();
        assert!(app.dialog.is_none() && !app.open.as_ref().unwrap().editor.viewing());
        assert_eq!(
            app.open.as_ref().unwrap().record.content.connections.len(),
            0
        );
        page(&mut app).type_dsl(
            "Title: Checkout\nUser->Application: Pay\nApplication->>Bank: Charge\nApplication-->>User: Paid",
        );
        app.save_editing();
        assert!(matches!(app.dialog, Some(Dialog::SaveVersion { .. })));
        let open = app.open.as_ref().unwrap();
        assert_eq!(open.record.meta.name, "Checkout");
        assert_eq!(open.record.content.elements.len(), 3);
        assert_eq!(open.record.content.connections.len(), 3);
        // One step back puts back the name and what was drawn.
        app.dialog = None;
        app.undo();
        let open = app.open.as_ref().unwrap();
        assert_eq!(open.record.meta.name, "Flow");
        assert_eq!(open.record.content.elements.len(), 2);
        assert_eq!(open.record.content.connections.len(), 0);
    }

    #[test]
    fn notices_and_outcomes_become_toasts_and_a_failed_save_stays_until_one_works() {
        let (mut app, _dir) = app_viewing();
        app.outcome = Some(Outcome::ok("Imported."));
        app.open.as_mut().unwrap().save_failed = Some("disk full".into());
        app.post_messages();
        assert_eq!(app.toasts.messages().len(), 2);
        app.post_messages();
        assert_eq!(app.toasts.messages().len(), 2);
        app.open.as_mut().unwrap().save_failed = None;
        app.post_messages();
        assert_eq!(app.toasts.messages(), ["Imported."]);
    }

    #[test]
    fn the_settings_draft_finds_names_typed_over_that_are_not_valid() {
        let mut form = TagsForm {
            tags: vec![tag("a", "Explore"), tag("b", "Book")],
            scenes: vec![DiagramScene {
                id: "s".into(),
                name: "All".into(),
                tags: vec!["a".into()],
            }],
            ..TagsForm::default()
        };
        assert!(form.tag_problems().is_empty());
        assert!(form.scene_problems().is_empty());
        form.tags[1].name = " explore ".into();
        assert_eq!(form.tag_problems().len(), 2);
        form.tags[1].name = String::new();
        assert_eq!(form.tag_problems().keys().collect::<Vec<_>>(), ["b"]);
        form.scenes[0].tags.clear();
        let problems = form.scene_problems();
        assert!(problems["s"].0.is_none());
        assert!(problems["s"].1.is_some());
    }
}
