//! A workspace from a DSL, with where its views' elements are taken from the `workspace.json`
//! beside it, as Structurizr Lite and on-premises do (`DefaultLayoutMergeStrategy`), following
//! the prototype's `layout-merge.ts`: each view without automatic layout takes the positions
//! of the view with the same key, each element matched by its canonical name, else by its name
//! and kind. The DSL holds no positions, so without this every view would be laid out
//! automatically.

use super::index::index_model;
use super::workspace::{ModelView, Workspace};

/// `workspace` with its views' elements placed as `layout`'s are.
pub fn merge_layout(mut workspace: Workspace, layout: &Workspace) -> Workspace {
    let target = index_model(&workspace);
    let source = index_model(layout);
    let (Some(views), Some(theirs)) = (workspace.views.as_mut(), layout.views.as_ref()) else {
        return workspace;
    };
    let merge = |mine: &mut ModelView, theirs: &[&ModelView]| {
        if mine.automatic_layout.is_some() {
            return;
        }
        let Some(from) = theirs.iter().find(|v| v.view.key == mine.view.key) else {
            return;
        };
        let placed: Vec<_> = from
            .elements
            .iter()
            .flatten()
            .map(|e| (e, source.element(&e.id)))
            .collect();
        for element in mine.elements.iter_mut().flatten() {
            let Some(entry) = target.element(&element.id) else {
                continue;
            };
            let found = placed
                .iter()
                .find(|(_, s)| s.is_some_and(|s| s.canonical_name == entry.canonical_name))
                .or_else(|| {
                    placed.iter().find(|(_, s)| {
                        s.is_some_and(|s| s.name == entry.name && s.model_type == entry.model_type)
                    })
                });
            if let Some((at, _)) = found {
                element.x = at.x;
                element.y = at.y;
            }
        }
    };
    macro_rules! each {
        ($field:ident, $get:expr) => {
            if let Some(list) = views.$field.as_mut() {
                let theirs: Vec<&ModelView> = theirs.$field.iter().flatten().map($get).collect();
                for view in list.iter_mut() {
                    merge(&mut view.view, &theirs);
                }
            }
        };
    }
    each!(system_landscape_views, |v| &v.view);
    each!(system_context_views, |v| &v.view);
    each!(container_views, |v| &v.view);
    each!(component_views, |v| &v.view);
    each!(dynamic_views, |v| &v.view);
    each!(deployment_views, |v| &v.view);
    if let Some(list) = views.custom_views.as_mut() {
        let theirs: Vec<&ModelView> = theirs.custom_views.iter().flatten().collect();
        for view in list.iter_mut() {
            merge(view, &theirs);
        }
    }
    workspace
}
