//! The properties panel: what's selected's properties, link, tags, and arrows, or the diagram's
//! details.

use hiero_core::engine::Conn;
use hiero_core::icon_packs::{ICON_PACKS_FIELD, IconPack};

use super::{
    ConnectionId, DiagramEditor, DiagramId, DiagramRequest, DiagramView, Editor, ElementId, Engine,
    Focus, Laid, PROPERTIES_ITEM_SIZE, PropsCx, RichText, Ui, diagram_details_form, page_button,
    properties_heading, select, sidebar_content, widgets,
};

/// What's pressed in the properties, done once they're drawn.
enum Press {
    SelectArrow(ConnectionId),
    RemoveArrow(ConnectionId),
    /// Adds an arrow from the first element to the second.
    AddArrow(ElementId, ElementId),
    RemoveSelection,
    /// Something the page does, such as opening a diagram.
    Ask(DiagramRequest),
    /// Links the element to the diagram, or to none.
    Link(ElementId, Option<DiagramId>),
    /// Puts the element in the tag, or takes it out.
    TagElement(ElementId, String, bool),
    /// Puts the arrow in the tag, or takes it out.
    TagArrow(ConnectionId, String, bool),
}

impl<T: DiagramView> Editor<T> {
    /// What's selected's properties, or the diagram's own details when nothing is,
    /// scrolling; or, when the page shows the properties itself, where it's to draw them.
    pub(super) fn properties_ui(&mut self, ui: &mut Ui) -> Option<egui::Rect> {
        if !self.properties_panel {
            return Some(ui.available_rect_before_wrap());
        }
        egui::ScrollArea::vertical()
            .id_salt("properties")
            .auto_shrink(false)
            .show(ui, |ui| {
                sidebar_content(ui, |ui| {
                    crate::theme::form_style(ui);
                    if self.properties_target().is_some() {
                        self.properties_body(ui);
                    } else if !self.viewing {
                        let (name, description) = &self.meta;
                        let packs = T::ID
                            .diagram_fields()
                            .contains(&ICON_PACKS_FIELD)
                            .then(|| IconPack::of(&self.eng.settings().fields));
                        if let Some(edit) = diagram_details_form(
                            ui,
                            self.salt,
                            name,
                            description.as_deref(),
                            packs.as_deref(),
                        ) {
                            self.meta = (edit.name.clone(), edit.description.clone());
                            self.details_typed = Some(edit);
                        }
                    } else {
                        ui.label(
                            RichText::new("Select an element or arrow to edit its properties.")
                                .weak(),
                        );
                    }
                });
            });
        None
    }

    /// What the sidebar shows the properties of: the arrow or the element selected alone, by a
    /// key of its own.
    pub(super) fn properties_target(&self) -> Option<String> {
        if let Some(id) = &self.eng.selected_connection {
            return Some(format!("arrow:{}", id.0));
        }
        self.eng.selected().map(|e| format!("element:{}", e.id().0))
    }

    /// The selected element's or arrow's properties. Shown only while there's one.
    pub(super) fn properties_body(&mut self, ui: &mut Ui) {
        let mut cx = PropsCx {
            eng: &self.eng,
            ops: Vec::new(),
            salt: self.salt.with("fields"),
        };
        let mut press = None;
        let mut name_field = None;
        if let Some(id) = &cx.eng.selected_connection
            && let Some(connection) = cx.eng.connection(id).cloned()
        {
            press = self.arrow_body(ui, &mut cx, &connection);
        } else if let Some(element) = cx.eng.selected().cloned() {
            press = self.element_body(ui, &mut cx, &element);
            name_field = Some(cx.field_id(element.id(), "label").with("edit"));
        }
        for (group, op) in cx.ops {
            self.act(group, op);
        }
        if let Some(press) = press {
            self.do_press(press);
        }
        if self.focus_name
            && let Some(id) = name_field
        {
            ui.memory_mut(|m| m.request_focus(id));
            self.focus_name = false;
        }
    }

