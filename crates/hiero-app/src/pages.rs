//! The app's pages: the list of diagrams, the Add diagram form and a diagram's Settings, the editor
//! with its toolbar, and a diagram's history; and the dialogs over them.

mod about;
mod details;
mod dialogs;
mod editor_page;
mod grid;
mod header;
mod history;
mod list;
mod theme_picker;
mod view_controls;

use egui::{RichText, Ui};
use hiero_editor::theme::{CONTENT_INSET, palette};
use hiero_store::Status;

use crate::brand::TypeTone;
pub(crate) use grid::{TREE_INDENT, TREE_TOGGLE, leaf_marker, ruled_grid, tree_toggle};
pub(crate) use view_controls::{CHEVRON, chevron, quiet_button};

/// `text` as an error is shown.
pub(crate) fn error_text(ui: &Ui, text: &str) -> RichText {
    RichText::new(text).color(palette(ui).error)
}

/// The margin egui's central panel keeps around a page.
const PAGE_MARGIN: f32 = 8.0;

/// Shows `add` indented to line up with the logo's lettering, so nothing on a page starts left
/// of it.
pub fn under_logo<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .inner_margin(egui::Margin {
            left: CONTENT_INSET,
            ..Default::default()
        })
        .show(ui, add)
        .inner
}

/// The room between a page's table, such as the diagram list, and the scroll bar on its right.
const TABLE_SCROLL_GAP: f32 = 16.0;

/// A status's colours, as the type pills': green for a release, yellow for a draft.
const fn status_tone(status: Status) -> TypeTone {
    if status.saved {
        TypeTone::Green
    } else {
        TypeTone::Yellow
    }
}

#[cfg(test)]
mod tests;
