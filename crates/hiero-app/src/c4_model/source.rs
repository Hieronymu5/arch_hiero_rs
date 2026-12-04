//! The DSL and JSON tabs: the model written as Structurizr DSL, or as a workspace's JSON, with
//! its syntax coloured. While editing, what's typed, or a workspace opened from files, can be
//! applied in the model's place; where elements are in the views is kept from the model it
//! replaces. Follows the prototype's `model-source.ts`.

use std::collections::BTreeMap;
use std::sync::Arc;

use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, RichText, Ui};
use hiero_core::structurizr::dsl::highlight::{Token, TokenKind, highlight_dsl, highlight_json};
use hiero_core::structurizr::dsl::parse_dsl;
use hiero_core::structurizr::layout::merge_layout;
use hiero_core::structurizr::model::{MAX_WORKSPACE_LENGTH, to_stored};
use hiero_core::structurizr::{Workspace, read_workspace_json, write_workspace_json};
use hiero_editor::theme::{copy_button, page_button, palette};

use super::{ModelEditor, Tab};

/// What's typed in the source, and what came of applying it.
#[derive(Debug, Default)]
pub struct SourceState {
    /// The tab and model what's typed was written from, to write it again when either changes.
    written_for: Option<(Tab, u64, String)>,
    written: String,
    text: String,
    problem: Option<String>,
    left_out: Vec<String>,
    replaced: Option<String>,
}

impl SourceState {
    /// Forgets what's typed, so the model's source shows again.
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

/// A workspace read from source, with what was left out.
struct Read {
    workspace: Workspace,
    left_out: Vec<String>,
}

fn read_dsl(text: &str) -> Result<Read, String> {
    parse_dsl(text, None, &BTreeMap::new())
        .map(|r| Read {
            workspace: r.workspace,
            left_out: r.warnings,
        })
        .map_err(|e| format!("The DSL couldn’t be read: {e}."))
}

fn read_json(text: &str) -> Result<Read, String> {
    read_workspace_json(text)
        .map(|r| Read {
            workspace: r.workspace,
            left_out: r.ignored,
        })
        .map_err(|e| format!("The JSON couldn’t be read: {}", e.0))
}

/// The colour a piece of source is drawn in.
pub(crate) fn color_of(kind: Option<TokenKind>, dark: bool, text: Color32) -> Color32 {
    let pick = |light: (u8, u8, u8), night: (u8, u8, u8)| {
        let (r, g, b) = if dark { night } else { light };
        Color32::from_rgb(r, g, b)
    };
    match kind {
        None => text,
        Some(TokenKind::Keyword) => pick((0x1f, 0x4f, 0xb0), (0x7a, 0xb4, 0xff)),
        Some(TokenKind::String) => pick((0x1d, 0x6b, 0x2a), (0x8f, 0xd1, 0x8a)),
        Some(TokenKind::Comment) => pick((0x6a, 0x73, 0x7d), (0x8b, 0x94, 0x9e)),
        Some(TokenKind::Operator) => pick((0x8a, 0x1f, 0x8a), (0xe0, 0x8c, 0xe0)),
        Some(TokenKind::Key) => pick((0x0b, 0x5c, 0x86), (0x79, 0xc0, 0xff)),
        Some(TokenKind::Color | TokenKind::Literal) => pick((0x9a, 0x47, 0x00), (0xff, 0xb8, 0x6c)),
    }
}

/// `tokens` as a layout job in the monospace font.
pub(crate) fn job_of(tokens: &[Token], ui: &Ui, wrap: f32) -> LayoutJob {
    let font = egui::TextStyle::Monospace.resolve(ui.style());
    let dark = ui.visuals().dark_mode;
    let text = palette(ui).text;
    let mut job = LayoutJob::default();
    for token in tokens {
        job.append(
            &token.text,
            0.0,
            TextFormat::simple(font.clone(), color_of(token.kind, dark, text)),
        );
    }
    job.wrap.max_width = wrap;
    job
}

/// The space for the line numbers, left of the source.
const GUTTER: f32 = 40.0;
/// The room between a source editor's frame and what's in it.
const PADDING: i8 = 8;

/// A source editor: `text` in a frame with a `border`, a little room inside it, and each line's
/// number left of it, the line `error_line` (from 1) marked. `layouter` mustn't wrap lines, so
/// each row is a line. Scrolls both ways.
pub(crate) fn source_editor(
    ui: &mut Ui,
    text: &mut String,
    interactive: bool,
    layouter: &mut dyn FnMut(&Ui, &dyn egui::TextBuffer, f32) -> Arc<egui::Galley>,
    border: Color32,
    error_line: Option<usize>,
) -> egui::text_edit::TextEditOutput {
    egui::Frame::new()
        .stroke(egui::Stroke::new(1.0, border))
        .corner_radius(6)
        .inner_margin(egui::Margin::same(PADDING))
        .show(ui, |ui| {
            egui::ScrollArea::both()
                .auto_shrink(false)
                .show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        ui.add_space(GUTTER);
                        let output = egui::TextEdit::multiline(text)
                            .code_editor()
                            .frame(egui::Frame::NONE)
                            .interactive(interactive)
                            .desired_width(f32::INFINITY)
                            .desired_rows(30)
                            .layouter(layouter)
                            .show(ui);
                        numbers_and_error(ui, &output, error_line);
                        output
                    })
                    .inner
                })
                .inner
        })
        .inner
}

