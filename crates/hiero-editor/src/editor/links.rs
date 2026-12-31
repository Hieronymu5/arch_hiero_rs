//! Sub-diagram link marks: finding which element opens a diagram, and painting link marks
//! and link hover highlights.

use std::collections::BTreeSet;

use egui::Ui;
use hiero_core::engine::{El, Laid};
use hiero_core::geometry::Point;
use hiero_core::look::{HOVER_EXTRA_WIDTH, link_mark};
use hiero_core::model::{DiagramId, ElementId};
use hiero_core::scene::{Node, Scene, first_text_color, outlines};

use super::{DiagramView, Drag, Editor, badge_height, dark_canvas};
use crate::paint::{Transform, paint_nodes};

/// Link marks as made: for the content's changes, what tags hid, and the perspective shown,
/// which moves a mark below its badge.
pub(super) type LinkMarks = (u64, BTreeSet<ElementId>, Option<String>, Vec<Node>);

impl<T: DiagramView> Editor<T> {
    /// The diagram an element opens, when it still exists, with its name.
    pub(super) fn opens(&self, element: &El<T>) -> Option<(&DiagramId, &str)> {
        let id = element.sub_diagram_id.as_ref()?;
        self.diagram_names
            .get_key_value(id)
            .map(|(id, name)| (id, name.as_str()))
    }

    /// The topmost element under a world point that opens a diagram.
    fn opener_element_at(&self, p: Point) -> Option<&Laid<T>> {
        let layout = self.eng.layout();
        // While viewing, what its tags hide can't be clicked.
        let hidden = if self.viewing {
            self.tag_hidden()
        } else {
            BTreeSet::new()
        };
        let hit = |e: &&Laid<T>| {
            !hidden.contains(&e.el.id) && T::drawn_rect(&self.eng, e).contains_point(p)
        };
        layout
            .iter()
            .rev()
            .filter(|e| !e.is_container)
            .chain(layout.iter().rev().filter(|e| e.is_container))
            .filter(hit)
            .find(|e| self.opens(&e.el).is_some())
    }

    /// The diagram that the topmost element under a world point opens.
    pub(super) fn opener_at(&self, p: Point) -> Option<(&DiagramId, &str)> {
        self.opens(&self.opener_element_at(p)?.el)
    }

    /// The element under the pointer that opens a diagram, while nothing is being dragged:
    /// the one a click opens while viewing, or selects while editing.
    fn link_hovered(&self, ui: &Ui, response: &egui::Response, xf: Transform) -> Option<&Laid<T>> {
        if !response.hovered() || !matches!(self.drag, Drag::None) {
            return None;
        }
        let p = xf.world(ui.input(|i| i.pointer.hover_pos())?);
        if self.viewing {
            self.opener_element_at(p)
        } else {
            Self::element_at(&self.eng, p).filter(|e| self.opens(&e.el).is_some())
        }
    }

    /// The mark that says an element opens a diagram, in the colour of its name, with thicker
    /// lines when `bold`.
    fn link_mark_for(&self, element: &Laid<T>, bold: bool) -> Node {
        let scene = T::scene(&self.eng, std::slice::from_ref(element), None);
        let color = first_text_color(&scene.nodes, &scene.text_color)
            .unwrap_or_else(|| scene.text_color.clone());
        link_mark(self.link_mark_place(element), &color, bold)
    }

    /// Where `element`'s link mark goes: where its type puts it, or, while the perspective
    /// shown badges it, below the badge on its top-right corner, so the badge doesn't cover it.
    fn link_mark_place(&self, element: &Laid<T>) -> Point {
        let at = T::link_mark_at(&self.eng, element);
        let badged = self
            .perspective
            .as_deref()
            .is_some_and(|name| matches!(T::perspective_of(element, name), Some(Some(_))));
        if !badged {
            return at;
        }
        let below = element.rect.y + badge_height() / 2.0 + hiero_core::look::LINK_MARK_GAP;
        Point::new(at.x, at.y.max(below))
    }

    /// Shows the mark in the top-right corner of each element in `elements` that opens a
    /// diagram. They're made again only when the content changes or while dragging.
    pub(super) fn paint_link_marks(
        &mut self,
        painter: &egui::Painter,
        scene: &Scene,
        xf: Transform,
        elements: &[Laid<T>],
        dragging: bool,
        hidden: &BTreeSet<ElementId>,
    ) {
        let changes = self.eng.changes();
        let marks = match &self.link_marks {
            Some((made, was_hidden, perspective, marks))
                if !dragging
                    && *made == changes
                    && was_hidden == hidden
                    && *perspective == self.perspective =>
            {
                marks.clone()
            }
            _ => {
                // None on what its tags hide, which is faint or not drawn.
                let marks: Vec<Node> = elements
                    .iter()
                    .filter(|e| self.opens(&e.el).is_some() && !hidden.contains(&e.el.id))
                    .map(|e| self.link_mark_for(e, false))
                    .collect();
                self.link_marks = (!dragging).then(|| {
                    (
                        changes,
                        hidden.clone(),
                        self.perspective.clone(),
                        marks.clone(),
                    )
                });
                marks
            }
        };
        let dark = dark_canvas(painter.ctx());
        paint_nodes(painter, scene, &marks, xf, &mut self.cache, dark);
    }

    /// Thickens the lines of the hovered element that opens a diagram, and its mark.
    pub(super) fn paint_link_hover(
        &mut self,
        painter: &egui::Painter,
        xf: Transform,
        response: &egui::Response,
        ui: &Ui,
    ) {
        let Some(element) = self.link_hovered(ui, response, xf) else {
            return;
        };
        let scene = T::scene(&self.eng, std::slice::from_ref(element), None);
        let mut nodes = outlines(&scene.nodes, HOVER_EXTRA_WIDTH);
        nodes.push(self.link_mark_for(element, true));
        paint_nodes(
            painter,
            &scene,
            &nodes,
            xf,
            &mut self.cache,
            dark_canvas(ui.ctx()),
        );
    }
}