    /// Does what was pressed in the properties.
    fn do_press(&mut self, press: Press) {
        match press {
            Press::SelectArrow(id) => self.eng.select_connection(&id),
            Press::RemoveArrow(id) => self.act(None, |eng| eng.remove_connection(&id)),
            Press::AddArrow(source, target) => self.act(None, |eng| {
                eng.add_connection(&source, &target);
            }),
            Press::RemoveSelection => {
                self.act(None, |eng| {
                    eng.delete_selection();
                });
                self.focus = Focus::Canvas;
            }
            Press::Ask(request) => self.request = Some(request),
            Press::Link(element, diagram) => {
                self.link_diagram(&element, diagram);
            }
            Press::TagElement(element, tag, into) => self.set_element_tag(&element, &tag, into),
            Press::TagArrow(arrow, tag, into) => self.set_arrow_tag(&arrow, &tag, into),
        }
    }

    /// An arrow's properties: its type's own, and its tags where tags hold arrows.
    fn arrow_body(
        &self,
        ui: &mut Ui,
        cx: &mut PropsCx<'_, T>,
        connection: &Conn<T>,
    ) -> Option<Press> {
        let mut press = None;
        let title = cx.eng.connection_name(connection);
        // Such as "message", or "note" for a sequence diagram's note: the title's first word.
        let noun = title
            .split_whitespace()
            .next()
            .unwrap_or(T::ID.arrow_noun().one);
        if widgets::properties_header(
            ui,
            |ui| {
                ui.label(RichText::new(&title).strong());
            },
            "Remove",
            &format!("Remove this {}", noun.to_lowercase()),
        ) {
            press = Some(Press::RemoveArrow(connection.id.clone()));
        }
        T::arrow_properties(ui, cx, connection);
        if T::ID.tags_hold_arrows()
            && let Some((tag, on)) = self.tags_section(ui, &connection.tags)
        {
            press = Some(Press::TagArrow(connection.id.clone(), tag, on));
        }
        press
    }

    /// An element's properties: its type's own, the diagram it opens, its tags unless they hold
    /// arrows, and its arrows.
    fn element_body(
        &self,
        ui: &mut Ui,
        cx: &mut PropsCx<'_, T>,
        element: &Laid<T>,
    ) -> Option<Press> {
        let mut press = None;
        if widgets::properties_header(
            ui,
            |ui| {
                ui.label(RichText::new(element.info.label).weak());
            },
            "Remove",
            &format!("Remove {}", element.el.label),
        ) {
            press = Some(Press::RemoveSelection);
        }
        T::element_properties(ui, cx, element);
        press = self.link_section(ui, cx, element).or(press);
        if !T::ID.tags_hold_arrows()
            && let Some((tag, on)) = self.tags_section(ui, &element.el.tags)
        {
            press = Some(Press::TagElement(element.id().clone(), tag, on));
        }
        if T::ID.has_arrows() {
            press = arrows_section(ui, cx, element).or(press);
        }
        press
    }

    /// The Tags section: a checkbox for each of the diagram's tags, ticked for those in `on`.
    /// Returns the tag pressed, and whether it's ticked now.
    fn tags_section(&self, ui: &mut Ui, on: &[String]) -> Option<(String, bool)> {
        if self.tag.tags.is_empty() {
            return None;
        }
        ui.add_space(5.0);
        properties_heading(ui, "Tags");
        let mut pressed = None;
        for tag in &self.tag.tags {
            let mut on = on.contains(&tag.id);
            if ui.checkbox(&mut on, &tag.name).changed() {
                pressed = Some((tag.id.clone(), on));
            }
        }
        pressed
    }

    /// The Link to Diagram section: the diagram the element opens, or what links it to one.
    fn link_section(&self, ui: &mut Ui, cx: &PropsCx<'_, T>, element: &Laid<T>) -> Option<Press> {
        ui.add_space(5.0);
        properties_heading(ui, "Link to Diagram");
        // A link to a diagram that's gone counts as none.
        match self.opens(&element.el) {
            Some((id, name)) => linked_diagram(ui, element.id(), id, name),
            None => self.link_choices(ui, cx, element),
        }
    }

