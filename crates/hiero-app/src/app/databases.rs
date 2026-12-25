//! Choosing, creating, and opening databases.

use super::{App, DATABASE_EXTENSIONS, Outcome, Page, Path, PathBuf, Store, Worker};

impl App {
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
}