/// Each line's number, left of the source, and a band over the line `error_line`. Only the
/// rows in view are numbered.
fn numbers_and_error(ui: &Ui, output: &egui::text_edit::TextEditOutput, error_line: Option<usize>) {
    let colors = palette(ui);
    let font = egui::TextStyle::Monospace.resolve(ui.style());
    let painter = ui.painter();
    let clip = ui.clip_rect();
    let mut line = 1;
    let mut starts_line = true;
    for row in &output.galley.rows {
        let rect = row.rect().translate(output.galley_pos.to_vec2());
        if starts_line && rect.bottom() >= clip.top() && rect.top() <= clip.bottom() {
            painter.text(
                egui::pos2(output.galley_pos.x - 10.0, rect.center().y),
                egui::Align2::RIGHT_CENTER,
                line.to_string(),
                font.clone(),
                colors.text_muted,
            );
            if error_line == Some(line) {
                let band = egui::Rect::from_x_y_ranges(
                    (output.galley_pos.x - GUTTER)..=clip.right(),
                    rect.y_range(),
                );
                painter.rect_filled(band, 0.0, colors.error.gamma_multiply(0.18));
                painter.rect_filled(
                    egui::Rect::from_min_size(band.min, egui::vec2(4.0, band.height())),
                    0.0,
                    colors.error,
                );
            }
        }
        starts_line = row.ends_with_newline;
        if row.ends_with_newline {
            line += 1;
        }
    }
}

impl ModelEditor {
    pub(super) fn source_ui(&mut self, ui: &mut Ui) {
        let json = self.tab == Tab::Json;
        let fingerprint = (
            self.tab,
            self.generation,
            to_stored(&self.workspace).to_string(),
        );
        if self.source.written_for.as_ref() != Some(&fingerprint) {
            let shown = self.source_workspace();
            let written = if json {
                write_workspace_json(&shown)
            } else {
                hiero_registry::c4_model::model_dsl(&shown).0
            };
            // What's typed and not applied is kept while the model's the same.
            let typed = self.source.text != self.source.written;
            self.source.written.clone_from(&written);
            if !typed
                || self
                    .source
                    .written_for
                    .as_ref()
                    .is_none_or(|(t, ..)| *t != self.tab)
            {
                self.source.text = written;
            }
            self.source.written_for = Some(fingerprint);
        }
        let format = if json { "JSON" } else { "DSL" };
        // A message, if there's one, then the source, right under the tabs.
        let message = self.source.problem.is_some() || self.source.replaced.is_some();
        if let Some(problem) = &self.source.problem {
            ui.label(RichText::new(problem).color(palette(ui).error));
        } else if let Some(from) = &self.source.replaced {
            if self.source.left_out.is_empty() {
                ui.label(RichText::new(format!("The model was replaced{from}.")).weak());
            } else {
                ui.label(
                    RichText::new(format!(
                        "The model was replaced{from}, but some of it was left out:"
                    ))
                    .weak(),
                );
                for each in &self.source.left_out {
                    ui.label(RichText::new(format!("• {each}")).weak().small());
                }
            }
        }
        if message {
            ui.add_space(6.0);
        }
        let mut layouter =
            |ui: &Ui, text: &dyn egui::TextBuffer, _wrap: f32| -> Arc<egui::Galley> {
                let tokens = if json {
                    highlight_json(text.as_str())
                } else {
                    highlight_dsl(text.as_str())
                };
                // Made before the fonts are locked, as it reads the theme from the context. Lines
                // aren't wrapped, so each is a row, beside its number.
                let job = job_of(&tokens, ui, f32::INFINITY);
                ui.fonts_mut(|f| f.layout_job(job))
            };
        let area = ui.available_rect_before_wrap();
        let border = if self.source.problem.is_some() {
            palette(ui).error
        } else {
            palette(ui).input_border
        };
        source_editor(
            ui,
            &mut self.source.text,
            !self.viewing,
            &mut layouter,
            border,
            None,
        );
        // Copy, in the source's top-right corner, over it.
        let size = egui::vec2(36.0, 32.0);
        let corner = egui::Rect::from_min_size(
            egui::pos2(area.right() - size.x - 18.0, area.top() + 8.0),
            size,
        );
        let copy = ui
            .scope_builder(egui::UiBuilder::new().max_rect(corner), |ui| {
                copy_button(ui, &format!("Copy the {format}"), size)
            })
            .inner;
        if copy.clicked() {
            ui.ctx().copy_text(self.source.text.clone());
            self.notice = Some(format!("{format} copied to the clipboard."));
        }
    }

