//! The draw.io cells of elements and arrows, and what placing them needs.

use super::{
    DiagramColors, ElementId, HashMap, LineWeight, LookElement, Point, Rect, Style, cell,
    escape_xml, fmt_num, rect_attributes, round2,
};

mod arrows;
mod elements;
mod on_line;

pub(super) use arrows::arrow_cells;
pub(super) use elements::element_cell;

/// What placing a cell needs: the elements by id, how far the top-level ones move to make room
/// for the heading and the page margin, and the diagram's colours and line weight.
pub(super) struct Page<'a> {
    pub(super) by_id: HashMap<&'a ElementId, &'a LookElement>,
    pub(super) offset_x: f64,
    pub(super) offset_y: f64,
    pub(super) colors: &'a DiagramColors,
    pub(super) weight: LineWeight,
}

impl Page<'_> {
    /// Where `e` goes: its corner, relative to its parent's when it has one, and its parent's
    /// cell id ("1", the page, when it has none).
    pub(super) fn place(&self, e: &LookElement) -> (f64, f64, String) {
        let Page {
            ref by_id,
            offset_x,
            offset_y,
            ..
        } = *self;
        match e.parent_id.as_ref().and_then(|p| by_id.get(p)) {
            Some(parent) => (
                e.rect.x - parent.rect.x,
                e.rect.y - parent.rect.y,
                escape_xml(parent.id.as_str()),
            ),
            None => (e.rect.x + offset_x, e.rect.y + offset_y, "1".into()),
        }
    }

    /// `e`'s own cell, saying `html`.
    fn cell(&self, e: &LookElement, html: &str, style: &Style) -> String {
        let (left, top, parent) = self.place(e);
        cell(
            e.id.as_str(),
            &escape_xml(html),
            &style.build(),
            &parent,
            &rect_attributes(Rect::new(left, top, e.rect.width, e.rect.height)),
        )
    }

    /// `p` on the page.
    fn point(&self, p: Point) -> (String, String) {
        (
            fmt_num(round2(p.x + self.offset_x)),
            fmt_num(round2(p.y + self.offset_y)),
        )
    }
}
