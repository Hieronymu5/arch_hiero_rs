//! The palette: its buttons, keys, and icons, and adding what's clicked, typed, or dragged.

use super::{
    Align2, CLICK_SLOP, Color32, DiagramView, Editor, ElementId, Focus, Id, KindInfo, Node,
    PALETTE_ICON, PaletteDrag, RichText, Scene, Transform, Ui, dark_canvas, heading, paint_nodes,
    palette, palette_button, palette_button_with_room, palette_entry_for_key, palette_shortcut,
};

impl<T: DiagramView> Editor<T> {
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
}
