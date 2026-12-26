//! What's drawn on the canvas, by name, and where: for the app's dev hooks, which click things by
//! name. The canvas is painted, so its elements aren't widgets with labels of their own.

use egui::{Context, Id, Pos2, Rect};

/// Each element's name and arrow's text on the canvas, and where on screen to click it.
#[derive(Debug, Clone, Default)]
struct CanvasNames(Vec<(String, Rect)>);

/// Asks the canvas to note its names from the next frame on, and takes those it noted since
/// last asked.
pub fn take(ctx: &Context) -> Vec<(String, Rect)> {
    ctx.data_mut(|d| std::mem::take(d.get_temp_mut_or_default::<CanvasNames>(Id::NULL)).0)
}

/// Notes the canvas's `names`, once they've been asked for, leaving out those outside `canvas`.
pub(crate) fn note(ctx: &Context, canvas: Rect, names: impl FnOnce() -> Vec<(String, Rect)>) {
    if ctx.data(|d| d.get_temp::<CanvasNames>(Id::NULL)).is_none() {
        return;
    }
    let mut names = names();
    names.retain(|(name, at)| !name.is_empty() && canvas.contains(at.center()));
    ctx.data_mut(|d| d.insert_temp(Id::NULL, CanvasNames(names)));
}

/// Where to click an element drawn at `rect`: near its top, as what it holds is further down.
pub(crate) fn element_spot(rect: Rect) -> Rect {
    let at = Pos2::new(
        rect.center().x,
        rect.top() + (rect.height() / 2.0).min(12.0),
    );
    Rect::from_center_size(at, egui::Vec2::splat(4.0))
}
