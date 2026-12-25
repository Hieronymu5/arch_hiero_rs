//! Keyboard input: moving the focus, nudging and removing, zooming, scrolling, and the clipboard.

use super::{
    ArrowEnd, Clip, DiagramView, Dir, Editor, Focus, FocusExists, Key, Laid, Rect, SideTab, Ui,
    Vec2, ZOOM_DEFAULT, ZOOM_MAX, ZOOM_MIN, zoom_by_keys,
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
            // While a tag is applied, Enter or Space puts the focused element in it or takes it
            // out, and Escape stops applying it.
            if self.tag.applying.is_some() && !self.viewing {
                if key == Key::Escape {
                    self.apply_tag(None);
                    continue;
                }
                if matches!(key, Key::Enter | Key::Space)
                    && let Focus::Element(id) = self.focus.clone()
                {
                    self.toggle_in_applying(&id);
                    continue;
                }
            }
            let shift = modifiers.shift;
            let dir = match key {
                Key::ArrowLeft => Some(Dir::Left),
                Key::ArrowRight => Some(Dir::Right),
                Key::ArrowUp => Some(Dir::Up),
                Key::ArrowDown => Some(Dir::Down),
                _ => None,
            };
            if let Some(dir) = dir {
                if self.viewing {
                    self.scroll_key(dir, shift, rect);
                    continue;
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
                    continue;
                }
                if self.eng.selected_connection.is_some() {
                    let mut used = false;
                    self.act(None, |eng| used = T::connection_key(eng, dir, shift));
                    if used {
                        continue;
                    }
                }
                match self.focus.clone() {
                    Focus::Element(id) if self.eng.element(&id).is_some() => {
                        if !self.eng.is_selected(&id) {
                            self.eng.select(&id);
                        }
                        self.act(None, |eng| eng.arrow_key(&id, dir, shift));
                    }
                    Focus::Handle(id, corner) if self.eng.element(&id).is_some() => {
                        self.act(None, |eng| eng.resize_key(&id, corner, dir, shift));
                    }
                    _ => self.scroll_key(dir, shift, rect),
                }
                continue;
            }
            if self.viewing {
                continue;
            }
            match key {
                Key::Tab => {
                    let order = self.focus_order();
                    if order.is_empty() {
                        continue;
                    }
                    let current = order.iter().position(|f| *f == self.focus);
                    let next = match (current, shift) {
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
                Key::Space if shift || modifiers.command || modifiers.ctrl => {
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
                    if self.eng.element_exists_focus(&self.focus) {
                        continue;
                    }
                    self.focus = Focus::Canvas;
                }
                _ => {}
            }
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

    /// Zooms in `steps` steps, or out with `steps` below 0, around the middle of the canvas, as
    /// the toolbar's zoom buttons do. Before the canvas has been shown it only changes the zoom.
    pub fn zoom_by(&mut self, steps: i32) {
        self.zoom_toward(zoom_by_keys(self.view.zoom, steps));
    }

    /// Zooms back to the canvas's own size, as the toolbar's zoom does.
    pub fn reset_zoom(&mut self) {
        self.zoom_toward(ZOOM_DEFAULT);
    }

    pub(super) fn zoom_toward(&mut self, zoom: f32) {
        match self.viewport {
            Some(rect) => self.zoom_to(zoom, rect),
            None => self.view.zoom = zoom.clamp(ZOOM_MIN, ZOOM_MAX),
        }
    }

    /// Draws the canvas `percent` large, within the zoom's limits, such as the zoom it was last
    /// drawn at.
    pub fn set_zoom_percent(&mut self, percent: u32) {
        #[expect(clippy::cast_precision_loss, reason = "a percentage")]
        self.zoom_toward(percent as f32 / 100.0);
    }

    /// How large the canvas is drawn, as a whole percentage.
    pub fn zoom_percent(&self) -> u32 {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the zoom is between 10% and 200%"
        )]
        let percent = (self.view.zoom * 100.0).round() as u32;
        percent
    }

    /// Whether there's further to zoom in, and further to zoom out.
    pub fn can_zoom(&self) -> (bool, bool) {
        (
            self.view.zoom < ZOOM_MAX - 1e-3,
            self.view.zoom > ZOOM_MIN + 1e-3,
        )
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

    pub fn has_content(&self) -> bool {
        !self.eng.elements().is_empty()
    }
}