    /// For an element that opens no diagram: a list of those it could open, and Add diagram.
    fn link_choices(&self, ui: &mut Ui, cx: &PropsCx<'_, T>, element: &Laid<T>) -> Option<Press> {
        let mut press = None;
        let mut options: Vec<(DiagramId, String)> = self
            .diagram_names
            .iter()
            .map(|(id, name)| (id.clone(), name.clone()))
            .collect();
        options.sort_by_cached_key(|(id, name)| (name.to_lowercase(), id.clone()));
        if !options.is_empty() {
            if let Some(Some(chosen)) = select(
                ui,
                cx.field_id(element.id(), "link-diagram"),
                "",
                &None,
                Some("Select a diagram"),
                &options,
            ) {
                press = Some(Press::Link(element.id().clone(), Some(chosen)));
            }
            ui.add_space(6.0);
        }
        if page_button(ui, "Add diagram", false)
            .on_hover_text("Create a sub diagram that opens from this element")
            .clicked()
        {
            press = Some(Press::Ask(DiagramRequest::Add {
                element: element.id().clone(),
                name: element.el.label.clone(),
            }));
        }
        press
    }
}

/// The name of the diagram `element` opens, which opens it, with Unlink on its right.
fn linked_diagram(ui: &mut Ui, element: &ElementId, id: &DiagramId, name: &str) -> Option<Press> {
    let mut press = None;
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if page_button(ui, "Unlink", false)
                .on_hover_text("Stop this element opening it. The diagram is kept.")
                .clicked()
            {
                press = Some(Press::Link(element.clone(), None));
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                if ui
                    .link(RichText::new(name).size(PROPERTIES_ITEM_SIZE))
                    .on_hover_text("Open it to change it")
                    .clicked()
                {
                    press = Some(Press::Ask(DiagramRequest::Open {
                        diagram: id.clone(),
                        viewing: false,
                    }));
                }
            });
        });
    });
    press
}

/// The arrows section: each of the element's arrows, which selects it, and what adds one.
fn arrows_section<T: DiagramView>(
    ui: &mut Ui,
    cx: &PropsCx<'_, T>,
    element: &Laid<T>,
) -> Option<Press> {
    let mut press = None;
    let arrows = cx.eng.arrows_of(element.id());
    let can_draw = Engine::<T>::can_connect_from(element);
    if !arrows.is_empty() || can_draw {
        ui.add_space(5.0);
        properties_heading(ui, &T::ID.arrow_noun().many_capitalized());
    }
    for (connection, outgoing, other) in arrows {
        let title = T::arrow_title(cx.eng, connection, outgoing, &other);
        if ui
            .link(RichText::new(title).size(PROPERTIES_ITEM_SIZE))
            .clicked()
        {
            press = Some(Press::SelectArrow(connection.id.clone()));
        }
        // 6 pixels between them, with egui's spacing.
        ui.add_space(3.0);
    }
    if can_draw {
        press = add_arrow(ui, cx, element.id()).or(press);
    }
    press
}

/// A list of what an arrow from `element` can go to, and the button that adds it.
fn add_arrow<T: DiagramView>(
    ui: &mut Ui,
    cx: &PropsCx<'_, T>,
    element: &ElementId,
) -> Option<Press> {
    let options = cx.eng.arrow_target_options();
    if options.is_empty() {
        return None;
    }
    let noun = T::ID.arrow_noun().one;
    let target_id = cx.field_id(element, "arrow-target");
    let mut target: Option<ElementId> = ui.data_mut(|d| d.get_temp(target_id)).flatten();
    if let Some(choice) = select(
        ui,
        target_id.with("select"),
        &format!("Add {noun} to"),
        &target,
        Some("Select a target"),
        &options,
    ) {
        target = choice;
    }
    ui.data_mut(|d| d.insert_temp(target_id, target.clone()));
    // As far under the list as Add diagram is under its list.
    ui.add_space(6.0);
    let add = ui.add_enabled_ui(target.is_some(), |ui| {
        page_button(ui, &format!("Add {noun}"), false)
    });
    if !add.inner.clicked() {
        return None;
    }
    let target = target?;
    ui.data_mut(|d| d.insert_temp::<Option<ElementId>>(target_id, None));
    Some(Press::AddArrow(element.clone(), target))
}
