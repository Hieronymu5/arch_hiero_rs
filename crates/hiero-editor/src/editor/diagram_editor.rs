//! The type-erased [`DiagramEditor`] trait used by the app, and its implementation for
//! [`Editor<T>`].

use std::collections::BTreeMap;

use egui::Ui;
use hiero_core::model::{ColorScheme, DiagramId, ElementId, LineWeight};
use hiero_core::scene::Scene;
use hiero_core::stored::{ContentError, StoredContent};

use super::{
    Change, DetailsEdit, DiagramRequest, DiagramView, Drag, Editor, Focus, routing_change,
    zoom_by_keys,
};
use crate::formatting::{Format, Formatting};
use crate::view::{ZOOM_DEFAULT, ZOOM_MAX, ZOOM_MIN};

/// The editor without its diagram type, as the app holds it.
pub trait DiagramEditor {
    fn ui(&mut self, ui: &mut Ui);
    fn take_changes(&mut self) -> Vec<Change>;
    fn content(&self) -> StoredContent;
    fn replace_content(&mut self, content: &StoredContent) -> Result<(), ContentError>;
    fn set_colors(&mut self, overrides: &BTreeMap<String, String>);
    fn set_line_weight(&mut self, weight: LineWeight);
    /// Sets the diagram's sub type and its type's own fields, such as a C4 diagram's
    /// `compact`, which can change how it's drawn and what it allows.
    fn set_settings(&mut self, settings: hiero_core::engine::DiagramSettings);
    fn scene(&self) -> Scene;
    fn has_content(&self) -> bool;
    fn show_help(&mut self) -> &mut bool;
    /// Whether it's only being looked at, with nothing to change.
    fn viewing(&self) -> bool;
    fn set_viewing(&mut self, viewing: bool);
    /// Sets the version the legend shown while viewing names, such as "Version 3".
    fn set_legend_version(&mut self, version: &str);
    /// Sets the diagram's tags and scenes.
    fn set_tags(
        &mut self,
        tags: &[hiero_core::tags::DiagramTag],
        scenes: &[hiero_core::tags::DiagramScene],
    );
    /// Zooms in `steps` steps, or out with `steps` below 0, around the middle of the canvas.
    fn zoom_by(&mut self, steps: i32);
    /// Zooms back to the canvas's own size.
    fn reset_zoom(&mut self);
    /// Draws the canvas `percent` large, within the zoom's limits.
    fn set_zoom_percent(&mut self, percent: u32);
    /// The diagram's tags, as ids and names, in their order.
    fn tag_names(&self) -> Vec<(String, String)>;
    /// The tag being applied by clicking elements, if any.
    fn applying_tag(&self) -> Option<String>;
    /// Starts applying the tag `id` by clicking elements, or stops with `None`.
    fn apply_tag(&mut self, id: Option<&str>);
    /// The names of the perspectives the diagram's elements have, in alphabetical order, for
    /// the toolbar's Perspective button; none for a diagram whose type has no perspectives.
    fn perspective_names(&self) -> Vec<String> {
        Vec::new()
    }
    /// The perspective shown, if any.
    fn perspective(&self) -> Option<String> {
        None
    }
    /// Shows the perspective `name`, or none.
    fn set_perspective(&mut self, _name: Option<&str>) {}
    /// How large the canvas is drawn, as a whole percentage.
    fn zoom_percent(&self) -> u32;
    /// The zoom to remember as the user's own: none while it's the one a scene's camera set.
    fn zoom_to_remember(&self) -> Option<u32>;
    /// Zooms out to fit the diagram when the canvas is first drawn, if it's being viewed then
    /// and doesn't fit: for a diagram with no zoom of its own yet.
    fn fit_when_first_viewed(&mut self);
    /// Whether there's further to zoom in, and further to zoom out.
    fn can_zoom(&self) -> (bool, bool);
    fn announcement(&self) -> &str;
    fn set_announcement(&mut self, text: String);
    /// A message to show, such as why the clipboard couldn't be pasted. Taken once.
    fn take_notice(&mut self) -> Option<String>;
    fn set_diagram_names(&mut self, names: BTreeMap<DiagramId, String>);
    fn take_request(&mut self) -> Option<DiagramRequest>;
    fn link_diagram(&mut self, element: &ElementId, diagram: Option<DiagramId>) -> bool;
    /// Selects the first element named `label`, such as for checking the editor.
    fn select_by_label(&mut self, label: &str);
    /// Whether the diagram's type offers Auto Arrange.
    fn can_lay_out(&self) -> bool;
    /// Arranges every element again, as one change Undo takes back, or says why it didn't.
    fn lay_out_again(&mut self);
    /// The diagram's own fields, for an editor that keeps them, such as a C4 model's
    /// workspace. None for one that leaves them to the diagram.
    fn fields(&self) -> Option<BTreeMap<String, serde_json::Value>> {
        None
    }
    /// Puts the diagram's own fields in place, such as for undo, for an editor that keeps them.
    fn set_fields(&mut self, _fields: &BTreeMap<String, serde_json::Value>) {}
    /// Sets the diagram's name and description, which an editor may show.
    fn set_meta(&mut self, _name: &str, _description: Option<&str>) {}
    /// The diagram's name and description typed in its properties, with nothing selected.
    /// Taken once, with the changes.
    fn take_details(&mut self) -> Option<DetailsEdit> {
        None
    }
    /// A new name for the diagram, from a change made in the editor, such as a sequence
    /// diagram's DSL's title. Taken once, with the changes.
    fn take_name(&mut self) -> Option<String> {
        None
    }
    /// Applies what's typed and not yet applied, such as a sequence diagram's DSL, before the
    /// diagram is saved as a version; false when it can't be, and the editor says why.
    fn apply_typed(&mut self) -> bool {
        true
    }
    /// Whether the editor keeps its own zoom, such as a C4 model's, one for each of its views,
    /// rather than the app keeping one for the diagram.
    fn keeps_own_zoom(&self) -> bool {
        false
    }
    /// Goes back a step within the diagram, such as to the view of a C4 model a link was
    /// followed from; false when there's no such step, and Back leaves the diagram.
    fn go_back(&mut self) -> bool {
        false
    }
    /// Shown after the diagram's name in the header, such as the view of a C4 model being
    /// edited.
    fn section_title(&self) -> Option<String> {
        None
    }
    /// The editor's own buttons, after the page's in the toolbar, such as a C4 model's Add
    /// Person while its model is edited.
    fn toolbar_ui(&mut self, _ui: &mut Ui) {}
    /// The formatting controls the toolbar shows for what's selected, while editing.
    fn formatting(&self) -> Formatting {
        Formatting::default()
    }
    /// Uses one of the toolbar's formatting controls.
    fn apply_format(&mut self, _format: &Format) {}
    /// Whether anything is selected on the canvas, or None while no canvas is shown, such as
    /// on a sequence diagram's DSL tab.
    fn canvas_selection(&self) -> Option<bool> {
        None
    }
    /// The editor itself, for the app to reach what only its own type does.
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        None
    }
}

