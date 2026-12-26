//! The properties panel: what's selected's properties, link, tags, and arrows, or the diagram's
//! details.

use super::{
    ConnectionId, DiagramEditor, DiagramId, DiagramRequest, DiagramView, Editor, ElementId, Engine,
    Focus, PROPERTIES_ITEM_SIZE, PropsCx, RichText, Ui, diagram_details_form, page_button,
    properties_heading, select, sidebar_content, widgets,
};

impl<T: DiagramView> Editor<T> {
    /// What's selected's properties, or the diagram's name and description when nothing is,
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
                        if let Some(edit) =
                            diagram_details_form(ui, self.salt, name, description.as_deref())
                        {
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
        let mut select_arrow: Option<ConnectionId> = None;
        let mut remove_arrow: Option<ConnectionId> = None;
        let mut add_arrow: Option<(ElementId, ElementId)> = None;
        let mut remove_selection = false;
        let mut focus_name_id = None;
        let mut request = None;
        let mut link: Option<(ElementId, Option<DiagramId>)> = None;
        let mut tag_change: Option<(ElementId, String, bool)> = None;
        let mut arrow_tag_change: Option<(ConnectionId, String, bool)> = None;
        if let Some(id) = cx.eng.selected_connection.clone()
            && let Some(connection) = cx.eng.connection(&id).cloned()
        {
            let title = cx.eng.connection_name(&connection);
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
                remove_arrow = Some(id.clone());
            }
            T::arrow_properties(ui, &mut cx, &connection);
            // Where tags hold arrows, as a sequence diagram's messages, a checkbox for each of
            // the diagram's tags, ticked for those it's in.
            if T::ID.tags_hold_arrows() && !self.tag.tags.is_empty() {
                ui.add_space(5.0);
                properties_heading(ui, "Tags");
                for tag in &self.tag.tags {
                    let mut on = connection.tags.contains(&tag.id);
                    if ui.checkbox(&mut on, &tag.name).changed() {
                        arrow_tag_change = Some((id.clone(), tag.id.clone(), on));
                    }
                }
            }
        } else if let Some(element) = cx.eng.selected().cloned() {
            if widgets::properties_header(
                ui,
                |ui| {
                    ui.label(RichText::new(element.info.label).weak());
                },
                "Remove",
                &format!("Remove {}", element.el.label),
            ) {
                remove_selection = true;
            }
            T::element_properties(ui, &mut cx, &element);
            focus_name_id = Some(cx.field_id(element.id(), "label").with("edit"));
            ui.add_space(5.0);
            properties_heading(ui, "Link to Diagram");
            // A link to a diagram that's gone counts as none.
            match self.opens(&element.el) {
                Some((id, name)) => {
                    // The diagram's name, which opens it, with Unlink on its right.
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if page_button(ui, "Unlink", false)
                                .on_hover_text("Stop this element opening it. The diagram is kept.")
                                .clicked()
                            {
                                link = Some((element.id().clone(), None));
                            }
                            ui.with_layout(
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .link(RichText::new(name).size(PROPERTIES_ITEM_SIZE))
                                        .on_hover_text("Open it to change it")
                                        .clicked()
                                    {
                                        request = Some(DiagramRequest::Open {
                                            diagram: id.clone(),
                                            viewing: false,
                                        });
                                    }
                                },
                            );
                        });
                    });
                }
                None => {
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
                            link = Some((element.id().clone(), Some(chosen)));
                        }
                        ui.add_space(6.0);
                    }
                    if page_button(ui, "Add diagram", false)
                        .on_hover_text("Create a sub diagram that opens from this element")
                        .clicked()
                    {
                        request = Some(DiagramRequest::Add {
                            element: element.id().clone(),
                            name: element.el.label.clone(),
                        });
                    }
                }
            }
            // A checkbox for each of the diagram's tags, ticked for those it's in, unless its
            // tags hold its arrows.
            if !self.tag.tags.is_empty() && !T::ID.tags_hold_arrows() {
                ui.add_space(5.0);
                properties_heading(ui, "Tags");
                for tag in &self.tag.tags {
                    let mut on = element.el.tags.contains(&tag.id);
                    if ui.checkbox(&mut on, &tag.name).changed() {
                        tag_change = Some((element.id().clone(), tag.id.clone(), on));
                    }
                }
            }
            if T::ID.has_arrows() {
                let arrows = cx.eng.arrows_of(element.id());
                let can_draw = Engine::<T>::can_connect_from(&element);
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
                        select_arrow = Some(connection.id.clone());
                    }
                    // 6 pixels between them, with egui's spacing.
                    ui.add_space(3.0);
                }
                if can_draw {
                    let options = cx.eng.arrow_target_options();
                    if !options.is_empty() {
                        let target_id = cx.field_id(element.id(), "arrow-target");
                        let mut target: Option<ElementId> =
                            ui.data_mut(|d| d.get_temp(target_id)).flatten();
                        if let Some(choice) = select(
                            ui,
                            target_id.with("select"),
                            &format!("Add {} to", T::ID.arrow_noun().one),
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
                            page_button(ui, &format!("Add {}", T::ID.arrow_noun().one), false)
                        });
                        if add.inner.clicked()
                            && let Some(target) = target
                        {
                            add_arrow = Some((element.id().clone(), target));
                            ui.data_mut(|d| d.insert_temp::<Option<ElementId>>(target_id, None));
                        }
                    }
                }
            }
        }
        let ops = std::mem::take(&mut cx.ops);
        drop(cx);
        for (group, op) in ops {
            self.act(group, op);
        }
        if let Some(id) = select_arrow {
            self.eng.select_connection(&id);
        }
        if let Some(id) = remove_arrow {
            self.act(None, |eng| eng.remove_connection(&id));
        }
        if let Some((source, target)) = add_arrow {
            self.act(None, |eng| {
                eng.add_connection(&source, &target);
            });
        }
        if request.is_some() {
            self.request = request;
        }
        if let Some((element, diagram)) = link {
            self.link_diagram(&element, diagram);
        }
        if let Some((element, tag, into)) = tag_change {
            self.set_element_tag(&element, &tag, into);
        }
        if let Some((arrow, tag, into)) = arrow_tag_change {
            self.set_arrow_tag(&arrow, &tag, into);
        }
        if remove_selection {
            self.act(None, |eng| {
                eng.delete_selection();
            });
            self.focus = Focus::Canvas;
        }
        if self.focus_name
            && let Some(id) = focus_name_id
        {
            ui.memory_mut(|m| m.request_focus(id));
            self.focus_name = false;
        }
    }
}
