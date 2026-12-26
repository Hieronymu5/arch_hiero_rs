//! `DiagramEditor` implementation and tree-button widget for C4 models.

use super::{
    BTreeMap, Change, ContentError, DiagramEditor, DiagramId, DiagramRequest, ElementId, Format,
    Formatting, LineWeight, ModelEditor, Scene, StoredContent, TREE_NAME_SIZE, TREE_TYPE_SIZE, Tab,
    Ui, Value, WORKSPACE_FIELD, from_stored, index_model, palette, view_name,
};

impl DiagramEditor for ModelEditor {
    fn ui(&mut self, ui: &mut Ui) {
        // What's shown is drawn before a click on it is handled, such as choosing in the tree,
        // so a change waits for the next frame, which comes only when the pointer moves:
        // another is asked for.
        let before = self.shown_state();
        self.page_ui(ui);
        if self.shown_state() != before {
            ui.ctx().request_repaint();
        }
    }

    fn take_changes(&mut self) -> Vec<Change> {
        std::mem::take(&mut self.outbox)
    }

    fn content(&self) -> StoredContent {
        StoredContent::default()
    }

    fn replace_content(&mut self, _: &StoredContent) -> Result<(), ContentError> {
        Ok(())
    }

    fn set_colors(&mut self, _: &BTreeMap<String, String>) {}

    fn set_line_weight(&mut self, _: LineWeight) {}

    fn set_settings(&mut self, _: hiero_core::engine::DiagramSettings) {}

    fn scene(&self) -> Scene {
        self.canvas.scene()
    }

    fn has_content(&self) -> bool {
        self.drawn.is_some()
    }

    fn show_help(&mut self) -> &mut bool {
        &mut self.help
    }

    fn viewing(&self) -> bool {
        self.viewing
    }

    fn set_viewing(&mut self, viewing: bool) {
        self.viewing = viewing;
        self.canvas.set_viewing(viewing);
        self.notice = None;
        self.source.clear();
    }

    fn set_legend_version(&mut self, version: &str) {
        self.canvas.set_legend_version(version);
    }

    fn set_tags(
        &mut self,
        _: &[hiero_core::tags::DiagramTag],
        _: &[hiero_core::tags::DiagramScene],
    ) {
    }

    fn zoom_by(&mut self, steps: i32) {
        self.canvas.zoom_by(steps);
    }

    fn reset_zoom(&mut self) {
        self.canvas.reset_zoom();
    }

    fn set_zoom_percent(&mut self, percent: u32) {
        self.canvas.set_zoom_percent(percent);
    }

    fn tag_names(&self) -> Vec<(String, String)> {
        Vec::new()
    }

    fn applying_tag(&self) -> Option<String> {
        None
    }

    fn apply_tag(&mut self, _: Option<&str>) {}

    // On Views, those of the view drawn; none on the other tabs, which draw no view.
    fn perspective_names(&self) -> Vec<String> {
        if self.tab == Tab::Views {
            self.canvas.perspective_names()
        } else {
            Vec::new()
        }
    }

    fn perspective(&self) -> Option<String> {
        self.canvas.perspective().map(str::to_owned)
    }

    fn set_perspective(&mut self, name: Option<&str>) {
        self.canvas.set_perspective(name);
        self.announcement = match name {
            Some(name) => format!("Showing the {name} perspective."),
            None => "Showing no perspective.".into(),
        };
    }

    fn zoom_percent(&self) -> u32 {
        self.canvas.zoom_percent()
    }

    fn zoom_to_remember(&self) -> Option<u32> {
        self.canvas.zoom_to_remember()
    }

    /// Each view is fitted, or drawn at its own zoom, as it's shown (see `keep_view_zoom`).
    fn fit_when_first_viewed(&mut self) {}

    fn keeps_own_zoom(&self) -> bool {
        true
    }

    fn can_zoom(&self) -> (bool, bool) {
        if self.tab == Tab::Views {
            self.canvas.can_zoom()
        } else {
            (false, false)
        }
    }

    fn announcement(&self) -> &str {
        &self.announcement
    }

    fn set_announcement(&mut self, text: String) {
        self.announcement = text;
    }

    fn take_notice(&mut self) -> Option<String> {
        None
    }

    fn set_diagram_names(&mut self, _: BTreeMap<DiagramId, String>) {}

    fn take_request(&mut self) -> Option<DiagramRequest> {
        self.request.take()
    }

    fn go_back(&mut self) -> bool {
        let Some((selected, view)) = self.trail.pop() else {
            return false;
        };
        if let Some(id) = &selected {
            self.expand_to(id);
        }
        self.selected = selected;
        self.selected_relationship = None;
        self.tab = Tab::Views;
        self.view = view;
        self.redraw();
        true
    }

    fn section_title(&self) -> Option<String> {
        // While editing a view, its name, which isn't shown above it.
        let choice = &self.drawn.as_ref()?.choice;
        (!self.viewing && self.tab == Tab::Views).then(|| view_name(&self.workspace, choice))
    }

    fn toolbar_ui(&mut self, ui: &mut Ui) {
        self.model_toolbar(ui);
    }

