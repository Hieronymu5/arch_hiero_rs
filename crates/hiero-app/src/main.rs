//! Arch Hiero: a native diagramming app. Diagrams are kept in a local SQLite database, with
//! versions saved on request and every change saved as it's made.

mod about;
mod app;
mod brand;
mod c4_model;
mod devtools;
mod editors;
mod file_drag;
mod format;
mod format_bar;
mod list_sort;
mod notifications;
mod pages;
mod sequence_page;
mod structurizr_import;
mod structurizr_tab;
mod tags_tab;
mod trail;
mod ui_controls;
mod window_buttons;
mod worker;
mod zoom_memory;

use std::path::{Path, PathBuf};

use app::{App, Databases, Outcome, Page};
use hiero_core::model::DiagramTypeId;
use hiero_store::Store;
use hiero_store::locations::Locations;

/// The app's name to eframe, which keeps its settings in a folder named after it.
pub const APP_ID: &str = "Arch Hiero";

const THEME_KEY: &str = "theme";
/// Where the accent's brightness in each theme is kept: steps lighter, or darker below 0.
const BRIGHTNESS_KEYS: [&str; 2] = ["accent-brightness-light", "accent-brightness-dark"];
/// Where the backgrounds' brightness in each theme is kept, as the accent's is.
const BACKGROUND_KEYS: [&str; 2] = ["background-brightness-light", "background-brightness-dark"];
/// Where the type of the last diagram added is kept.
const NEW_TYPE_KEY: &str = "new-diagram-type";

fn theme_from(text: Option<String>) -> egui::ThemePreference {
    match text.as_deref() {
        Some("light") => egui::ThemePreference::Light,
        Some("dark") => egui::ThemePreference::Dark,
        _ => egui::ThemePreference::System,
    }
}

fn theme_name(theme: egui::ThemePreference) -> &'static str {
    match theme {
        egui::ThemePreference::Light => "light",
        egui::ThemePreference::Dark => "dark",
        egui::ThemePreference::System => "system",
    }
}

/// The app, or why it couldn't start.
enum Shell {
    Running(Box<App>, Box<devtools::DevTools>),
    Failed(String),
}

