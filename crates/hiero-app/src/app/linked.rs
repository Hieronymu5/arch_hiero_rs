//! What an element that opens a diagram does: opening it, with the perspective shown kept, and
//! adding one for it.

use super::{App, DetailsForm, DetailsTab, DiagramId, DiagramRequest, Page};

impl App {
    /// Does what the open diagram's editor asked: opens the diagram an element opens, or
    /// starts adding one for an element.
    pub fn editor_request(&mut self) {
        let Some(open) = &mut self.open else {
            return;
        };
        let Some(request) = open.editor.take_request() else {
            return;
        };
        let from = open.record.meta.id.clone();
        let diagram_type = open.record.meta.diagram_type;
        match request {
            DiagramRequest::Open { diagram, viewing } => self.follow(&diagram, viewing),
            DiagramRequest::EditTags => {
                self.start_details();
                self.form.tab = DetailsTab::Tags;
            }
            DiagramRequest::Add { element, name } => {
                // A sub diagram starts as the same type as the diagram it's in. Its type may
                // say what it starts as for this element, such as a C4 container diagram with a
                // boundary round a system; otherwise it's one level more detailed, where the
                // type has levels.
                let start = open
                    .editor
                    .content()
                    .elements
                    .iter()
                    .find(|e| e.id == element)
                    .and_then(|e| hiero_registry::ops(diagram_type).sub_diagram_start(e));
                let subtypes = diagram_type.subtypes();
                let current = subtypes
                    .iter()
                    .position(|s| s.id == open.record.subtype())
                    .unwrap_or_default();
                let subtype = match &start {
                    Some(start) => Some(start.subtype.to_owned()),
                    None => subtypes
                        .get(current + 1)
                        .or_else(|| subtypes.get(current))
                        .map(|s| s.id.to_owned()),
                };
                self.form = DetailsForm {
                    name,
                    diagram_type: Some(diagram_type),
                    subtype,
                    starting: start.map(|s| (diagram_type, s.content)),
                    opened_from: Some((from, element)),
                    focus_name: true,
                    ..DetailsForm::default()
                };
                self.go(Page::New);
            }
        }
    }

    /// Opens the diagram an element of the open one opens, showing the same perspective, if it
    /// has it.
    pub(super) fn follow(&mut self, id: &DiagramId, viewing: bool) {
        let perspective = self.open.as_ref().and_then(|o| o.editor.perspective());
        self.open_diagram(id, viewing);
        if self.open.as_ref().is_some_and(|o| o.record.meta.id == *id) {
            self.keep_perspective(perspective.as_deref());
        }
    }

    /// Shows the perspective `name` on the diagram just opened, if any of its elements have it.
    pub(super) fn keep_perspective(&mut self, name: Option<&str>) {
        if let (Some(open), Some(name)) = (&mut self.open, name)
            && open.editor.perspective_names().iter().any(|n| n == name)
        {
            open.editor.set_perspective(Some(name));
        }
    }
}
