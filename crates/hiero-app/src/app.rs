//! The app: its pages, the open diagram, autosave, undo and redo, versions, and changes made
//! outside the app.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use hiero_core::export::drawio::Stamp;
use hiero_core::file::{diagram_with_sub_diagrams_to_zip, file_name};
use hiero_core::history::{DiagramSnapshot, UndoStack};
use hiero_core::model::{DiagramId, DiagramTypeId, validate_description, validate_name};
use hiero_core::stored::StoredDiagram;
use hiero_core::tags::{DiagramTag, scene_of, untag_connections, untag_elements};
use hiero_editor::theme::Brightness;
use hiero_editor::{DiagramEditor, DiagramRequest};
use hiero_store::locations::Locations;
use hiero_store::{Imported, Record, Status, Store, StoreError, Summary};

use crate::editors::editor_for;
use crate::list_sort::ListSort;
use crate::notifications::Kind;
use crate::worker::{Event, Request, Worker};

pub use exports::ExportFormat;
pub use forms::{C4Form, DetailsForm, DetailsTab, RemovedSubDiagram, TagsForm, scope_label};
pub use hiero_core::entity_attributes::SHOW_ENTITY_ATTRIBUTES;
pub use hiero_core::model::DOMAIN_LETTERS_FIELD as DOMAIN_LETTERS;
pub use look::{diagram_look, has_entity_attributes, shown_entity_attributes};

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

/// How a diagram was shown when another took its place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftAs {
    /// Whether it was viewed rather than edited.
    pub viewing: bool,
    /// The perspective shown, if any.
    pub perspective: Option<String>,
}

impl Default for LeftAs {
    fn default() -> Self {
        Self {
            viewing: true,
            perspective: None,
        }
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
    /// Whether the samples were loaded and any isn't the app's now, so the list offers the latest.
    pub samples_differ: bool,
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
    /// How each diagram was left, to show it the same way when going back to it.
    pub left: HashMap<DiagramId, LeftAs>,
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
            samples_differ: false,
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
            left: HashMap::new(),
            expanded: BTreeSet::new(),
        };
        app.refresh_list();
        app
    }

    pub fn refresh_list(&mut self) {
        match self.store.list() {
            Ok(list) => {
                self.list = list;
                self.samples_differ = self.store.samples_differ().unwrap_or_default();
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
            let left = self.left.get(id).cloned().unwrap_or_default();
            match self.load_open(id, left.viewing) {
                Ok(()) => self.keep_perspective(left.perspective.as_deref()),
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

mod databases;
mod diagrams;
mod exports;
mod forms;
mod linked;
mod look;
mod opening;
mod snapshot;
mod versions;

#[cfg(test)]
mod tests;
