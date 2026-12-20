//! A sequence diagram's page: its editor, and, while viewing, a DSL tab beside it showing the
//! diagram in js-sequence-diagrams DSL, which can be edited, or replaced from a file, while
//! editing, Save putting what's typed in the diagram's place. Follows the prototype's
//! `sequence-diagram.ts` and `sequence-dsl.ts`.

use std::collections::BTreeMap;
use std::sync::Arc;

use egui::{RichText, Ui};
use hiero_core::model::{DiagramId, ElementId, LineWeight};
use hiero_core::scene::Scene;
use hiero_core::stored::{ContentError, StoredContent};
use hiero_core::structurizr::model::MAX_WORKSPACE_LENGTH;
use hiero_editor::formatting::{Format, Formatting};
use hiero_editor::theme::{bar_tab, copy_button, page_button, palette};
use hiero_editor::{Change, DiagramEditor, DiagramRequest, Editor};
use hiero_registry::sequence_dsl::{
    DashedFilled, DslError, ParsedDsl, apply, find_dashed_filled, highlight, parse_dsl, write_dsl,
};
use hiero_sequence::Sequence;

use crate::c4_model::source::{job_of, source_editor};

/// What the page shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Diagram,
    Dsl,
}

/// A sequence diagram's editor, with its DSL.
pub struct SequencePage {
    editor: Editor<Sequence>,
    tab: Tab,
    /// The diagram's name, the DSL's title.
    name: String,
    /// A new name from the DSL's title, for the app to take.
    renamed: Option<String>,
    /// The DSL as the diagram is now, and as typed.
    written: String,
    text: String,
    /// Why what's typed, or a file, couldn't be read.
    problem: Option<DslError>,
    /// What came of the last file or DSL applied.
    message: Option<String>,
    notice: Option<String>,
}

impl SequencePage {
    pub fn new(editor: Editor<Sequence>, name: &str) -> Self {
        Self {
            editor,
            tab: Tab::Diagram,
            name: name.to_owned(),
            renamed: None,
            written: String::new(),
            text: String::new(),
            problem: None,
            message: None,
            notice: None,
        }
    }

    /// Shows the tab named "diagram" or "dsl", such as for checking the page.
    pub fn show_tab_named(&mut self, name: &str) {
        if name.eq_ignore_ascii_case("dsl") {
            self.tab = Tab::Dsl;
        } else if name.eq_ignore_ascii_case("diagram") {
            self.tab = Tab::Diagram;
        }
    }

    /// Types `text` in the DSL, as checking the page does.
    #[cfg(test)]
    pub fn type_dsl(&mut self, text: &str) {
        self.write_again();
        text.clone_into(&mut self.text);
    }

    fn edited(&self) -> bool {
        self.text != self.written
    }

    /// Writes the DSL again from the diagram, keeping what's typed unless it's what was
    /// written before.
    fn write_again(&mut self) {
        let now = write_dsl(
            &self.name,
            self.editor.eng.elements(),
            self.editor.eng.connections(),
        );
        if now != self.written {
            if !self.edited() {
                self.text.clone_from(&now);
            }
            self.written = now;
        }
    }

    /// Forgets what's typed, so the diagram's DSL shows again.
    fn revert(&mut self) {
        self.text.clone_from(&self.written);
        self.problem = None;
        self.message = None;
    }

    /// Puts `parsed` in the diagram's place, as one change, its title as the diagram's name.
    fn use_parsed(&mut self, parsed: &ParsedDsl) {
        self.editor.act(None, |eng| apply(eng, parsed));
        if let Some(title) = &parsed.title
            && *title != self.name
        {
            self.name.clone_from(title);
            self.renamed = Some(title.clone());
        }
        self.problem = None;
        // What's typed is written again from the diagram, as it now is.
        self.written.clear();
        self.text.clear();
        self.write_again();
    }

