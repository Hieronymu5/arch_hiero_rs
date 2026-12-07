//! Each diagram's last zoom, kept between runs, so a diagram opens, and comes back from another
//! page, as large as it was last drawn; and each view of a C4 model's, as each is drawn at a
//! size of its own.

use egui::{Context, Id};
use hiero_core::model::DiagramId;

/// How many diagrams' and views' zooms are kept, the most recently zoomed first.
const KEPT: usize = 500;

fn key() -> Id {
    Id::unique("hiero-app.zooms")
}

/// The zooms kept, as percentages, the most recently zoomed first.
fn zooms(ctx: &Context) -> Vec<(String, u32)> {
    ctx.data_mut(|d| d.get_persisted(key())).unwrap_or_default()
}

/// The zoom `id` was last drawn at, if it's been zoomed.
pub fn remembered(ctx: &Context, id: &DiagramId) -> Option<u32> {
    remembered_as(ctx, id.as_str())
}

/// Keeps `percent` as the zoom `id` was last drawn at.
pub fn remember(ctx: &Context, id: &DiagramId, percent: u32) {
    remember_as(ctx, id.as_str(), percent);
}

/// What the zoom of view `view` of C4 model `id` is kept as.
pub fn view_key(id: &DiagramId, view: &str) -> String {
    format!("{id} {view}")
}

/// The zoom kept as `kept`, if there is one.
pub fn remembered_as(ctx: &Context, kept: &str) -> Option<u32> {
    zooms(ctx)
        .into_iter()
        .find(|(k, _)| k == kept)
        .map(|(_, percent)| percent)
}

/// How many diagrams' and views' zooms are kept.
pub fn count(ctx: &Context) -> usize {
    zooms(ctx).len()
}

/// Forgets every zoom kept.
pub fn clear(ctx: &Context) {
    ctx.data_mut(|d| d.insert_persisted(key(), Vec::<(String, u32)>::new()));
}

/// Keeps `percent` as the zoom kept as `kept`.
pub fn remember_as(ctx: &Context, kept: &str, percent: u32) {
    let mut zooms = zooms(ctx);
    if zooms.first() == Some(&(kept.to_owned(), percent)) {
        return;
    }
    // The most recent first, so the oldest are the ones let go.
    zooms.retain(|(k, _)| k != kept);
    zooms.insert(0, (kept.to_owned(), percent));
    zooms.truncate(KEPT);
    ctx.data_mut(|d| d.insert_persisted(key(), zooms));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_diagram_keeps_its_last_zoom_the_oldest_let_go() {
        let ctx = Context::default();
        let a = DiagramId("a".into());
        assert_eq!(remembered(&ctx, &a), None);
        remember(&ctx, &a, 150);
        remember(&ctx, &DiagramId("b".into()), 60);
        remember(&ctx, &a, 120);
        assert_eq!(remembered(&ctx, &a), Some(120));
        assert_eq!(remembered(&ctx, &DiagramId("b".into())), Some(60));
        for i in 0..KEPT {
            remember(&ctx, &DiagramId(format!("x{i}")), 100);
        }
        assert_eq!(remembered(&ctx, &a), None);
        assert_eq!(count(&ctx), KEPT);
        clear(&ctx);
        assert_eq!(count(&ctx), 0);
    }

    #[test]
    fn each_view_of_a_model_keeps_its_own_zoom() {
        let ctx = Context::default();
        let model = DiagramId("m".into());
        let context = view_key(&model, "context");
        let deployment = view_key(&model, "deployment-Live");
        remember_as(&ctx, &context, 83);
        remember_as(&ctx, &deployment, 70);
        assert_eq!(remembered_as(&ctx, &context), Some(83));
        assert_eq!(remembered_as(&ctx, &deployment), Some(70));
        // Not the model's own zoom, nor another model's views'.
        assert_eq!(remembered(&ctx, &model), None);
        assert_eq!(
            remembered_as(&ctx, &view_key(&DiagramId("n".into()), "context")),
            None
        );
    }
}
