//! Keyboard input: moving the focus, nudging and removing, zooming, scrolling, and the clipboard.

use super::{
    ArrowEnd, Clip, DiagramEditor, DiagramView, Dir, Editor, ElementId, Focus, FocusExists, Key,
    Laid, Rect, SideTab, Ui, Vec2, ZOOM_MAX, ZOOM_MIN, zoom_by_keys,
};

impl<T: DiagramView> Editor<T> {
    /// Everything Tab moves through: each element, and the handles of the selected one.
    pub(super) fn focus_order(&self) -> Vec<Focus> {
        let mut order = Vec::new();
        // The selected arrow's ends first, to move onto other elements with arrow keys.
        if let Some(id) = &self.eng.selected_connection {
            let lines = T::arrow_lines(&self.eng, self.eng.layout(), None);
            for (end, _) in self.arrow_ends(&lines) {
                order.push(Focus::End(id.clone(), end));
            }
        }
        for element in self.eng.layout() {
            order.push(Focus::Element(element.id().clone()));
            if self.eng.selected_id() == Some(element.id()) {
                for corner in self.handles(element) {
                    order.push(Focus::Handle(element.id().clone(), corner));
                }
            }
        }
        order
    }

    /// Does what each key pressed on the canvas does.
    pub(super) fn keyboard_input(&mut self, ui: &mut Ui, rect: egui::Rect) {
        let events = ui.input(|i| i.events.clone());
        for event in events {
            let egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = event
            else {
                continue;
            };
            if self.applying_key(key) {
                continue;
            }
            let dir = match key {
                Key::ArrowLeft => Some(Dir::Left),
                Key::ArrowRight => Some(Dir::Right),
                Key::ArrowUp => Some(Dir::Up),
                Key::ArrowDown => Some(Dir::Down),
                _ => None,
            };
            if let Some(dir) = dir {
                self.direction_key(dir, modifiers, rect);
            } else if !self.viewing {
                self.edit_key(key, modifiers, rect);
            }
        }
    }

    /// While a tag is applied, Enter or Space puts the focused element in it or takes it out,
    /// and Escape stops applying it. Returns whether the key was one of these.
    fn applying_key(&mut self, key: Key) -> bool {
        if self.tag.applying.is_none() || self.viewing {
            return false;
        }
        if key == Key::Escape {
            self.apply_tag(None);
            return true;
        }
        if matches!(key, Key::Enter | Key::Space)
            && let Focus::Element(id) = self.focus.clone()
        {
            self.toggle_in_applying(&id);
            return true;
        }
        false
    }

    /// An arrow key: moves the selected arrow's end onto another element, or the arrow, or the
    /// focused element or handle, or else what's selected, such as with a selection box, and
    /// otherwise the canvas, as it always does while viewing. With Option (Alt), it goes to the
    /// closest element that way instead of moving one.
    fn direction_key(&mut self, dir: Dir, modifiers: egui::Modifiers, rect: egui::Rect) {
        let shift = modifiers.shift;
        if self.viewing {
            self.scroll_key(dir, shift, rect);
            return;
        }
        if let Focus::End(id, end) = self.focus.clone()
            && self.eng.selected_connection.as_ref() == Some(&id)
        {
            let step = if matches!(dir, Dir::Right | Dir::Down) {
                1
            } else {
                -1
            };
            if let Some(next) = self.eng.next_reconnect_target(&id, end, step) {
                self.act(None, |eng| {
                    eng.reconnect(&id, end, &next);
                });
            }
            return;
        }
        if self.eng.selected_connection.is_some() {
            let mut used = false;
            self.act(None, |eng| used = T::connection_key(eng, dir, shift));
            if used {
                return;
            }
        }
        let focused = match self.focus.clone() {
            Focus::Handle(id, corner) if self.eng.element(&id).is_some() => {
                self.act(None, |eng| eng.resize_key(&id, corner, dir, shift));
                return;
            }
            Focus::Element(id) if self.eng.element(&id).is_some() => Some(id),
            _ => None,
        };
        // Any one of several selected moves them all.
        let first = || self.eng.selected_elements().first().map(|e| e.id().clone());
        let Some(id) = focused.or_else(first) else {
            self.scroll_key(dir, shift, rect);
            return;
        };
        if modifiers.command || modifiers.ctrl {
            return;
        }
        if modifiers.alt {
            if !self.eng.in_group(&id) {
                self.focus_closest(&id, dir, rect);
            }
            return;
        }
        if !self.eng.is_selected(&id) {
            self.eng.select(&id);
        }
        self.act(None, |eng| eng.arrow_key(&id, dir, shift));
    }

