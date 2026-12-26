//! A diagram and the diagrams its elements open as the pages of one draw.io file.

use std::collections::{BTreeMap, BTreeSet};

use hiero_core::export::drawio::{DrawioPage, FIRST_PAGE_ID, Stamp, combine_pages};
use hiero_core::model::DiagramId;
use hiero_core::stored::{ContentError, StoredDiagram};

use crate::{ops, sub_diagram_of};

/// A diagram as a draw.io file, with the diagrams its elements open (and the ones theirs open)
/// as more pages after it, then any of `sub_diagrams` (its sub diagrams, and theirs) no
/// element opens. Each such element links to its diagram's page. `load` gives a diagram by
/// id, with the stamp for its legend; one it can't give, or that can't be drawn, is left out,
/// with no link to it. Only the first diagram's own problems are errors.
pub fn drawio_with_sub_diagrams(
    diagram: &StoredDiagram,
    stamp: Option<&Stamp>,
    sub_diagrams: &[DiagramId],
    load: impl Fn(&DiagramId) -> Option<(StoredDiagram, Option<Stamp>)>,
) -> Result<String, ContentError> {
    let first = ops(diagram.meta.diagram_type).to_drawio(diagram, stamp)?;
    // Every diagram reached, in order, drawn; ones that can't be drawn are dropped.
    let mut pages: Vec<(StoredDiagram, String)> = vec![(diagram.clone(), first)];
    let mut seen: BTreeSet<DiagramId> = BTreeSet::from([diagram.meta.id.clone()]);
    let mut next = 0;
    let mut unlinked = sub_diagrams.iter();
    loop {
        // What the next page links to; once every page's links are followed, the next sub
        // diagram nothing links to, with what it links to after it.
        let targets: Vec<DiagramId> = match pages.get(next) {
            Some((current, _)) => {
                next += 1;
                current
                    .content
                    .elements
                    .iter()
                    .filter_map(sub_diagram_of)
                    .collect()
            }
            None => match unlinked.find(|id| !seen.contains(*id)) {
                Some(id) => vec![id.clone()],
                None => break,
            },
        };
        for target in targets {
            if !seen.insert(target.clone()) {
                continue;
            }
            if let Some((found, stamp)) = load(&target)
                && let Ok(file) = ops(found.meta.diagram_type).to_drawio(&found, stamp.as_ref())
            {
                pages.push((found, file));
            }
        }
    }
    let page_ids: BTreeMap<&DiagramId, String> = pages
        .iter()
        .enumerate()
        .map(|(i, (d, _))| {
            let page = if i == 0 {
                FIRST_PAGE_ID.to_owned()
            } else {
                d.meta.id.to_string()
            };
            (&d.meta.id, page)
        })
        .collect();
    let pages: Vec<DrawioPage> = pages
        .iter()
        .map(|(d, file)| DrawioPage {
            id: page_ids[&d.meta.id].clone(),
            file: file.clone(),
            links: d
                .content
                .elements
                .iter()
                .filter_map(|e| {
                    let page = page_ids.get(&sub_diagram_of(e)?)?;
                    Some((e.id.clone(), page.clone()))
                })
                .collect(),
        })
        .collect();
    if let [only] = pages.as_slice()
        && only.links.is_empty()
    {
        return Ok(only.file.clone());
    }
    Ok(combine_pages(&pages))
}