    /// Asks for a .txt or .dsl file, and puts the diagram in it in this one's place, reading
    /// dashed arrows with a filled head as returns.
    fn open_file(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Sequence diagram DSL", &["txt", "dsl"])
            .pick_file()
        else {
            return;
        };
        self.problem = None;
        self.message = None;
        let file = path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let has_extension = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("txt") || e.eq_ignore_ascii_case("dsl"));
        if !has_extension {
            self.problem = Some(DslError::new(
                "Choose a .txt or .dsl sequence diagram file.",
            ));
            return;
        }
        let content = match std::fs::metadata(&path) {
            Ok(m) if m.len() > MAX_WORKSPACE_LENGTH as u64 => {
                Err("The file is too big: it can be at most 5 MB.".to_owned())
            }
            _ => std::fs::read_to_string(&path)
                .map_err(|e| format!("The file couldn’t be read. {e}")),
        };
        let content = match content {
            Ok(content) => content,
            Err(message) => {
                self.problem = Some(DslError::new(message));
                return;
            }
        };
        match parse_dsl(&content, DashedFilled::Convert) {
            Err(problem) => {
                self.text = content;
                self.problem = Some(problem);
            }
            Ok(parsed) => {
                self.use_parsed(&parsed);
                let converted = match parsed.converted_dashed {
                    0 => String::new(),
                    1 => " and converted 1 dashed filled arrow (-->) to return (-->>)".into(),
                    n => format!(" and converted {n} dashed filled arrows (-->) to return (-->>)"),
                };
                let mut message = format!("Loaded {file}{converted}.");
                for each in &parsed.left_out {
                    message.push(' ');
                    message.push_str(each);
                }
                self.message = Some(message);
            }
        }
    }

    fn tabs_ui(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.add_space(f32::from(hiero_editor::theme::CONTENT_INSET) + 8.0);
            ui.spacing_mut().item_spacing.x = 2.0;
            for (tab, label, hint) in [
                (Tab::Diagram, "Diagram", "The diagram"),
                (
                    Tab::Dsl,
                    "DSL",
                    "The diagram in js-sequence-diagrams DSL, to copy, or to edit with Edit",
                ),
            ] {
                if bar_tab(ui, label, self.tab == tab)
                    .on_hover_text(hint)
                    .clicked()
                {
                    self.tab = tab;
                }
            }
        });
    }

    fn dsl_ui(&mut self, ui: &mut Ui) {
        self.write_again();
        let viewing = self.editor.viewing();
        let colors = palette(ui);
        // While typing, a dashed arrow with a filled head shows as an error at once.
        let live = (!viewing && self.problem.is_none())
            .then(|| find_dashed_filled(&self.text))
            .flatten();
        let problem = self.problem.as_ref().or(live.as_ref()).cloned();
        let hint = if viewing {
            "The diagram in js-sequence-diagrams DSL. Choose Edit to change it or paste another."
        } else {
            // A zero-width non-joiner in each arrow, so the font doesn't join it into one.
            "Use participant, -\u{200c}> (call), -\u{200c}>> (async), and --\u{200c}>> (return); Save puts what’s typed in the diagram’s place. Use Note left of, right of, or over A[,B]: for notes, and \\n for more lines in a note or a description."
        };
        ui.label(RichText::new(hint).weak());
        if let Some(problem) = &problem {
            ui.label(RichText::new(&problem.message).color(colors.error));
        } else if let Some(message) = &self.message {
            ui.label(RichText::new(message).weak());
        }
        ui.add_space(6.0);
        let mut layouter =
            |ui: &Ui, text: &dyn egui::TextBuffer, _wrap: f32| -> Arc<egui::Galley> {
                // Lines aren't wrapped, so each is a row, beside its number.
                let job = job_of(&highlight(text.as_str()), ui, f32::INFINITY);
                ui.fonts_mut(|f| f.layout_job(job))
            };
        let area = ui.available_rect_before_wrap();
        let error_line = problem.as_ref().and_then(|p| p.line);
        let border = if problem.is_some() {
            colors.error
        } else {
            colors.input_border
        };
        let output = source_editor(
            ui,
            &mut self.text,
            !viewing,
            &mut layouter,
            border,
            error_line,
        );
        if output.response.changed() {
            self.problem = None;
            self.message = None;
        }
        // Copy, in the DSL's top-right corner, over it.
        let size = egui::vec2(36.0, 32.0);
        let corner = egui::Rect::from_min_size(
            egui::pos2(area.right() - size.x - 18.0, area.top() + 8.0),
            size,
        );
        let copy = ui
            .scope_builder(egui::UiBuilder::new().max_rect(corner), |ui| {
                copy_button(ui, "Copy the DSL", size)
            })
            .inner;
        if copy.clicked() {
            ui.ctx().copy_text(self.text.clone());
            self.notice = Some("DSL copied to the clipboard.".into());
        }
    }
}