impl<T: DiagramView> DiagramEditor for Editor<T> {
    /// The formatting controls for what's selected, while editing: a bending arrow's line style,
    /// or what the type offers for an element selected alone.
    fn formatting(&self) -> Formatting {
        if self.viewing {
            return Formatting::default();
        }
        if let Some(id) = &self.eng.selected_connection {
            return Formatting {
                routing: self.selected_bend().map(|b| b.line.geometry.routing),
                arrow: self
                    .eng
                    .connection(id)
                    .map(|c| T::arrow_formatting(&self.eng, c))
                    .unwrap_or_default(),
                ..Formatting::default()
            };
        }
        self.eng
            .selected()
            .map(|element| Formatting {
                element: T::element_formatting(&self.eng, element),
                ..Formatting::default()
            })
            .unwrap_or_default()
    }

    /// Uses a formatting control on what's selected, as one undo step.
    fn apply_format(&mut self, format: &Format) {
        if self.viewing {
            return;
        }
        if let Format::Routing(routing) = *format {
            if let Some(bend) = self.selected_bend() {
                self.act(None, routing_change(&bend, routing));
            }
            return;
        }
        if format.is_arrow() {
            let Some(connection) = self
                .eng
                .selected_connection
                .as_ref()
                .and_then(|id| self.eng.connection(id))
            else {
                return;
            };
            let Some(props) = T::with_arrow_format(&self.eng, connection, format) else {
                return;
            };
            if props == connection.props || T::validate_arrow(&props).is_err() {
                return;
            }
            let id = connection.id.clone();
            self.act(None, move |eng| eng.set_connection_props(&id, props));
            return;
        }
        let Some(element) = self.eng.selected().cloned() else {
            return;
        };
        if let Format::Order(order) = *format {
            self.act(None, |eng| T::reorder(eng, element.id(), order));
            return;
        }
        let Some(with) = T::with_format(&self.eng, &element, format) else {
            return;
        };
        if T::validate_element(&with).is_err() {
            return;
        }
        let id = element.id().clone();
        let parent = element.el.parent_id.clone();
        self.act(None, move |eng| T::apply_element(eng, &id, with, parent));
    }

