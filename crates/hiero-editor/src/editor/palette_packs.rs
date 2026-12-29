//! The palette of a diagram with optional packs of entries, such as a physical diagram's AWS
//! icons: the type's own entries in a group of their own, then each pack's groups, all closed
//! until opened, under a filter.

use hiero_core::geometry::Point;

use super::{
    DiagramView, Editor, Focus, PaletteDrag, RichText, Ui, heading, palette,
    palette_button_with_room,
};
use crate::paint::paint_icon_uri;
use crate::theme::palette_group_button;

/// An entry of a pack: its id, as the type knows it, and its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PackItem {
    pub id: &'static str,
    pub label: &'static str,
}

/// Entries of a pack under one heading, such as AWS's "Compute".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackGroup {
    pub label: &'static str,
    /// The colour of the stripe down its heading's left side.
    pub color: &'static str,
    pub items: Vec<PackItem>,
}

/// A pack a diagram has in its palette, such as AWS's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PalettePack {
    pub id: &'static str,
    pub label: &'static str,
    pub groups: Vec<PackGroup>,
}

/// The heading of the type's own entries.
const GENERAL: &str = "General";
/// The size of an item's icon on its button.
const ITEM_ICON: f32 = 18.0;

/// The packs with only what `query` picks: an item by its own name, or by its group's or its
/// pack's, or its pack's id. Groups and packs left empty are dropped.
fn filtered(packs: Vec<PalettePack>, query: &str) -> Vec<PalettePack> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return packs;
    }
    let named = |text: &str| text.to_lowercase().contains(&query);
    packs
        .into_iter()
        .filter_map(|mut pack| {
            let whole = named(pack.label) || named(pack.id);
            for group in &mut pack.groups {
                if !whole && !named(group.label) {
                    group.items.retain(|i| named(i.label));
                }
            }
            pack.groups.retain(|g| !g.items.is_empty());
            (!pack.groups.is_empty()).then_some(pack)
        })
        .collect()
}

impl<T: DiagramView> Editor<T> {
    /// The palette with `packs` in it.
    pub(super) fn packs_ui(&mut self, ui: &mut Ui, packs: Vec<PalettePack>) {
        self.filter_field(ui);
        let query = self.palette_filter.trim().to_lowercase();
        let searching = !query.is_empty();
        let mut own = self.offered_entries();
        if searching && !GENERAL.to_lowercase().contains(&query) {
            own.retain(|(_, _, label)| label.to_lowercase().contains(&query));
        }
        let packs = filtered(packs, &query);
        if own.is_empty() && packs.is_empty() {
            ui.label(RichText::new("No matching elements.").color(palette(ui).text_muted));
        }
        if !own.is_empty() {
            if self.group_toggle(ui, GENERAL, GENERAL, None, Some(own.len()), searching) {
                ui.add_space(4.0);
                for (index, kind, label) in own {
                    self.palette_entry(ui, index, kind, label);
                }
            }
            ui.add_space(4.0);
        }
        for pack in packs {
            ui.add_space(8.0);
            heading(ui, pack.label);
            ui.add_space(5.0);
            for group in pack.groups {
                let key = format!("{}:{}", pack.id, group.label);
                let count = Some(group.items.len());
                let color = Some(group.color);
                if self.group_toggle(ui, &key, group.label, color, count, searching) {
                    ui.add_space(4.0);
                    for item in group.items {
                        self.pack_item(ui, item);
                    }
                }
                ui.add_space(4.0);
            }
        }
    }

    /// The button that opens and closes the group `key`, named `text`, with a stripe of `color`
    /// and how many entries it has. Returns whether it's open, as all are while `searching`.
    pub(super) fn group_toggle(
        &self,
        ui: &mut Ui,
        key: &str,
        text: &str,
        color: Option<&str>,
        count: Option<usize>,
        searching: bool,
    ) -> bool {
        // Which groups are open, by key, for every diagram of the type while the app runs.
        let open_id = egui::Id::unique("hiero-editor.palette-open").with(T::ID);
        let mut open: std::collections::BTreeSet<String> =
            ui.data(|d| d.get_temp(open_id)).unwrap_or_default();
        let stripe = self.palette_stripe(ui, color);
        let is_open = searching || open.contains(key);
        if palette_group_button(ui, text, is_open, stripe, count).clicked() && !searching {
            if is_open {
                open.remove(key);
            } else {
                open.insert(key.to_owned());
            }
            ui.data_mut(|d| d.insert_temp(open_id, open));
            return !is_open;
        }
        is_open
    }

    /// The button for a pack's `item`, with its icon, which adds it when clicked, or where it's
    /// dragged to.
    fn pack_item(&mut self, ui: &mut Ui, item: PackItem) {
        let id = self.salt.with(("palette-item", item.id));
        let response = ui
            .dnd_drag_source(id, PaletteDrag::Item(item), |ui| {
                palette_button_with_room(ui, item.label, 28.0, ITEM_ICON + 8.0)
            })
            .response;
        let rect = response.rect;
        // Only those in sight: a pack has hundreds, each drawn from its SVG the first time.
        if ui.is_rect_visible(rect)
            && let Some(uri) = T::pack_item_icon(item.id)
        {
            let at = egui::Rect::from_min_size(
                egui::pos2(rect.left() + 8.0, rect.center().y - ITEM_ICON / 2.0),
                egui::Vec2::splat(ITEM_ICON),
            );
            paint_icon_uri(ui.painter(), &mut self.cache, &uri, at);
        }
        self.keep_press(ui, id, PaletteDrag::Item(item));
        if response.clicked() {
            self.add_pack_item(item, None);
        }
    }

    /// Adds a pack's `item`: at `at`, where it was dropped, or else at a free spot.
    pub(super) fn add_pack_item(&mut self, item: PackItem, at: Option<Point>) {
        self.act(None, |eng| T::add_pack_item(eng, item.id, at));
        let added = self.eng.selected_id().cloned();
        self.focus = added.map_or(Focus::Canvas, Focus::Element);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packs() -> Vec<PalettePack> {
        let item = |id, label| PackItem { id, label };
        let group = |label, items| PackGroup {
            label,
            color: "#000000",
            items,
        };
        vec![
            PalettePack {
                id: "aws",
                label: "AWS",
                groups: vec![
                    group("Compute", vec![item("a", "Amazon EC2"), item("b", "Batch")]),
                    group("Storage", vec![item("c", "Amazon S3")]),
                ],
            },
            PalettePack {
                id: "gcp",
                label: "Google Cloud",
                groups: vec![group("Products", vec![item("d", "Cloud Run")])],
            },
        ]
    }

    fn found(query: &str) -> Vec<&'static str> {
        let groups = filtered(packs(), query).into_iter().flat_map(|p| p.groups);
        groups.flat_map(|g| g.items).map(|i| i.id).collect()
    }

    #[test]
    fn the_filter_picks_by_item_group_and_pack() {
        assert_eq!(found(""), ["a", "b", "c", "d"]);
        assert_eq!(found(" ec2 "), ["a"]);
        assert_eq!(found("compute"), ["a", "b"]);
        assert_eq!(found("google"), ["d"]);
        assert_eq!(found("GCP"), ["d"]);
        assert!(found("nothing").is_empty());
    }
}