    /// Only an arrow's line style: a view's elements take their colours from the workspace's
    /// styles.
    fn formatting(&self) -> Formatting {
        if self.viewing || self.tab != Tab::Views || self.drawn.is_none() {
            return Formatting::default();
        }
        Formatting {
            routing: self.canvas.formatting().routing,
            ..Formatting::default()
        }
    }

    /// A view's canvas, the only one the model shows.
    fn canvas_selection(&self) -> Option<bool> {
        if self.tab != Tab::Views || self.drawn.is_none() {
            return None;
        }
        self.canvas.canvas_selection()
    }

    fn apply_format(&mut self, format: &Format) {
        if matches!(format, Format::Routing(_)) && !self.formatting().is_empty() {
            self.canvas.apply_format(format);
        }
    }

    fn link_diagram(&mut self, _: &ElementId, _: Option<DiagramId>) -> bool {
        false
    }

    fn select_by_label(&mut self, label: &str) {
        let index = index_model(&self.workspace);
        if let Some(entry) = index.elements().iter().find(|e| e.name == label) {
            let id = entry.id.clone();
            self.expand_to(&id);
            self.choose(Some(id));
        }
    }

    fn can_lay_out(&self) -> bool {
        !self.viewing && self.tab == Tab::Views && self.drawn.is_some()
    }

    fn lay_out_again(&mut self) {
        self.canvas.lay_out_again();
    }

    fn fields(&self) -> Option<BTreeMap<String, Value>> {
        Some(self.fields_now())
    }

    fn set_fields(&mut self, fields: &BTreeMap<String, Value>) {
        let next = from_stored(fields.get(WORKSPACE_FIELD));
        if next != self.workspace {
            self.workspace = next;
            self.generation += 1;
            self.source.clear();
            self.redraw();
        }
    }

    fn set_meta(&mut self, name: &str, description: Option<&str>) {
        self.name = name.to_owned();
        self.description = description.map(str::to_owned);
    }

    fn take_details(&mut self) -> Option<hiero_editor::editor::DetailsEdit> {
        self.details_typed.take()
    }

    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

/// An element's (or environment's) button in the model tree: its name over its type, the
/// whole of it clickable, as the prototype's. Hovered, it's outlined in the accent; chosen, as
/// a chosen tab is, a thicker outline and the text in the accent, its name bold. Measured
/// first, so the row can put its toggle in the middle beside it.
pub(super) struct TreeButton {
    name: std::sync::Arc<egui::Galley>,
    kind: std::sync::Arc<egui::Galley>,
    size: egui::Vec2,
    selected: bool,
}

impl TreeButton {
    const PADDING: egui::Vec2 = egui::vec2(8.0, 6.0);

    pub(super) fn new(ui: &Ui, name: &str, kind: &str, selected: bool, width: f32) -> Self {
        let width = width.max(Self::PADDING.x * 2.0 + 1.0);
        let wrap = width - Self::PADDING.x * 2.0;
        let name_font = if selected {
            hiero_editor::fonts::bold(TREE_NAME_SIZE)
        } else {
            egui::FontId::proportional(TREE_NAME_SIZE)
        };
        // Without a colour, which is given when it's painted, once hovering is known.
        let layout = |text: &str, font: egui::FontId| {
            ui.painter()
                .layout(text.to_owned(), font, egui::Color32::PLACEHOLDER, wrap)
        };
        let name = layout(name, name_font);
        let kind = layout(kind, egui::FontId::proportional(TREE_TYPE_SIZE));
        let height = name.size().y + kind.size().y + Self::PADDING.y * 2.0;
        Self {
            name,
            kind,
            size: egui::vec2(width, height),
            selected,
        }
    }

    pub(super) fn height(&self) -> f32 {
        self.size.y
    }

    pub(super) fn show(
        self,
        ui: &mut Ui,
        label: &str,
        description: Option<&str>,
    ) -> egui::Response {
        let colors = palette(ui);
        let selected = self.selected;
        let (rect, response) = ui.allocate_exact_size(self.size, egui::Sense::click());
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::TreeItem, true, selected, label)
        });
        if ui.is_rect_visible(rect) {
            let hovered = response.hovered();
            let painter = ui.painter();
            let radius = egui::CornerRadius::same(6);
            let outline = if selected {
                2.0
            } else if hovered {
                1.0
            } else {
                0.0
            };
            if outline > 0.0 {
                painter.rect_stroke(
                    rect,
                    radius,
                    egui::Stroke::new(outline, colors.accent),
                    egui::StrokeKind::Inside,
                );
            }
            if response.has_focus() {
                painter.rect_stroke(
                    rect.expand(2.0),
                    radius,
                    egui::Stroke::new(2.0, colors.accent),
                    egui::StrokeKind::Outside,
                );
            }
            let name_color = if selected || hovered {
                colors.accent
            } else {
                colors.text
            };
            let at = rect.min + Self::PADDING;
            let below = at + egui::vec2(0.0, self.name.size().y);
            painter.galley(at, self.name, name_color);
            painter.galley(below, self.kind, colors.text_muted);
        }
        let mut hint = String::new();
        if let Some(d) = description {
            hint.push_str(d);
        }
        if hint.is_empty() {
            response
        } else {
            response.on_hover_text(hint)
        }
    }
}
