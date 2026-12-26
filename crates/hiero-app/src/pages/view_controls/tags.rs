//! The toolbar's tag buttons, shown while editing a diagram with tags.

use egui::{RichText, Ui};
use hiero_editor::theme::palette;
use hiero_editor::{DiagramEditor, fonts};

use super::{
    BUTTON, CHEVRON, GAP, NAME_PADDING, name_and_chevron, name_font, name_width, quiet_button,
};

/// Where the tag last chosen from the toolbar is kept, while the app runs. One that the
/// diagram open doesn't have gives way to its top tag.
fn tag_choice_id() -> egui::Id {
    egui::Id::unique("hiero-app.tag-choice")
}

/// The size of the names in the list of tags, as the current one's in the toolbar, and the
/// most the list takes across before a name wraps.
const TAG_MENU_FONT: f32 = 13.0;
const TAG_MENU_WIDTH: f32 = 240.0;

/// The tag the buttons are for.
pub(super) struct CurrentTag {
    id: String,
    name: String,
    /// Whether clicking elements puts them in it.
    tagging: bool,
}

impl CurrentTag {
    /// The tag being applied, otherwise the one last chosen, otherwise the top one.
    pub(super) fn of(ui: &Ui, editor: &dyn DiagramEditor) -> Option<Self> {
        let tags = editor.tag_names();
        let applying = editor.applying_tag();
        let chosen: Option<String> = ui.data(|d| d.get_temp(tag_choice_id()));
        let (id, name) = applying
            .as_ref()
            .or(chosen.as_ref())
            .and_then(|id| tags.iter().find(|(t, _)| t == id))
            .or(tags.first())?
            .clone();
        Some(Self {
            id,
            name,
            tagging: applying.is_some(),
        })
    }

    /// How wide the button with its name is.
    fn name_width(&self, ui: &Ui) -> f32 {
        NAME_PADDING + name_width(ui, &self.name, self.tagging) + 4.0 + CHEVRON + 4.0
    }

    /// How wide both buttons are, with the gaps after them.
    pub(super) fn width(&self, ui: &Ui) -> f32 {
        BUTTON.x + GAP + self.name_width(ui) + GAP
    }
}

/// The toolbar's tag buttons, while editing a diagram with tags: the tag icon, which turns
/// tagging with the current tag on and off, so clicking elements puts them in it or takes them
/// out, and the current tag's name beside it, which lists the tags to choose another. The
/// current tag is the top one until another is chosen, and choosing one turns tagging on.
/// While tagging, both are shaded; Escape or pressing empty canvas turns it off too.
pub(super) fn tag_buttons(ui: &mut Ui, editor: &mut dyn DiagramEditor, current: &CurrentTag) {
    let CurrentTag { id, name, tagging } = current;
    let tagging = *tagging;
    let font = name_font(tagging);
    let name_width = current.name_width(ui);
    let label = format!("Tag elements with {name}");
    let icon = quiet_button(ui, BUTTON, &label, true, Some(tagging), |p, c, col| {
        hiero_editor::theme::tag_icon(p, c, 18.0, col, tagging);
    });
    let hint = if tagging {
        format!("Stop tagging elements with {name}")
    } else {
        format!("Tag elements with {name} by selecting them")
    };
    if icon.on_hover_text(hint).clicked() {
        editor.apply_tag(if tagging { None } else { Some(id) });
    }
    let menu_id = egui::Id::unique("hiero-app.tag-menu");
    let open = egui::Popup::is_id_open(ui.ctx(), menu_id);
    let size = egui::vec2(name_width, BUTTON.y);
    let picker = quiet_button(
        ui,
        size,
        &format!("Tag: {name}. Choose another"),
        true,
        Some(tagging || open),
        |p, c, col| {
            let left = c.x - name_width / 2.0 + NAME_PADDING;
            name_and_chevron(p, egui::pos2(left, c.y), name, &font, col);
        },
    )
    .on_hover_text("Choose the tag");
    let tags = editor.tag_names();
    let mut chosen = None;
    egui::Popup::menu(&picker)
        .id(menu_id)
        .align(egui::RectAlign::BOTTOM_END)
        .show(|ui| {
            hiero_editor::widgets::menu_heading(ui, "Tag elements with");
            // Long names wrap, their lines closer together than the tags are, in the size of
            // the tag's name in the toolbar.
            ui.set_max_width(TAG_MENU_WIDTH);
            ui.spacing_mut().button_padding = egui::vec2(8.0, 3.0);
            for (tag_id, tag_name) in &tags {
                let current = tag_id == id;
                let text = format!("{}  {tag_name}", if current { "✓" } else { "   " });
                let text = RichText::new(text)
                    .font(fonts::font_id(
                        TAG_MENU_FONT,
                        hiero_core::text::Weight::Regular,
                    ))
                    .line_height(Some((TAG_MENU_FONT * 1.2).round()));
                let text = if current {
                    text.color(palette(ui).accent).strong()
                } else {
                    text
                };
                let button = egui::Button::new(text)
                    .wrap()
                    .min_size(egui::vec2(0.0, 24.0))
                    .corner_radius(6.0);
                if ui.add(button).clicked() {
                    chosen = Some(tag_id.clone());
                }
            }
        });
    // Choosing a tag makes it current, and tags with it.
    if let Some(tag) = chosen {
        ui.data_mut(|d| d.insert_temp(tag_choice_id(), tag.clone()));
        editor.apply_tag(Some(&tag));
    }
}
