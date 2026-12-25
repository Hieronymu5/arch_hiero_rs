//! The editor's layout: the canvas with the palette and properties panels beside it.

use super::{
    Align2, CLICK_SLOP, Color32, ConnectionId, DiagramId, DiagramRequest, DiagramView, Drag,
    Editor, ElementId, Engine, Focus, Id, KindInfo, Node, PALETTE_ICON, PROPERTIES_ITEM_SIZE,
    PaletteDrag, Panels, PropsCx, RichText, Scene, Sense, SideTab, Transform, Ui, VIEW_HELP, Vec2,
    dark_canvas, diagram_details_form, heading, lock_button, page_button, paint_nodes, palette,
    palette_button, palette_button_with_room, palette_entry_for_key, palette_shortcut, panels,
    properties_heading, select, set_panels, sidebar_content, widgets,
};

impl<T: DiagramView> Editor<T> {
    /// The sidebar on the left, the canvas filling the rest. While editing, the sidebar shows
    /// either the palette (and the tags) or the selected element's or arrow's properties, on
    /// two tabs, at a steady width, so the canvas doesn't shift.
    pub fn ui(&mut self, ui: &mut Ui) {
        let _ = self.ui_beside(ui);
    }

    /// As [`Editor::ui`]; when the page shows the properties itself (see
    /// [`Editor::set_properties_panel`]) and the Properties tab is showing, where on the sidebar
    /// to draw them.
    pub fn ui_beside(&mut self, ui: &mut Ui) -> Option<egui::Rect> {
        let panels = panels(ui.ctx());
        if !self.viewing {
            self.palette_keys(ui);
            self.follow_side_tab(panels.locked);
        }
        let mut slot = None;
        // The editor reaches the window's edges, past the page's 8pt margin. Content lines up
        // with the logo, that margin and CONTENT_INSET in from the edge.
        let inset = crate::theme::CONTENT_INSET + 8;
        if self.show_help {
            egui::Frame::new()
                .inner_margin(egui::Margin {
                    left: inset,
                    ..Default::default()
                })
                .show(ui, |ui| {
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(if self.viewing { VIEW_HELP } else { T::HELP });
                    });
                });
            ui.add_space(4.0);
        }
        let palette_frame = egui::Frame::side_top_panel(ui.style()).inner_margin(egui::Margin {
            left: inset,
            right: inset,
            top: 2,
            bottom: 2,
        });
        // The bar is just wide enough for the longest name, "Load Balancer". Its id carries
        // the default width, so a width saved before the default changed is dropped, and a
        // second part, so the widths the scene buttons once pushed it to are dropped too.
        const ELEMENTS_WIDTH: u16 = 149;
        // While viewing, the canvas has the whole width, but for the tags or scenes when the
        // diagram has some.
        let perspectives = self.perspective_names();
        if !perspectives.contains(&self.perspective.clone().unwrap_or_default()) {
            self.perspective = None;
        }
        // While editing, wide enough for the properties, as the prototype's 18rem.
        const SIDEBAR_WIDTH: f32 = 290.0;
        if !self.viewing {
            // No margin on the right: what scrolls keeps it inside, so its scroll bar runs at
            // the panel's edge rather than over the fields.
            let sidebar_frame = palette_frame.inner_margin(egui::Margin {
                left: inset,
                right: 0,
                top: 2,
                bottom: 2,
            });
            let docked = panels.docked;
            egui::Panel::left(self.salt.with("sidebar"))
                .frame(sidebar_frame)
                .resizable(true)
                .default_size(SIDEBAR_WIDTH)
                .size_range(220.0..=480.0)
                .show(ui, |ui| {
                    // The panel keeps the width of what's in it, and the tabs are only as wide
                    // as their names: filled, so it keeps its own.
                    ui.set_min_width(ui.available_width());
                    ui.add_space(4.0);
                    // Docked, the Properties have a panel of their own, and this one no tabs.
                    if docked {
                        self.elements_ui(ui);
                        return;
                    }
                    // As the tabs of a page's bar, such as a C4 model's Views and Properties.
                    // With the padlock that keeps the tab chosen at their right.
                    sidebar_content(ui, |ui| {
                        ui.horizontal(|ui| {
                            for (tab, label) in [
                                (SideTab::Elements, "Elements"),
                                (SideTab::Properties, "Properties"),
                            ] {
                                if crate::theme::bar_tab(ui, label, self.side_tab == tab).clicked()
                                {
                                    self.side_tab = tab;
                                }
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if lock_button(ui, panels.locked).clicked() {
                                        set_panels(
                                            ui.ctx(),
                                            Panels {
                                                locked: !panels.locked,
                                                ..panels
                                            },
                                        );
                                    }
                                },
                            );
                        })
                    });
                    ui.add_space(10.0);
                    match self.side_tab {
                        SideTab::Elements => self.elements_ui(ui),
                        SideTab::Properties => slot = self.properties_ui(ui),
                    }
                });
            if docked {
                // On the right, as wide as the sidebar, its content in from the canvas by a
                // little and from the window's edge as the sidebar's is.
                let properties_frame = sidebar_frame.inner_margin(egui::Margin {
                    left: 8,
                    right: 0,
                    top: 2,
                    bottom: 2,
                });
                egui::Panel::right(self.salt.with("properties"))
                    .frame(properties_frame)
                    .resizable(true)
                    .default_size(SIDEBAR_WIDTH)
                    .size_range(220.0..=480.0)
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.add_space(4.0);
                        slot = self.properties_ui(ui);
                    });
            }
        } else if self.tag.has_any() {
            egui::Panel::left(self.salt.with(("elements", ELEMENTS_WIDTH, 2)))
                .frame(palette_frame)
                .resizable(true)
                .default_size(f32::from(ELEMENTS_WIDTH))
                .size_range(134.0..=360.0)
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .auto_shrink(false)
                        .show(ui, |ui| self.tags_ui(ui));
                });
        }
        egui::CentralPanel::no_frame().show(ui, |ui| {
            let rect = ui.available_rect_before_wrap();
            self.follow_viewport(rect);
            self.canvas_ui(ui, rect);
            // A button let go this frame leaves a scroll waiting for the next one.
            if self.reveal_due || self.room_back > 0.0 {
                ui.ctx().request_repaint();
            }
            // A polite live region that isn't drawn: screen readers hear what each change did.
            let (_, status) = ui.allocate_exact_size(Vec2::ZERO, Sense::hover());
            let text = self.eng.announcement.clone();
            ui.ctx().accesskit_node_builder(status.id, |node| {
                node.set_role(egui::accesskit::Role::Status);
                node.set_live(egui::accesskit::Live::Polite);
                node.set_label(text);
            });
        });
        // Something selected on the canvas shows its properties on the next frame.
        if !self.viewing && self.properties_target() != self.side_target {
            ui.ctx().request_repaint();
        }
        slot
    }

    /// The palette, and the tags, scrolling.
    pub(super) fn elements_ui(&mut self, ui: &mut Ui) {
        egui::ScrollArea::vertical()
            .id_salt("elements")
            .auto_shrink(false)
            .show(ui, |ui| {
                sidebar_content(ui, |ui| {
                    self.palette_ui(ui);
                    if self.tag.has_any() {
                        ui.add_space(12.0);
                        self.tags_ui(ui);
                    }
                });
            });
    }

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

    /// The sidebar turns to the Properties when something else is selected, and back to the
    /// Elements when nothing is; in between, it stays on the tab chosen. When `locked`, it
    /// always stays.
    pub(super) fn follow_side_tab(&mut self, locked: bool) {
        let target = self.properties_target();
        if target != self.side_target {
            if !locked {
                self.side_tab = if target.is_some() {
                    SideTab::Properties
                } else {
                    SideTab::Elements
                };
            }
            self.side_target = target;
        }
    }

    /// Keeps the selection in view when the canvas loses room on the right, as when the
    /// properties panel opens over an element near the right edge, by scrolling the canvas left;
    /// and scrolls back right by as much when the room comes back, as when the panel closes.
    ///
    /// It waits until no button is held: the panel opens as an element is pressed, and
    /// scrolling under the pointer then would turn the press into a move, dragging the element
    /// back under the panel.
    pub(super) fn follow_viewport(&mut self, rect: egui::Rect) {
        if let Some(before) = self.viewport.replace(rect) {
            let change = rect.max.x - before.max.x;
            if change < -0.5 {
                self.reveal_due = true;
            } else if change > 0.5 {
                // Keeping the paper in reach may already move the canvas right into the new
                // room, at once; that counts toward scrolling back.
                let before = self.view.scroll.x;
                self.view.clamp(rect);
                let pushed = (self.view.scroll.x - before).max(0.0);
                self.panel_shift = (self.panel_shift - pushed).max(0.0);
                self.room_back += (change - pushed).max(0.0);
            }
        }
        if !matches!(self.drag, Drag::None) {
            return;
        }
        if self.room_back > 0.0 {
            let back = self.panel_shift.min(self.room_back);
            self.view.scroll.x += back;
            self.panel_shift -= back;
            self.room_back = 0.0;
            self.view.clamp(rect);
        }
        if std::mem::take(&mut self.reveal_due)
            && let Some((left, right)) = self.selection_span()
        {
            let moved = self.view.reveal_x(left, right, rect, 20.0);
            self.panel_shift = (self.panel_shift - moved).max(0.0);
        }
    }

    /// Where the selected element or arrow reaches across the canvas, in world pixels.
    #[allow(
        clippy::cast_possible_truncation,
        reason = "canvas pixels are at most 12000"
    )]
    pub(super) fn selection_span(&self) -> Option<(f32, f32)> {
        if let Some(element) = self.eng.selected() {
            let r = T::drawn_rect(&self.eng, element);
            return Some((r.x as f32, r.right() as f32));
        }
        let id = self.eng.selected_connection.as_ref()?;
        let line = T::arrow_lines(&self.eng, self.eng.layout(), None)
            .into_iter()
            .find(|l| &l.id == id)?;
        let xs = [line.from.x, line.to.x]
            .into_iter()
            .chain(line.boxes.iter().flat_map(|b| [b.x, b.right()]));
        let (left, right) = xs.fold((f64::MAX, f64::MIN), |(l, r), x| (l.min(x), r.max(x)));
        Some((left as f32, right as f32))
    }

    /// A palette entry's key, a number or a letter, adds it where the pointer is on the canvas,
    /// as dropping it there would, or at a free spot when the pointer isn't on the canvas. Not
    /// while typing, under a dialog or a menu, nor with Ctrl, Cmd, or Alt held.
    pub(super) fn palette_keys(&mut self, ui: &Ui) {
        // Only a text field's focus: egui's `egui_wants_keyboard_input` is any widget's, such
        // as the canvas's once it's clicked, or a palette button's. Nor under a dialog or an
        // open menu.
        let ctx = ui.ctx();
        if ctx.text_edit_focused()
            || ctx.memory(|m| m.top_modal_layer().is_some())
            || egui::Popup::is_any_open(ctx)
        {
            return;
        }
        let pressed = ui.input(|i| {
            i.events.iter().find_map(|event| match event {
                egui::Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } if !(modifiers.command || modifiers.ctrl || modifiers.alt) => {
                    palette_entry_for_key(*key)
                }
                _ => None,
            })
        });
        let pointer = ui.input(|i| i.pointer.latest_pos());
        let at = self
            .viewport
            .zip(pointer)
            .filter(|(viewport, p)| viewport.contains(*p))
            .map(|(viewport, p)| self.view.transform(viewport).world(p));
        // One of the type's other entries, such as a note.
        let kinds = T::palette().len();
        if let Some(extra) = pressed
            .and_then(|index| index.checked_sub(kinds))
            .filter(|i| {
                T::palette_extras(&self.eng)
                    .get(*i)
                    .is_some_and(|e| e.enabled)
            })
        {
            self.act(None, |eng| T::add_palette_extra(eng, extra, at));
            self.focus = Focus::Canvas;
            return;
        }
        let Some(kind) = pressed.and_then(|index| {
            self.offered_entries()
                .into_iter()
                .find(|(i, ..)| *i == index)
                .map(|(_, kind, _)| kind)
        }) else {
            return;
        };
        match at {
            Some(point) => self.act(None, |eng| eng.palette_drop_entry(kind, point)),
            None => self.act(None, |eng| eng.add_entry_at_free_position(kind)),
        }
        if let Some(id) = self.eng.selected_id().cloned() {
            self.focus = Focus::Element(id);
        }
    }

    /// The colour of the palette entry at `index`: the one set for it, or the type's.
    pub(super) fn entry_color(
        &self,
        index: usize,
        kind: &'static KindInfo<T::Kind>,
    ) -> Option<String> {
        match &self.palette_colors {
            Some(colors) => colors.get(&index).cloned(),
            None => T::palette_color(&self.eng, kind),
        }
    }

    /// The palette's button for the entry at `index`, `label`led, which adds it when clicked,
    /// or where it's dragged to.
    pub(super) fn palette_entry(
        &mut self,
        ui: &mut Ui,
        index: usize,
        kind: &'static KindInfo<T::Kind>,
        label: &str,
    ) {
        let id = self.salt.with(("palette", index));
        // The button's and the drag's response together, so a drag let go is seen too.
        let color = self.entry_color(index, kind);
        let icon = T::palette_icon(&self.eng, kind);
        let stripe = self.palette_stripe(ui, color.as_deref());
        let response = ui
            .dnd_drag_source(id, PaletteDrag(index), |ui| match &icon {
                Some(_) => palette_button_with_room(ui, label, 28.0, PALETTE_ICON + 8.0),
                None => palette_button(ui, label, 28.0, stripe),
            })
            .response;
        if let Some(icon) = icon {
            self.paint_palette_icon(ui, response.rect, &icon);
        }
        // The key that adds it where the pointer is, small, at the button's right end.
        if let Some(key) = palette_shortcut(index) {
            let rect = response.rect;
            ui.painter().text(
                egui::pos2(rect.right() - 6.0, rect.center().y + 2.0),
                Align2::RIGHT_CENTER,
                key,
                egui::FontId::proportional(9.0),
                palette(ui).text_muted,
            );
        }
        // A drag source starts dragging as soon as it's pressed, so a click is a drag let
        // go where it started: where it started is kept till then.
        if ui.ctx().is_being_dragged(id)
            && self.palette_press.is_none()
            && let Some(at) = ui.input(|i| i.pointer.interact_pos())
        {
            self.palette_press = Some((index, at));
        }
        if response.clicked() {
            self.act(None, |eng| eng.add_entry_at_free_position(kind));
            self.focus = Focus::Element(
                self.eng
                    .selected_id()
                    .cloned()
                    .unwrap_or_else(|| ElementId(String::new())),
            );
        }
    }

    /// A palette stripe's `color` as the canvas shows it: on the dark canvas in its dark
    /// colour, unless it's a yellow fill, which stays bright rather than turning brown.
    pub(super) fn palette_stripe(&self, ui: &Ui, color: Option<&str>) -> Option<Color32> {
        let color = color.filter(|c| hiero_core::color::is_hex_color(c))?;
        let [r, g, b] = hiero_core::color::channels(color);
        let [r, g, b] = if dark_canvas(ui.ctx()) && !hiero_core::color::is_yellow_fill(color) {
            hiero_core::dark::map([r, g, b], hiero_core::scene::Tone::Element)
        } else {
            [r, g, b]
        };
        Some(Color32::from_rgb(r, g, b))
    }

    /// Paints a palette entry's symbol at the left of its button `rect`.
    pub(super) fn paint_palette_icon(&mut self, ui: &Ui, rect: egui::Rect, icon: &[Node]) {
        let origin = egui::pos2(rect.left() + 10.0, rect.center().y - PALETTE_ICON / 2.0);
        let scene = Scene {
            nodes: Vec::new(),
            bounds: hiero_core::geometry::Rect::default(),
            text_color: hiero_core::look::TEXT.into(),
            marker_color: hiero_core::look::TEXT.into(),
            background: hiero_core::look::BACKGROUND.into(),
        };
        let dark = dark_canvas(ui.ctx());
        paint_nodes(
            ui.painter(),
            &scene,
            icon,
            Transform { origin, zoom: 1.0 },
            &mut self.cache,
            dark,
        );
    }

    pub(super) fn palette_ui(&mut self, ui: &mut Ui) {
        // An entry pressed and let go where it was pressed: a click, which adds it.
        let (released, at) = ui.input(|i| (i.pointer.any_released(), i.pointer.interact_pos()));
        // Taken once it's let go, wherever that is.
        let pressed = if released {
            self.palette_press.take()
        } else {
            None
        };
        let kinds = T::palette().len();
        if let Some((index, from)) = pressed
            && at.is_some_and(|to| to.distance(from) < CLICK_SLOP)
            && index >= kinds
        {
            self.act(None, |eng| T::add_palette_extra(eng, index - kinds, None));
            self.focus = Focus::Canvas;
        } else if let Some((index, from)) = pressed
            && at.is_some_and(|to| to.distance(from) < CLICK_SLOP)
            && let Some((_, kind, _)) = self
                .offered_entries()
                .into_iter()
                .find(|(i, ..)| *i == index)
        {
            self.act(None, |eng| eng.add_entry_at_free_position(kind));
            self.focus = Focus::Element(
                self.eng
                    .selected_id()
                    .cloned()
                    .unwrap_or_else(|| ElementId(String::new())),
            );
        }
        // Titled by the sidebar's Elements tab, the buttons straight under it.
        let headings = self.palette_offered.is_none();
        let collapsible = headings && T::PALETTE_COLLAPSIBLE;
        if collapsible {
            // Outlined as the properties' fields are.
            let filter = ui
                .scope(|ui| {
                    crate::theme::form_style(ui);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.palette_filter)
                            .id(self.salt.with("palette-filter"))
                            .hint_text("Filter elements…")
                            .desired_width(f32::INFINITY),
                    )
                })
                .inner;
            filter.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::SearchInput, true, "Filter elements")
            });
            ui.add_space(8.0);
        }
        let query = if collapsible {
            self.palette_filter.clone()
        } else {
            String::new()
        };
        let searching = !query.trim().is_empty();
        let settings = self.eng.settings();
        let groups = crate::palette_groups::group_entries(
            self.offered_entries(),
            |(_, kind, _)| {
                if headings {
                    T::palette_heading(kind, settings)
                } else {
                    None
                }
            },
            |(_, _, label)| label,
            &query,
        );
        // Which groups are open, by heading, for every diagram of the type while the app runs.
        let open_id = Id::unique("hiero-editor.palette-open").with(T::ID);
        let mut open: std::collections::BTreeSet<String> =
            ui.data(|d| d.get_temp(open_id)).unwrap_or_default();
        if collapsible && groups.is_empty() {
            ui.label(RichText::new("No matching elements.").color(palette(ui).text_muted));
        }
        for (g, group) in groups.into_iter().enumerate() {
            if let Some(text) = group.heading {
                // Straight under the tabs for the first, as the prototype's.
                if g > 0 {
                    ui.add_space(6.0);
                }
                if collapsible {
                    // Its stripe in the colour its entries share, if they do.
                    let shared = {
                        let mut colors = group
                            .entries
                            .iter()
                            .map(|(index, kind, _)| self.entry_color(*index, kind));
                        let first = colors.next().flatten();
                        first.filter(|f| colors.all(|c| c.as_ref() == Some(f)))
                    };
                    let stripe = self.palette_stripe(ui, shared.as_deref());
                    let is_open = searching || open.contains(text);
                    if crate::theme::palette_group_button(ui, text, is_open, stripe).clicked()
                        && !searching
                    {
                        if is_open {
                            open.remove(text);
                        } else {
                            open.insert(text.to_owned());
                        }
                        ui.data_mut(|d| d.insert_temp(open_id, open.clone()));
                    }
                    if !(searching || open.contains(text)) {
                        continue;
                    }
                    ui.add_space(6.0);
                } else {
                    heading(ui, text);
                    ui.add_space(5.0);
                }
            }
            for (index, kind, label) in group.entries {
                self.palette_entry(ui, index, kind, label);
            }
        }
        // The type's other entries, such as a note, after its kinds, with the keys after theirs.
        for (i, extra) in T::palette_extras(&self.eng).into_iter().enumerate() {
            let index = kinds + i;
            let id = self.salt.with(("palette", index));
            let stripe = self.palette_stripe(ui, extra.color);
            let response = ui
                .add_enabled_ui(extra.enabled, |ui| {
                    if extra.enabled {
                        ui.dnd_drag_source(id, PaletteDrag(index), |ui| {
                            palette_button(ui, extra.label, 28.0, stripe)
                        })
                        .response
                    } else {
                        palette_button(ui, extra.label, 28.0, stripe)
                    }
                })
                .inner
                .on_hover_text(extra.hover);
            if let Some(key) = palette_shortcut(index) {
                let rect = response.rect;
                ui.painter().text(
                    egui::pos2(rect.right() - 6.0, rect.center().y + 2.0),
                    Align2::RIGHT_CENTER,
                    key,
                    egui::FontId::proportional(9.0),
                    palette(ui).text_muted,
                );
            }
            if extra.enabled
                && ui.ctx().is_being_dragged(id)
                && self.palette_press.is_none()
                && let Some(at) = ui.input(|i| i.pointer.interact_pos())
            {
                self.palette_press = Some((index, at));
            }
            if extra.enabled && response.clicked() {
                self.act(None, |eng| T::add_palette_extra(eng, i, None));
                self.focus = Focus::Canvas;
            }
        }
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
