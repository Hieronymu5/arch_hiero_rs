//! The About dialog, opened from the version in the diagrams page's corner: the app's version
//! and build date, the settings in use, and what's kept on this computer, with a button that
//! deletes it all, as the prototype's About and local storage dialog does.

use std::path::{Path, PathBuf};

use hiero_core::model::DiagramTypeId;
use hiero_editor::theme::Brightness;

/// The settings in use, as the About dialog lists them.
pub struct Settings {
    pub theme: egui::ThemePreference,
    pub accent_brightness: Brightness,
    pub background_brightness: Brightness,
    pub grid: hiero_editor::editor::GridMode,
    pub panels: hiero_editor::editor::Panels,
    pub new_type: DiagramTypeId,
}

impl Settings {
    /// Each setting's name and value, such as ("Theme", "Dark"): the foreground's and the
    /// background's brightness only when they've been changed.
    pub fn rows(&self) -> Vec<(&'static str, String)> {
        let theme = match self.theme {
            egui::ThemePreference::System => "System",
            egui::ThemePreference::Light => "Light",
            egui::ThemePreference::Dark => "Dark",
        };
        let mut rows = vec![("Theme", theme.to_owned())];
        if let Some(steps) = steps(self.accent_brightness) {
            rows.push(("Foreground brightness", steps));
        }
        if let Some(steps) = steps(self.background_brightness) {
            rows.push(("Background brightness", steps));
        }
        rows.push(("Canvas grid", self.grid.label().to_owned()));
        rows.push(("Properties panel", self.panels.label().to_owned()));
        rows.push(("Last new diagram type", self.new_type.label().to_owned()));
        rows
    }
}

/// A brightness's steps in each theme, such as "Light +2, Dark -1", leaving out a theme at 0;
/// none when both are.
fn steps(brightness: Brightness) -> Option<String> {
    let parts: Vec<String> = [("Light", brightness.light), ("Dark", brightness.dark)]
        .into_iter()
        .filter(|(_, steps)| *steps != 0)
        .map(|(theme, steps)| format!("{theme} {steps:+}"))
        .collect();
    (!parts.is_empty()).then(|| parts.join(", "))
}

/// The angle, in degrees, of the light across the logo's tile `elapsed` seconds after the
/// dialog opened: turning from 125° to 235° over 2.2 seconds, after 0.15, easing in and out,
/// as the prototype's.
pub fn shade_angle(elapsed: f64) -> f64 {
    const FROM: f64 = 125.0;
    const TO: f64 = 235.0;
    FROM + (TO - FROM) * sweep(elapsed)
}

/// How far, in points, the logo's shadows fall to the right `elapsed` seconds after the dialog
/// opened: from 8 to -8 in step with [`shade_angle`], so they move opposite the light.
pub fn shadow_x(elapsed: f64) -> f64 {
    const FROM: f64 = 8.0;
    const TO: f64 = -8.0;
    FROM + (TO - FROM) * sweep(elapsed)
}

/// How far along the logo's light has turned, from 0 to 1: over 2.2 seconds, after 0.15,
/// easing in and out, close to the prototype's cubic-bezier(0.37, 0, 0.63, 1), a sine's ease.
fn sweep(elapsed: f64) -> f64 {
    let t = ((elapsed - 0.15) / 2.2).clamp(0.0, 1.0);
    (1.0 - (std::f64::consts::PI * t).cos()) / 2.0
}

/// How far along a CSS `linear-gradient` at `angle` degrees the point `(x, y)` is in a box
/// `width` by `height`, from 0 at its start to 1 at its end: 0° runs up, 90° to the right, and
/// the line is as long as reaches the box's far corners.
pub fn gradient_at(angle: f64, width: f64, height: f64, x: f64, y: f64) -> f64 {
    let (sin, cos) = angle.to_radians().sin_cos();
    let length = (width * sin).abs() + (height * cos).abs();
    if length == 0.0 {
        return 0.0;
    }
    let along = (x - width / 2.0) * sin - (y - height / 2.0) * cos;
    (along / length + 0.5).clamp(0.0, 1.0)
}

/// One file the app keeps its data in: its name, what it holds, its size in bytes, and where
/// it is.
pub struct Stored {
    pub name: String,
    pub holds: String,
    pub bytes: u64,
    pub path: PathBuf,
}

/// The files the app keeps its data in: the database in use, with its journal, and the
/// settings file, when it's been written.
pub fn stored(database: &Path, diagrams: usize, zooms: usize) -> Vec<Stored> {
    let size = |path: &Path| std::fs::metadata(path).map_or(0, |m| m.len());
    // SQLite's write-ahead log and its index hold changes not yet moved into the database.
    let journal: u64 = ["-wal", "-shm"]
        .iter()
        .map(|suffix| {
            let mut name = database.as_os_str().to_owned();
            name.push(suffix);
            size(Path::new(&name))
        })
        .sum();
    let mut files = vec![Stored {
        name: file_name(database),
        holds: count(diagrams, "diagram", "diagrams"),
        bytes: size(database) + journal,
        path: database.to_owned(),
    }];
    if let Some(settings) = settings_file().filter(|f| f.exists()) {
        files.push(Stored {
            name: file_name(&settings),
            holds: format!(
                "Settings and {}",
                count(zooms, "remembered zoom", "remembered zooms")
            ),
            bytes: size(&settings),
            path: settings,
        });
    }
    files
}