impl DiagramEditor for SequencePage {
    fn ui(&mut self, ui: &mut Ui) {
        if self.editor.viewing() {
            ui.add_space(6.0);
            self.tabs_ui(ui);
            ui.add_space(6.0);
        }
        match self.tab {
            Tab::Diagram => self.editor.ui(ui),
            Tab::Dsl => {
                let inset = hiero_editor::theme::CONTENT_INSET + 8;
                egui::Frame::new()
                    .inner_margin(egui::Margin {
                        left: inset,
                        right: 16,
                        top: if self.editor.viewing() { 0 } else { 8 },
                        bottom: 8,
                    })
                    .show(ui, |ui| self.dsl_ui(ui));
            }
        }
    }

    /// While the DSL is edited: Undo Changes to what's typed, and Upload File to replace the
    /// diagram with a file's.
    fn canvas_selection(&self) -> Option<bool> {
        (self.tab == Tab::Diagram)
            .then(|| self.editor.canvas_selection())
            .flatten()
    }

    fn formatting(&self) -> Formatting {
        if self.tab == Tab::Diagram {
            self.editor.formatting()
        } else {
            Formatting::default()
        }
    }

    fn apply_format(&mut self, format: &Format) {
        if self.tab == Tab::Diagram {
            self.editor.apply_format(format);
        }
    }

    fn toolbar_ui(&mut self, ui: &mut Ui) {
        if self.editor.viewing() || self.tab != Tab::Dsl {
            return;
        }
        if ui
            .add_enabled_ui(self.edited(), |ui| page_button(ui, "Undo Changes", false))
            .inner
            .on_hover_text("Put back the DSL as it was before it was changed")
            .clicked()
        {
            self.revert();
        }
        if page_button(ui, "Upload File", false)
            .on_hover_text("Replace the diagram from a .txt or .dsl sequence diagram file")
            .clicked()
        {
            self.open_file();
        }
    }

    fn apply_typed(&mut self) -> bool {
        if self.editor.viewing() || self.tab != Tab::Dsl {
            return true;
        }
        self.write_again();
        if !self.edited() {
            return true;
        }
        match parse_dsl(&self.text, DashedFilled::Error) {
            Err(problem) => {
                self.problem = Some(problem);
                false
            }
            Ok(parsed) => {
                self.use_parsed(&parsed);
                self.message = (!parsed.left_out.is_empty()).then(|| parsed.left_out.join(" "));
                if let Some(message) = &self.message {
                    self.notice = Some(message.clone());
                }
                true
            }
        }
    }

    fn take_name(&mut self) -> Option<String> {
        self.renamed.take()
    }

    fn set_meta(&mut self, name: &str, description: Option<&str>) {
        name.clone_into(&mut self.name);
        DiagramEditor::set_meta(&mut self.editor, name, description);
    }

    fn take_details(&mut self) -> Option<hiero_editor::editor::DetailsEdit> {
        DiagramEditor::take_details(&mut self.editor)
    }

    fn take_changes(&mut self) -> Vec<Change> {
        self.editor.take_changes()
    }

    fn content(&self) -> StoredContent {
        self.editor.content()
    }

    fn replace_content(&mut self, content: &StoredContent) -> Result<(), ContentError> {
        self.editor.replace_content(content)
    }

