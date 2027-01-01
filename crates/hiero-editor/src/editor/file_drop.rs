//! Files dropped on the canvas from outside the app, for a type that takes them.

use super::{DiagramView, Editor, Focus, Transform, Ui};

impl<T: DiagramView> Editor<T> {
    /// Gives the type the files dropped on the canvas this frame, as one undo step. Where they
    /// landed is where the pointer is, which the app sees to while files are dragged over it.
    pub(super) fn take_dropped_files(&mut self, ui: &Ui, response: &egui::Response, xf: Transform) {
        if !T::TAKES_FILES || ui.ctx().memory(|m| m.top_modal_layer().is_some()) {
            return;
        }
        let (files, at) = ui.input(|i| (i.raw.dropped_files.clone(), i.pointer.latest_pos()));
        let Some(at) = at.filter(|p| !files.is_empty() && response.rect.contains(*p)) else {
            return;
        };
        let read: Vec<(String, Vec<u8>)> = files
            .iter()
            .filter_map(|file| {
                let name = file.path().file_name()?.to_string_lossy().into_owned();
                Some((name, file.bytes().ok()?))
            })
            .collect();
        if read.is_empty() {
            self.notice = Some("That file couldn't be read.".into());
            return;
        }
        let mut problem = None;
        self.act(None, |eng| {
            problem = T::drop_files(eng, &read, xf.world(at));
        });
        if problem.is_some() {
            self.notice = problem;
        }
        self.focus = Focus::Canvas;
        response.request_focus();
    }
}