impl Shell {
    fn start(cc: &eframe::CreationContext<'_>) -> Self {
        hiero_editor::fonts::install(&cc.egui_ctx);
        hiero_editor::theme::install_text_colors(&cc.egui_ctx);
        let theme = theme_from(cc.storage.and_then(|s| s.get_string(THEME_KEY)));
        // `ARCH_HIERO_THEME` shows this run in another theme, without saving it.
        cc.egui_ctx.set_theme(
            std::env::var("ARCH_HIERO_THEME")
                .ok()
                .map_or(theme, |name| theme_from(Some(name))),
        );
        // Applied before the first frame, as the theme is.
        let steps = |key: &str| {
            cc.storage
                .and_then(|s| s.get_string(key))
                .and_then(|v| v.parse::<i8>().ok())
                .filter(|v| v.abs() <= hiero_editor::theme::BRIGHTNESS_STEPS)
                .unwrap_or(0)
        };
        let brightness = hiero_editor::theme::Brightness {
            light: steps(BRIGHTNESS_KEYS[0]),
            dark: steps(BRIGHTNESS_KEYS[1]),
        };
        let background = hiero_editor::theme::Brightness {
            light: steps(BACKGROUND_KEYS[0]),
            dark: steps(BACKGROUND_KEYS[1]),
        };
        hiero_editor::theme::set_accent_brightness(&cc.egui_ctx, brightness);
        hiero_editor::theme::set_background_brightness(&cc.egui_ctx, background);
        // A type that's no longer offered, or anything else, falls back to the first.
        let new_type = cc
            .storage
            .and_then(|s| s.get_string(NEW_TYPE_KEY))
            .and_then(|id| DiagramTypeId::parse(&id))
            .unwrap_or(DiagramTypeId::by_label()[0]);
        // `ARCH_HIERO_DB` picks the database for this run only; otherwise it's the one used last.
        let chosen = std::env::var_os("ARCH_HIERO_DB").map(PathBuf::from);
        let remember = chosen.is_none();
        let mut locations = if remember {
            Locations::load()
        } else {
            Locations::default()
        };
        let Some(mut path) = chosen.or_else(|| locations.current_or_default()) else {
            return Self::Failed("There's no folder to keep the diagrams in.".into());
        };
        let start = |path: &Path| {
            let store = Store::open(path)?;
            let worker = worker::Worker::start(path.to_owned(), cc.egui_ctx.clone())?;
            Ok::<_, hiero_store::StoreError>((store, worker))
        };
        // A database used last that's gone, such as on a drive that's been removed, isn't made
        // again empty: the default one is used instead, as it is when one can't be opened.
        let default = hiero_store::default_path().filter(|d| *d != path);
        let mut notice = None;
        let mut started = if remember && default.is_some() && !path.exists() {
            notice = Some(format!(
                "{} wasn't found, so the default database is in use.",
                path.display()
            ));
            None
        } else {
            Some(start(&path))
        };
        if let Some(Err(e)) = &started
            && remember
            && default.is_some()
        {
            notice = Some(format!(
                "The diagrams at {} couldn't be opened, so the default database is in use. {e}",
                path.display()
            ));
            started = None;
        }
        if started.is_none()
            && let Some(default) = default
        {
            path = default;
            started = Some(start(&path));
        }
        let started = started.expect("a database was tried");
        match started {
            Ok((store, worker)) => {
                locations.use_path(&path);
                let databases = Databases::new(path, locations, remember);
                let mut app = App::new(store, worker, theme, new_type, databases);
                app.accent_brightness = brightness;
                app.background_brightness = background;
                app.remember_locations();
                if let Some(notice) = notice {
                    app.outcome = Some(Outcome::error(notice));
                }
                Self::Running(Box::new(app), Box::new(devtools::DevTools::from_env()))
            }
            Err(e) => Self::Failed(format!(
                "The diagrams at {} couldn't be opened. {e}",
                path.display()
            )),
        }
    }
}

impl eframe::App for Shell {
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        if let Self::Running(app, _) = self {
            storage.set_string(THEME_KEY, theme_name(app.theme).to_owned());
            for (keys, brightness) in [
                (BRIGHTNESS_KEYS, app.accent_brightness),
                (BACKGROUND_KEYS, app.background_brightness),
            ] {
                for (key, steps) in keys.into_iter().zip([brightness.light, brightness.dark]) {
                    storage.set_string(key, steps.to_string());
                }
            }
            storage.set_string(NEW_TYPE_KEY, app.new_type.as_str().to_owned());
        }
    }

    fn on_exit(&mut self) {
        if let Self::Running(app, _) = self {
            app.flush_save();
            // Give the store thread a moment to write the last change.
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    }

    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        file_drag::follow(ctx, raw_input);
        if let Self::Running(_, dev) = self {
            dev.raw_input(raw_input);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        window_buttons::follow_fullscreen(ui.ctx());
        let (app, dev) = match self {
            Self::Running(app, dev) => (app, dev),
            Self::Failed(message) => {
                egui::CentralPanel::default_margins().show(ui, |ui| {
                    ui.heading("Arch Hiero couldn't start");
                    ui.label(message.as_str());
                });
                return;
            }
        };
        let ctx = ui.ctx().clone();
        dev.frame(app, &ctx);
        app.handle_events();
        app.top_bar(ui);
        if matches!(app.page, Page::List) {
            app.version_bar(ui);
        }
        // The editor lines up its own toolbar; its panels and canvas fill the window.
        egui::CentralPanel::default_margins().show(ui, |ui| match app.page.clone() {
            Page::List => pages::under_logo(ui, |ui| app.list_page(ui)),
            Page::New => pages::under_logo(ui, |ui| app.new_page(ui)),
            Page::Details(id) => pages::under_logo(ui, |ui| app.details_page(ui, &id)),
            Page::Editor(id) => app.editor_page(ui, &id),
            Page::History(id) => pages::under_logo(ui, |ui| app.history_page(ui, &id)),
        });
        app.dialogs(&ctx);
        app.collect_changes();
        app.post_messages();
        app.toasts.ui(&ctx);
        app.editor_request();
        app.shortcuts(&ctx);
        app.save_if_due();
        if app.save_due.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        dev.after_ui(&ctx);
    }
}