    /// Selects and focuses the element closest to `from` in the direction `dir`, if there is
    /// one, shows it, and says what it is.
    fn focus_closest(&mut self, from: &ElementId, dir: Dir, rect: egui::Rect) {
        let Some(next) = self.eng.closest_in_direction(from, dir).cloned() else {
            return;
        };
        self.eng.select(next.id());
        self.selection_before_focus = None;
        self.focus = Focus::Element(next.id().clone());
        self.eng.announcement = self.eng.accessible_label(&next);
        self.reveal(next.rect, rect);
    }

    /// Whether an arrow key was pressed with elements selected and nothing focused, such as
    /// after adding one from the palette: the canvas takes it then. Not under a dialog or an
    /// open menu, nor when a control has the focus, whose key it is.
    pub(super) fn takes_direction_key(&self, ui: &Ui) -> bool {
        let ctx = ui.ctx();
        !self.viewing
            && !self.eng.selection.is_empty()
            && ctx.memory(|m| m.focused().is_none() && m.top_modal_layer().is_none())
            && !egui::Popup::is_any_open(ctx)
            && ui.input(|i| {
                [
                    Key::ArrowLeft,
                    Key::ArrowRight,
                    Key::ArrowUp,
                    Key::ArrowDown,
                ]
                .into_iter()
                .any(|key| i.key_pressed(key))
            })
    }

    /// Any other key while editing: moves the focus, or selects, renames, or removes.
    fn edit_key(&mut self, key: Key, modifiers: egui::Modifiers, rect: egui::Rect) {
        match key {
            Key::Tab => self.tab_key(modifiers.shift, rect),
            Key::Space if modifiers.shift || modifiers.command || modifiers.ctrl => {
                if let Focus::Element(id) = self.focus.clone() {
                    let base = self.selection_before_focus.take();
                    self.eng.toggle_selected(&id, base);
                }
            }
            // F2 types a new name in place, as double-clicking does.
            Key::F2 => {
                if let Focus::Element(id) = self.focus.clone() {
                    self.start_name_edit(&id, None);
                }
            }
            Key::Enter => {
                if let Focus::Element(id) = self.focus.clone() {
                    // Selecting it alone shows its properties; its name is focused then.
                    self.eng.select(&id);
                    self.focus_name = true;
                    self.side_tab = SideTab::Properties;
                    self.side_target = self.properties_target();
                }
            }
            Key::Escape => {
                self.eng.clear_selection();
            }
            Key::Delete | Key::Backspace => {
                self.act(None, |eng| {
                    eng.delete_selection();
                });
                if !self.eng.element_exists_focus(&self.focus) {
                    self.focus = Focus::Canvas;
                }
            }
            _ => {}
        }
    }

    /// Tab: moves the focus to the next of [`Editor::focus_order`], or `back` to the one before,
    /// shows it, and says what it is.
    fn tab_key(&mut self, back: bool, rect: egui::Rect) {
        let order = self.focus_order();
        if order.is_empty() {
            return;
        }
        let current = order.iter().position(|f| *f == self.focus);
        let next = match (current, back) {
            (None, false) => 0,
            (None, true) => order.len() - 1,
            (Some(i), false) => (i + 1) % order.len(),
            (Some(i), true) => (i + order.len() - 1) % order.len(),
        };
        self.focus = order[next].clone();
        // Focusing an element selects just it, unless it's already selected.
        if let Focus::Element(id) = &self.focus
            && !self.eng.is_selected(id)
        {
            let before = self.eng.selection.clone();
            self.eng.select(id);
            self.selection_before_focus = Some(before);
        }
        if let Some(element) = self.focused_element() {
            self.eng.announcement = self.eng.accessible_label(&element);
            self.reveal(element.rect, rect);
        }
        if let Focus::End(id, end) = &self.focus
            && let Some(connection) = self.eng.connection(id)
        {
            self.eng.announcement = format!(
                "{} of {}. Press arrow keys to move it onto another element.",
                match end {
                    ArrowEnd::Source => "Start",
                    ArrowEnd::Target => "End",
                },
                self.eng.connection_name(connection)
            );
        }
    }