    fn canvas_selection(&self) -> Option<bool> {
        Some(!self.eng.selection.is_empty() || self.eng.selected_connection.is_some())
    }

    fn set_meta(&mut self, name: &str, description: Option<&str>) {
        self.meta = (name.to_owned(), description.map(str::to_owned));
    }

    fn take_details(&mut self) -> Option<DetailsEdit> {
        self.details_typed.take()
    }

    /// The sidebar on the left, the canvas filling the rest. While editing, the sidebar shows
    /// either the palette (and the tags) or the selected element's or arrow's properties, on
    /// two tabs, at a steady width, so the canvas doesn't shift.
    fn ui(&mut self, ui: &mut Ui) {
        let _ = self.ui_beside(ui);
    }

    /// The changes made since last asked.
    fn take_changes(&mut self) -> Vec<Change> {
        std::mem::take(&mut self.outbox)
    }

    fn content(&self) -> StoredContent {
        StoredContent::from_typed(self.eng.elements(), self.eng.connections())
    }

    /// Replaces the content, such as for undo or a change made elsewhere. Isn't reported as a
    /// change.
    fn replace_content(&mut self, content: &StoredContent) -> Result<(), ContentError> {
        let (elements, connections) = content.to_typed()?;
        self.eng.replace_content(elements, connections);
        self.drag = Drag::None;
        Ok(())
    }

    fn set_colors(&mut self, overrides: &BTreeMap<String, String>) {
        self.eng.set_colors(T::Colors::from_overrides(overrides));
    }

    fn set_line_weight(&mut self, weight: LineWeight) {
        self.eng.set_line_weight(weight);
    }

    fn can_lay_out(&self) -> bool {
        T::AUTO_ARRANGE
    }

    fn lay_out_again(&mut self) {
        let mut moved = false;
        self.act(None, |eng| moved = eng.lay_out_again());
        if !moved {
            self.notice = Some(self.eng.announcement.clone());
        }
    }

    fn set_settings(&mut self, settings: hiero_core::engine::DiagramSettings) {
        if *self.eng.settings() != settings {
            self.eng.set_settings(settings);
            self.scene_cache = None;
            self.arrows_cache = None;
            self.tag.cache.clear();
        }
    }

    /// The diagram as stored, drawn.
    fn scene(&self) -> Scene {
        T::scene(&self.eng, self.eng.layout(), None)
    }

    fn has_content(&self) -> bool {
        !self.eng.elements().is_empty()
    }

    fn viewing(&self) -> bool {
        self.viewing
    }

    /// Starts or stops viewing. Viewing drops the selection and anything being dragged, so
    /// nothing is left half done.
    fn set_viewing(&mut self, viewing: bool) {
        if viewing {
            self.eng.clear_selection();
            self.drag = Drag::None;
            self.focus = Focus::Canvas;
            self.selection_before_focus = None;
        }
        if viewing != self.viewing {
            // Viewing shows the legend, and editing doesn't.
            self.scene_cache = None;
            self.arrows_cache = None;
            self.tag.viewing_changed();
        }
        self.viewing = viewing;
    }

    /// Sets the version the legend shown while viewing names, such as "Version 3" or "Draft
    /// after version 3".
    fn set_legend_version(&mut self, version: &str) {
        if self.legend_version != version {
            version.clone_into(&mut self.legend_version);
            self.scene_cache = None;
            self.arrows_cache = None;
            self.tag.cache.clear();
        }
    }

    /// Zooms in `steps` steps, or out with `steps` below 0, around the middle of the canvas, as
    /// the toolbar's zoom buttons do. Before the canvas has been shown it only changes the zoom.
    fn zoom_by(&mut self, steps: i32) {
        self.zoom_toward(zoom_by_keys(self.view.zoom, steps));
    }

    fn set_tags(
        &mut self,
        tags: &[hiero_core::tags::DiagramTag],
        scenes: &[hiero_core::tags::DiagramScene],
    ) {
        Editor::set_tags(self, tags, scenes);
    }

    /// Zooms back to the canvas's own size, as the toolbar's zoom does.
    fn reset_zoom(&mut self) {
        self.zoom_toward(ZOOM_DEFAULT);
    }