struct StderrLogger {
    default: log::LevelFilter,
    targets: Vec<(String, log::LevelFilter)>,
}

impl StderrLogger {
    fn from_env() -> Self {
        let mut default = log::LevelFilter::Error;
        let mut targets = Vec::new();
        if let Ok(spec) = std::env::var("RUST_LOG") {
            for part in spec.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                if let Some((target, level)) = part.split_once('=') {
                    if let Some(level) = parse_level(level.trim()) {
                        targets.push((target.trim().to_owned(), level));
                    }
                } else if let Some(level) = parse_level(part) {
                    default = level;
                } else {
                    targets.push((part.to_owned(), log::LevelFilter::Trace));
                }
            }
        }
        // Longest target prefixes first so more specific directives win.
        targets.sort_by_key(|(prefix, _)| std::cmp::Reverse(prefix.len()));
        Self { default, targets }
    }

    fn max_level(&self) -> log::LevelFilter {
        self.targets
            .iter()
            .map(|(_, level)| *level)
            .fold(self.default, std::cmp::Ord::max)
    }

    fn level_for(&self, target: &str) -> log::LevelFilter {
        for (prefix, level) in &self.targets {
            if target == prefix
                || target
                    .strip_prefix(prefix.as_str())
                    .is_some_and(|rest| rest.starts_with("::"))
            {
                return *level;
            }
        }
        self.default
    }
}

impl log::Log for StderrLogger {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        metadata.level() <= self.level_for(metadata.target())
    }

    fn log(&self, record: &log::Record<'_>) {
        if self.enabled(record.metadata()) {
            eprintln!("[{} {}] {}", record.level(), record.target(), record.args());
        }
    }

    fn flush(&self) {}
}

fn parse_level(text: &str) -> Option<log::LevelFilter> {
    match text.to_ascii_lowercase().as_str() {
        "off" => Some(log::LevelFilter::Off),
        "error" => Some(log::LevelFilter::Error),
        "warn" => Some(log::LevelFilter::Warn),
        "info" => Some(log::LevelFilter::Info),
        "debug" => Some(log::LevelFilter::Debug),
        "trace" => Some(log::LevelFilter::Trace),
        _ => None,
    }
}

fn init_logging() {
    static LOGGER: std::sync::OnceLock<StderrLogger> = std::sync::OnceLock::new();
    let logger = LOGGER.get_or_init(StderrLogger::from_env);
    if log::set_logger(logger).is_ok() {
        log::set_max_level(logger.max_level());
    }
}

fn main() -> eframe::Result {
    init_logging();
    // The window's and Dock's icon: the logo on a rounded square. The macOS bundle uses the
    // same image, as AppIcon.icns.
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/app-icon.png"))
        .expect("the bundled app icon is a valid PNG");
    let viewport = egui::ViewportBuilder::default()
        .with_title("Arch Hiero")
        .with_icon(icon)
        .with_inner_size([1400.0, 900.0])
        .with_min_inner_size([800.0, 520.0]);
    // On macOS the title bar is see-through and the app draws under it, so the window's buttons
    // sit on the navy header, with no grey strip above it; the header moves the window.
    #[cfg(target_os = "macos")]
    let viewport = viewport
        .with_titlebar_shown(false)
        .with_title_shown(false)
        .with_fullsize_content_view(true);
    let options = eframe::NativeOptions {
        viewport,
        // Beside a scratch database, its own settings: see `about::settings_file`.
        persistence_path: std::env::var_os("ARCH_HIERO_DB").and_then(|_| about::settings_file()),
        ..Default::default()
    };
    eframe::run_native(
        APP_ID,
        options,
        Box::new(|cc| {
            window_buttons::centre_in_header();
            Ok(Box::new(Shell::start(cc)))
        }),
    )
}