    fn set_colors(&mut self, overrides: &BTreeMap<String, String>) {
        DiagramEditor::set_colors(&mut self.editor, overrides);
    }

    fn set_line_weight(&mut self, weight: LineWeight) {
        DiagramEditor::set_line_weight(&mut self.editor, weight);
    }

    fn set_settings(&mut self, settings: hiero_core::engine::DiagramSettings) {
        DiagramEditor::set_settings(&mut self.editor, settings);
    }

    fn scene(&self) -> Scene {
        DiagramEditor::scene(&self.editor)
    }

    fn has_content(&self) -> bool {
        DiagramEditor::has_content(&self.editor)
    }

    fn show_help(&mut self) -> &mut bool {
        DiagramEditor::show_help(&mut self.editor)
    }

    fn viewing(&self) -> bool {
        self.editor.viewing()
    }

    /// Editing starts and ends on the tab showing; what's typed and not applied is forgotten.
    fn set_viewing(&mut self, viewing: bool) {
        DiagramEditor::set_viewing(&mut self.editor, viewing);
        self.revert();
    }

    fn set_legend_version(&mut self, version: &str) {
        DiagramEditor::set_legend_version(&mut self.editor, version);
    }

    fn set_tags(
        &mut self,
        tags: &[hiero_core::tags::DiagramTag],
        scenes: &[hiero_core::tags::DiagramScene],
    ) {
        DiagramEditor::set_tags(&mut self.editor, tags, scenes);
    }

    fn zoom_by(&mut self, steps: i32) {
        DiagramEditor::zoom_by(&mut self.editor, steps);
    }

    fn reset_zoom(&mut self) {
        DiagramEditor::reset_zoom(&mut self.editor);
    }

    fn set_zoom_percent(&mut self, percent: u32) {
        DiagramEditor::set_zoom_percent(&mut self.editor, percent);
    }

    fn tag_names(&self) -> Vec<(String, String)> {
        DiagramEditor::tag_names(&self.editor)
    }

    fn applying_tag(&self) -> Option<String> {
        DiagramEditor::applying_tag(&self.editor)
    }

    fn apply_tag(&mut self, id: Option<&str>) {
        DiagramEditor::apply_tag(&mut self.editor, id);
    }

    fn zoom_percent(&self) -> u32 {
        DiagramEditor::zoom_percent(&self.editor)
    }

    fn zoom_to_remember(&self) -> Option<u32> {
        DiagramEditor::zoom_to_remember(&self.editor)
    }

    fn fit_when_first_viewed(&mut self) {
        DiagramEditor::fit_when_first_viewed(&mut self.editor);
    }

    fn can_zoom(&self) -> (bool, bool) {
        DiagramEditor::can_zoom(&self.editor)
    }

    fn announcement(&self) -> &str {
        DiagramEditor::announcement(&self.editor)
    }

    fn set_announcement(&mut self, text: String) {
        DiagramEditor::set_announcement(&mut self.editor, text);
    }

    fn take_notice(&mut self) -> Option<String> {
        self.notice
            .take()
            .or_else(|| DiagramEditor::take_notice(&mut self.editor))
    }

    fn set_diagram_names(&mut self, names: BTreeMap<DiagramId, String>) {
        DiagramEditor::set_diagram_names(&mut self.editor, names);
    }

    fn take_request(&mut self) -> Option<DiagramRequest> {
        DiagramEditor::take_request(&mut self.editor)
    }

    fn link_diagram(&mut self, element: &ElementId, diagram: Option<DiagramId>) -> bool {
        DiagramEditor::link_diagram(&mut self.editor, element, diagram)
    }

    fn select_by_label(&mut self, label: &str) {
        DiagramEditor::select_by_label(&mut self.editor, label);
    }

    fn can_lay_out(&self) -> bool {
        DiagramEditor::can_lay_out(&self.editor)
    }

    fn lay_out_again(&mut self) {
        DiagramEditor::lay_out_again(&mut self.editor);
    }

    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}
