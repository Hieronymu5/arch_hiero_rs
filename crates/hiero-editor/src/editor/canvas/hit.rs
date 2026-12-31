//! What's under the pointer on the canvas: elements, and the selection's handles, corners, and
//! ends.

use crate::editor::{
    ArrowEnd, ArrowLine, Bend, Corner, DiagramView, END_TARGET, Editor, Engine, Laid, Point, Pos2,
    Transform, VERTEX_TARGET, without_vertex,
};

impl<T: DiagramView> Editor<T> {
    /// The corner of the selected arrow under the screen point `pos`, of `lines`, with the
    /// arrow it bends.
    pub(in crate::editor) fn vertex_at<'a>(
        &self,
        lines: &'a [ArrowLine],
        pos: Pos2,
        xf: &Transform,
    ) -> Option<(&'a Bend, usize)> {
        let selected = self.eng.selected_connection.as_ref()?;
        let bend = lines.iter().find(|l| l.id == *selected)?.bend.as_ref()?;
        let index = bend
            .line
            .geometry
            .vertices
            .iter()
            .position(|v| (xf.pos(*v) - pos).length() <= VERTEX_TARGET)?;
        Some((bend, index))
    }

    /// The selected arrow's ends, while editing, where they can be dragged onto other
    /// elements: each, and where it's drawn. An arrow drawn on the line of one back the other
    /// way, as a physical diagram's are, starts where that one ends.
    pub(in crate::editor) fn arrow_ends(&self, lines: &[ArrowLine]) -> Vec<(ArrowEnd, Point)> {
        if self.viewing {
            return Vec::new();
        }
        let Some(id) = self.eng.selected_connection.as_ref() else {
            return Vec::new();
        };
        let (Some(line), Some(connection)) =
            (lines.iter().find(|l| l.id == *id), self.eng.connection(id))
        else {
            return Vec::new();
        };
        if !T::reconnectable(&self.eng, connection) {
            return Vec::new();
        }
        let reversed = line.bend.as_ref().is_some_and(|b| b.id != line.id);
        let (start, end) = if reversed {
            (line.to, line.from)
        } else {
            (line.from, line.to)
        };
        vec![(ArrowEnd::Source, start), (ArrowEnd::Target, end)]
    }

    /// The end of the selected arrow under the screen point `pos`, and where its other end is.
    pub(in crate::editor) fn arrow_end_at(
        &self,
        lines: &[ArrowLine],
        pos: Pos2,
        xf: &Transform,
    ) -> Option<(ArrowEnd, Point)> {
        let ends = self.arrow_ends(lines);
        let (end, _) = ends
            .iter()
            .find(|(_, p)| (xf.pos(*p) - pos).length() <= END_TARGET)?;
        let anchor = ends.iter().find(|(e, _)| *e == end.other())?.1;
        Some((*end, anchor))
    }

    /// Takes away the corner of the selected arrow under the screen point `pos`, if there is
    /// one. Returns whether there was.
    pub(crate) fn remove_vertex_at(&mut self, pos: Pos2, xf: &Transform) -> bool {
        let lines = T::arrow_lines(&self.eng, self.eng.layout(), None);
        let Some((bend, index)) = self.vertex_at(&lines, pos, xf) else {
            return false;
        };
        let (id, geometry) = (bend.id.clone(), &bend.line.geometry);
        let (routing, vertices) = (geometry.routing, without_vertex(&geometry.vertices, index));
        self.act(None, |eng| {
            eng.set_arrow_corners(&id, routing, vertices, "corner removed");
        });
        true
    }

    /// The element under a world point: figures and boxes over the containers they're in.
    pub(in crate::editor) fn element_at(eng: &Engine<T>, p: Point) -> Option<&Laid<T>> {
        let layout = eng.layout();
        let hit = |e: &&Laid<T>| T::drawn_rect(eng, e).contains_point(p);
        layout
            .iter()
            .rev()
            .find(|e| !e.is_container && hit(e))
            .or_else(|| layout.iter().rev().find(hit))
    }

    pub(in crate::editor) fn connect_handle(&self, xf: &Transform, element: &Laid<T>) -> Pos2 {
        if let Some(at) = T::connect_handle_at(&self.eng, element) {
            return xf.pos(at);
        }
        // Centred on the middle of the right edge, as in the prototype.
        let r = T::arrow_rect(&self.eng, element);
        xf.pos(Point::new(r.right(), r.y + r.height / 2.0))
    }

    /// Whether the connect handle is over one of `element`'s resize handles, so one of them
    /// can't be pressed.
    #[cfg(feature = "testing")]
    pub(crate) fn connect_handle_covers_a_resize_handle(&self, element: &Laid<T>) -> bool {
        let xf = self.view.transform(egui::Rect::ZERO);
        let connect = self.connect_handle(&xf, element);
        self.handles(element).into_iter().any(|corner| {
            let at = xf.pos(Engine::<T>::handle_position(element, corner));
            (at - connect).length() < crate::editor::CONNECT_RADIUS
        })
    }

    pub(in crate::editor) fn handles(&self, element: &Laid<T>) -> Vec<Corner> {
        if self.resizing && element.is_resizable {
            vec![Corner::TopLeft, Corner::BottomRight]
        } else {
            Vec::new()
        }
    }
}