    /// While the source is edited, on the toolbar: Apply what's typed in the model's place,
    /// Undo Changes to what's typed, and Upload File to replace the model with a workspace's.
    pub(super) fn source_toolbar(&mut self, ui: &mut Ui) {
        let json = self.tab == Tab::Json;
        let format = if json { "JSON" } else { "DSL" };
        let changed = self.source.text != self.source.written;
        if ui
            .add_enabled_ui(changed, |ui| page_button(ui, "Apply", false))
            .inner
            .on_hover_text(format!("Replace the model with the {format} typed"))
            .clicked()
        {
            let read = if json {
                read_json(&self.source.text)
            } else {
                read_dsl(&self.source.text)
            };
            self.use_read(read, String::new());
        }
        if ui
            .add_enabled_ui(changed, |ui| page_button(ui, "Undo Changes", false))
            .inner
            .on_hover_text(format!(
                "Put back the {format} as it was before it was changed"
            ))
            .clicked()
        {
            self.source.text.clone_from(&self.source.written);
            self.source.problem = None;
        }
        if page_button(ui, "Upload File", false)
            .on_hover_text(
                "Replace the model with a workspace.dsl, with the files it includes, a workspace.json, or a zip of them",
            )
            .clicked()
        {
            self.open_source_files();
        }
    }

    /// Puts `read` in the model's place, keeping where elements are from the model it replaces,
    /// unless it can't be read or is too big to keep.
    fn use_read(&mut self, read: Result<Read, String>, from: String) {
        match read {
            Err(problem) => self.source.problem = Some(problem),
            Ok(read) => {
                let next = merge_layout(read.workspace, &self.workspace);
                if to_stored(&next).to_string().len() > MAX_WORKSPACE_LENGTH {
                    self.source.problem =
                        Some("The workspace is too big: it can be at most 5 MB.".into());
                    return;
                }
                self.source.problem = None;
                self.source.left_out = read.left_out;
                self.source.replaced = Some(from);
                self.commit(next, None);
                // The source is written again from the model now.
                self.source.written_for = None;
                self.source.text.clear();
                self.source.written.clear();
            }
        }
    }

    /// Asks for a workspace's files, and puts the workspace in them in the model's place.
    fn open_source_files(&mut self) {
        let Some(paths) = rfd::FileDialog::new()
            .add_filter("Structurizr workspace", &["dsl", "json", "zip"])
            .add_filter("Any file", &["*"])
            .pick_files()
        else {
            return;
        };
        let mut files = Vec::new();
        for path in &paths {
            match std::fs::read(path) {
                Ok(bytes) => files.push((
                    path.file_name()
                        .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
                    bytes,
                )),
                Err(e) => {
                    self.source.problem = Some(format!("The files couldn’t be read. {e}"));
                    return;
                }
            }
        }
        let read = hiero_registry::import_files::read_import_files(&files);
        let result = match read {
            Ok(hiero_registry::import_files::ImportSource::Workspace(source)) => {
                let mut left_out = source.warnings.clone();
                left_out.extend(source.ignored.iter().cloned());
                Ok((
                    Read {
                        workspace: source.workspace.clone(),
                        left_out,
                    },
                    format!(" from {}", source.file_name),
                ))
            }
            Ok(_) => Err("Choose a workspace.dsl, a workspace.json, or a zip of them.".to_owned()),
            Err(e) => Err(e),
        };
        match result {
            Ok((read, from)) => self.use_read(Ok(read), from),
            Err(problem) => self.source.problem = Some(problem),
        }
    }
}