    /// Cmd or Ctrl and + (or =) zooms in a step, and Cmd or Ctrl and - zooms out, around the
    /// middle of the canvas. The keys are taken, so egui doesn't scale the whole window too.
    pub(super) fn zoom_keys(&mut self, ui: &Ui, rect: egui::Rect) {
        let mut steps = 0i32;
        ui.input_mut(|i| {
            for modifiers in [egui::Modifiers::COMMAND, egui::Modifiers::CTRL] {
                for key in [Key::Plus, Key::Equals] {
                    while i.consume_key(modifiers, key) {
                        steps += 1;
                    }
                }
                while i.consume_key(modifiers, Key::Minus) {
                    steps -= 1;
                }
            }
        });
        if steps != 0 {
            self.zoom_to(zoom_by_keys(self.view.zoom, steps), rect);
        }
    }

    /// Zooms to `zoom`, around the middle of the canvas.
    pub(super) fn zoom_to(&mut self, zoom: f32, rect: egui::Rect) {
        self.view.zoom_around(zoom, rect.center(), rect);
        self.view.clamp(rect);
    }

    pub(super) fn zoom_toward(&mut self, zoom: f32) {
        match self.viewport {
            Some(rect) => self.zoom_to(zoom, rect),
            None => self.view.zoom = zoom.clamp(ZOOM_MIN, ZOOM_MAX),
        }
    }

    /// Moves the canvas for an arrow key, further with Shift.
    pub(super) fn scroll_key(&mut self, dir: Dir, shift: bool, rect: egui::Rect) {
        let step = if shift { 200.0 } else { 40.0 };
        self.view.scroll += match dir {
            Dir::Left => Vec2::new(step, 0.0),
            Dir::Right => Vec2::new(-step, 0.0),
            Dir::Up => Vec2::new(0.0, step),
            Dir::Down => Vec2::new(0.0, -step),
        };
        self.view.clamp(rect);
    }

    /// Cut, copy, and paste (Cmd or Ctrl and X, C, and V): the selected elements, with
    /// everything they hold and the arrows between them, as text on the system clipboard.
    pub(super) fn clipboard_input(&mut self, ui: &Ui) {
        let events = ui.input(|i| i.events.clone());
        for event in events {
            match event {
                egui::Event::Copy => match self.eng.copy_selection() {
                    Some(clip) => ui.ctx().copy_text(clip.to_text()),
                    None => self.eng.announcement = "Select elements to copy them.".into(),
                },
                egui::Event::Cut => {
                    let mut clip = None;
                    self.act(None, |eng| clip = eng.cut_selection());
                    match clip {
                        Some(clip) => ui.ctx().copy_text(clip.to_text()),
                        None => self.eng.announcement = "Select elements to cut them.".into(),
                    }
                    if !self.eng.element_exists_focus(&self.focus) {
                        self.focus = Focus::Canvas;
                    }
                }
                egui::Event::Paste(text) => match Clip::<T>::from_text(&text) {
                    Ok(mut clip) => {
                        // Pasted from another diagram, elements and arrows keep only the tags
                        // this one has.
                        let known = |t: &String| self.tag.tags.iter().any(|k| k.id == *t);
                        for element in &mut clip.elements {
                            element.tags.retain(known);
                        }
                        for arrow in &mut clip.connections {
                            arrow.tags.retain(known);
                        }
                        self.act(None, |eng| eng.paste(&clip));
                        if let Some(first) = self.eng.selection.first() {
                            self.focus = Focus::Element(first.clone());
                        }
                    }
                    Err(message) => {
                        self.eng.announcement.clone_from(&message);
                        self.notice = Some(message);
                    }
                },
                _ => {}
            }
        }
    }

    pub(super) fn focused_element(&self) -> Option<Laid<T>> {
        match &self.focus {
            Focus::Element(id) | Focus::Handle(id, _) => self.eng.laid(id).cloned(),
            Focus::End(..) | Focus::Canvas => None,
        }
    }

    /// Scrolls so `r` (world) is in view.
    pub(super) fn reveal(&mut self, r: Rect, viewport: egui::Rect) {
        let xf = self.view.transform(viewport);
        let screen = xf.rect(r);
        let mut d = Vec2::ZERO;
        if screen.min.x < viewport.min.x {
            d.x = viewport.min.x - screen.min.x + 20.0;
        } else if screen.max.x > viewport.max.x {
            d.x = viewport.max.x - screen.max.x - 20.0;
        }
        if screen.min.y < viewport.min.y {
            d.y = viewport.min.y - screen.min.y + 20.0;
        } else if screen.max.y > viewport.max.y {
            d.y = viewport.max.y - screen.max.y - 20.0;
        }
        self.view.scroll += d;
        self.view.clamp(viewport);
    }
}