/// Where eframe keeps the app's settings, and egui's memory, such as the grid and the zooms.
/// When `ARCH_HIERO_DB` chose a scratch database, they sit beside it, as `<db>.app.ron`, so a
/// test run never reads or changes the user's own.
pub fn settings_file() -> Option<PathBuf> {
    match std::env::var_os("ARCH_HIERO_DB") {
        Some(db) => Some(scratch_settings(Path::new(&db))),
        None => eframe::storage_dir(crate::APP_ID).map(|dir| dir.join("app.ron")),
    }
}

/// The settings file kept beside a scratch database.
fn scratch_settings(db: &Path) -> PathBuf {
    let mut name = db.as_os_str().to_owned();
    name.push(".app.ron");
    PathBuf::from(name)
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// `n` and the noun, such as "1 diagram" or "3 diagrams".
pub fn count(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

/// A size for reading, such as "420 B", "12.4 KB", or "3.20 MB".
pub fn format_bytes(bytes: u64) -> String {
    #[expect(clippy::cast_precision_loss, reason = "a size for reading")]
    let value = bytes as f64;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", value / 1024.0)
    } else {
        format!("{:.2} MB", value / (1024.0 * 1024.0))
    }
}

/// What the files hold in all, such as "1.2 MB (2 files)", or "Empty" when there's nothing.
pub fn summary(files: &[Stored]) -> String {
    let total: u64 = files.iter().map(|f| f.bytes).sum();
    if total == 0 {
        return "Empty".into();
    }
    format!(
        "{} ({})",
        format_bytes(total),
        count(files.len(), "file", "files")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scratch_databases_settings_sit_beside_it() {
        assert_eq!(
            scratch_settings(Path::new("/tmp/x/test.sqlite3")),
            PathBuf::from("/tmp/x/test.sqlite3.app.ron")
        );
    }

    fn settings() -> Settings {
        Settings {
            theme: egui::ThemePreference::System,
            accent_brightness: Brightness::default(),
            background_brightness: Brightness::default(),
            grid: hiero_editor::editor::GridMode::Dots,
            panels: hiero_editor::editor::Panels::default(),
            new_type: DiagramTypeId::by_label()[0],
        }
    }

    #[test]
    fn the_settings_are_listed_by_name_leaving_out_unchanged_brightnesses() {
        let rows = settings().rows();
        let names: Vec<&str> = rows.iter().map(|(name, _)| *name).collect();
        assert_eq!(
            names,
            [
                "Theme",
                "Canvas grid",
                "Properties panel",
                "Last new diagram type"
            ]
        );
        assert_eq!(rows[0].1, "System");
        assert_eq!(rows[1].1, "Dots");
    }

    #[test]
    fn brightness_is_shown_in_steps_for_each_theme_changed() {
        let rows = Settings {
            theme: egui::ThemePreference::Dark,
            accent_brightness: Brightness { light: 2, dark: 0 },
            background_brightness: Brightness { light: 0, dark: -1 },
            grid: hiero_editor::editor::GridMode::Lines,
            ..settings()
        }
        .rows();
        assert_eq!(rows[0], ("Theme", "Dark".to_owned()));
        assert_eq!(rows[1], ("Foreground brightness", "Light +2".to_owned()));
        assert_eq!(rows[2], ("Background brightness", "Dark -1".to_owned()));
        assert_eq!(rows[3], ("Canvas grid", "Lines".to_owned()));
    }

    #[test]
    fn the_logos_light_turns_from_125_to_235_degrees() {
        assert!((shade_angle(0.0) - 125.0).abs() < 1e-9);
        assert!((shade_angle(0.15 + 1.1) - 180.0).abs() < 1e-9);
        assert!((shade_angle(10.0) - 235.0).abs() < 1e-9);
    }

    #[test]
    fn the_logos_shadows_move_opposite_its_light() {
        assert!((shadow_x(0.0) - 8.0).abs() < 1e-9);
        assert!(shadow_x(0.15 + 1.1).abs() < 1e-9);
        assert!((shadow_x(10.0) + 8.0).abs() < 1e-9);
    }

    #[test]
    fn a_gradient_runs_corner_to_corner_along_its_angle() {
        // 180° runs down: the top is its start and the bottom its end.
        assert!(gradient_at(180.0, 100.0, 50.0, 30.0, 0.0).abs() < 1e-9);
        assert!((gradient_at(180.0, 100.0, 50.0, 30.0, 50.0) - 1.0).abs() < 1e-9);
        // 90° runs to the right.
        assert!((gradient_at(90.0, 100.0, 50.0, 75.0, 10.0) - 0.75).abs() < 1e-9);
        // At 135°, the top-left corner starts it and the bottom-right ends it.
        assert!(gradient_at(135.0, 80.0, 80.0, 0.0, 0.0).abs() < 1e-9);
        assert!((gradient_at(135.0, 80.0, 80.0, 80.0, 80.0) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn sizes_are_read_in_bytes_kilobytes_and_megabytes() {
        assert_eq!(format_bytes(420), "420 B");
        assert_eq!(format_bytes(12_700), "12.4 KB");
        assert_eq!(format_bytes(3_355_443), "3.20 MB");
    }

    #[test]
    fn the_database_is_listed_with_its_journal_and_its_diagrams() {
        let dir = std::env::temp_dir().join(format!("hiero-about-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let database = dir.join("diagrams.sqlite3");
        std::fs::write(&database, [0; 100]).unwrap();
        std::fs::write(dir.join("diagrams.sqlite3-wal"), [0; 20]).unwrap();
        let files = stored(&database, 1, 0);
        assert_eq!(files[0].name, "diagrams.sqlite3");
        assert_eq!(files[0].holds, "1 diagram");
        assert_eq!(files[0].bytes, 120);
        assert_eq!(summary(&files[..1]), "120 B (1 file)");
        assert_eq!(summary(&[]), "Empty");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
