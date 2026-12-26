//! The editor's layout: the canvas with the palette and properties panels beside it.

use super::{
    DiagramEditor, DiagramView, Drag, Editor, Panels, Sense, SideTab, Ui, VIEW_HELP, Vec2,
    lock_button, panels, set_panels, sidebar_content,
};

/// How far the panels' content is in from the window's edge: the editor reaches the edges, past
/// the page's 8pt margin, and content lines up with the logo, that margin and `CONTENT_INSET` in.
const INSET: i8 = crate::theme::CONTENT_INSET + 8;

/// The panels' width while editing: wide enough for the properties, as the prototype's 18rem.
const SIDEBAR_WIDTH: f32 = 290.0;

/// The width of the tags or scenes while viewing: just wide enough for the longest name, "Load
/// Balancer".
const ELEMENTS_WIDTH: u16 = 149;

/// A panel's frame, with its content `left` and `right` in from its sides.
fn panel_frame(ui: &Ui, left: i8, right: i8) -> egui::Frame {
    egui::Frame::side_top_panel(ui.style()).inner_margin(egui::Margin {
        left,
        right,
        top: 2,
        bottom: 2,
    })
}

impl<T: DiagramView> Editor<T> {
    /// As [`Editor::ui`]; when the page shows the properties itself (see
    /// [`Editor::set_properties_panel`]) and the Properties tab is showing, where on the sidebar
    /// to draw them.
    pub fn ui_beside(&mut self, ui: &mut Ui) -> Option<egui::Rect> {
        let panels = panels(ui.ctx());
        if !self.viewing {
            self.palette_keys(ui);
            self.follow_side_tab(panels.locked);
        }
        if self.show_help {
            self.help_ui(ui);
        }
        let perspectives = self.perspective_names();
        if !perspectives.contains(&self.perspective.clone().unwrap_or_default()) {
            self.perspective = None;
        }
        let mut slot = None;
        if !self.viewing {
            slot = self.sidebar_ui(ui, panels);
            if panels.docked {
                slot = self.docked_properties_ui(ui);
            }
        } else if self.tag.has_any() {
            self.viewed_tags_ui(ui);
        }
        self.canvas_panel(ui);
        // Something selected on the canvas shows its properties on the next frame.
        if !self.viewing && self.properties_target() != self.side_target {
            ui.ctx().request_repaint();
        }
        slot
    }

    /// The help, across the top.
    fn help_ui(&self, ui: &mut Ui) {
        egui::Frame::new()
            .inner_margin(egui::Margin {
                left: INSET,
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

    /// The sidebar while editing: the Elements and Properties on tabs, or, docked, only the
    /// Elements, as the Properties have a panel of their own. Returns where the page is to draw
    /// the properties, as [`Editor::ui_beside`] does.
    fn sidebar_ui(&mut self, ui: &mut Ui, panels: Panels) -> Option<egui::Rect> {
        let mut slot = None;
        // No margin on the right: what scrolls keeps it inside, so its scroll bar runs at the
        // panel's edge rather than over the fields.
        egui::Panel::left(self.salt.with("sidebar"))
            .frame(panel_frame(ui, INSET, 0))
            .resizable(true)
            .default_size(SIDEBAR_WIDTH)
            .size_range(220.0..=480.0)
            .show(ui, |ui| {
                // The panel keeps the width of what's in it, and the tabs are only as wide as
                // their names: filled, so it keeps its own.
                ui.set_min_width(ui.available_width());
                ui.add_space(4.0);
                if panels.docked {
                    self.elements_ui(ui);
                    return;
                }
                self.side_tabs(ui, panels);
                ui.add_space(10.0);
                match self.side_tab {
                    SideTab::Elements => self.elements_ui(ui),
                    SideTab::Properties => slot = self.properties_ui(ui),
                }
            });
        slot
    }

    /// The sidebar's tabs, as those of a page's bar, such as a C4 model's Views and Properties,
    /// with the padlock that keeps the tab chosen at their right.
    fn side_tabs(&mut self, ui: &mut Ui, panels: Panels) {
        sidebar_content(ui, |ui| {
            ui.horizontal(|ui| {
                for (tab, label) in [
                    (SideTab::Elements, "Elements"),
                    (SideTab::Properties, "Properties"),
                ] {
                    if crate::theme::bar_tab(ui, label, self.side_tab == tab).clicked() {
                        self.side_tab = tab;
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if lock_button(ui, panels.locked).clicked() {
                        set_panels(
                            ui.ctx(),
                            Panels {
                                locked: !panels.locked,
                                ..panels
                            },
                        );
                    }
                });
            })
        });
    }

    /// The Properties docked on the right, as wide as the sidebar, their content in from the
    /// canvas by a little and from the window's edge as the sidebar's is. Returns as
    /// [`Editor::sidebar_ui`] does.
    fn docked_properties_ui(&mut self, ui: &mut Ui) -> Option<egui::Rect> {
        egui::Panel::right(self.salt.with("properties"))
            .frame(panel_frame(ui, 8, 0))
            .resizable(true)
            .default_size(SIDEBAR_WIDTH)
            .size_range(220.0..=480.0)
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.add_space(4.0);
                self.properties_ui(ui)
            })
            .inner
    }

    /// The tags or scenes while viewing a diagram with some; without, the canvas has the whole
    /// width.
    fn viewed_tags_ui(&mut self, ui: &mut Ui) {
        // Its id carries the default width, so a width saved before the default changed is
        // dropped, and a second part, so the widths the scene buttons once pushed it to are
        // dropped too.
        egui::Panel::left(self.salt.with(("elements", ELEMENTS_WIDTH, 2)))
            .frame(panel_frame(ui, INSET, INSET))
            .resizable(true)
            .default_size(f32::from(ELEMENTS_WIDTH))
            .size_range(134.0..=360.0)
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| self.tags_ui(ui));
            });
    }

    /// The canvas, in the room left, with what screen readers hear of each change.
    fn canvas_panel(&mut self, ui: &mut Ui) {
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
}