    /// Draws the canvas `percent` large, within the zoom's limits, such as the zoom it was last
    /// drawn at.
    fn set_zoom_percent(&mut self, percent: u32) {
        #[expect(clippy::cast_precision_loss, reason = "a percentage")]
        self.zoom_toward(percent as f32 / 100.0);
    }

    fn tag_names(&self) -> Vec<(String, String)> {
        self.tag
            .tags
            .iter()
            .map(|t| (t.id.clone(), t.name.clone()))
            .collect()
    }

    fn applying_tag(&self) -> Option<String> {
        Editor::applying_tag(self).map(str::to_owned)
    }

    /// The names of the perspectives the diagram's elements have, in alphabetical order.
    fn perspective_names(&self) -> Vec<String> {
        let mut names = T::perspectives(&self.eng);
        names.sort_by_key(|n| n.to_lowercase());
        names
    }

    fn perspective(&self) -> Option<String> {
        Editor::perspective(self).map(str::to_owned)
    }

    /// Shows the perspective `name`, or none, as choosing it on the page's toolbar does, and
    /// says so to screen readers.
    fn set_perspective(&mut self, name: Option<&str>) {
        let name = name.map(str::to_owned);
        if self.perspective != name {
            self.eng.announcement = match &name {
                Some(name) => format!("Showing the {name} perspective."),
                None => "Showing no perspective.".into(),
            };
        }
        self.perspective = name;
    }

    /// Starts applying the tag `id` to elements by clicking them, or stops with `None`.
    fn apply_tag(&mut self, id: Option<&str>) {
        let tag = id.and_then(|id| self.tag.tags.iter().find(|t| t.id == id));
        if tag.map(|t| t.id.as_str()) == self.tag.applying.as_deref() {
            return;
        }
        self.tag.applying = tag.map(|t| t.id.clone());
        self.eng.announcement = match tag {
            Some(tag) => format!(
                "Applying {}: select {} to put them in it or take them out. Press Escape or select empty canvas to stop.",
                tag.name,
                if T::ID.tags_hold_arrows() {
                    T::ID.arrow_noun().many
                } else {
                    "elements"
                }
            ),
            None => "Stopped applying the tag.".into(),
        };
    }

    /// How large the canvas is drawn, as a whole percentage.
    fn zoom_percent(&self) -> u32 {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the zoom is between 10% and 200%"
        )]
        let percent = (self.view.zoom * 100.0).round() as u32;
        percent
    }

    /// The zoom to remember as the user's own: none while it's the one the camera set.
    fn zoom_to_remember(&self) -> Option<u32> {
        (self.tag.camera_view.map(|v| v.zoom) != Some(self.view.zoom)).then(|| self.zoom_percent())
    }

    fn fit_when_first_viewed(&mut self) {
        self.fit_pending = true;
    }

    /// Whether there's further to zoom in, and further to zoom out.
    fn can_zoom(&self) -> (bool, bool) {
        (
            self.view.zoom < ZOOM_MAX - 1e-3,
            self.view.zoom > ZOOM_MIN + 1e-3,
        )
    }

    fn show_help(&mut self) -> &mut bool {
        &mut self.show_help
    }

    fn announcement(&self) -> &str {
        &self.eng.announcement
    }

    fn set_announcement(&mut self, text: String) {
        self.eng.announcement = text;
    }

    fn take_notice(&mut self) -> Option<String> {
        self.notice.take()
    }

    /// The names of the diagrams elements can open, so they can show the one they open and
    /// link to others. A link to a diagram not here is dead: it counts as no link.
    fn set_diagram_names(&mut self, names: BTreeMap<DiagramId, String>) {
        self.diagram_names = names;
        self.link_marks = None;
    }

    /// What the app was asked to do since last asked.
    fn take_request(&mut self) -> Option<DiagramRequest> {
        self.request.take()
    }

    /// Makes an element open `diagram`, or nothing, as an undoable change. Returns false when
    /// there's no such element.
    fn link_diagram(&mut self, element: &ElementId, diagram: Option<DiagramId>) -> bool {
        if self.eng.element(element).is_none() {
            return false;
        }
        let element = element.clone();
        self.act(None, move |eng| {
            eng.replace(&element, |mut e| {
                e.sub_diagram_id = diagram;
                e
            });
        });
        true
    }

    fn select_by_label(&mut self, label: &str) {
        if let Some(id) = self
            .eng
            .elements()
            .iter()
            .find(|e| e.label == label)
            .map(|e| e.id.clone())
        {
            self.eng.select(&id);
            self.focus = Focus::Element(id);
        }
    }
}
