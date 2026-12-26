//! The Tags and Scenes sidebar panel.

use super::{
    Color32, CursorIcon, DiagramRequest, DiagramView, Editor, ICON_BUTTON, RichText, Sense, Stroke,
    Ui, choice_button, eye_icon, icon_button, next_icon, palette, pause_icon, play_icon,
    previous_icon, quiet_icon,
};

impl<T: DiagramView> Editor<T> {
    /// The Tags panel, or while viewing a diagram with scenes, the Scenes panel.
    pub(in crate::editor) fn tags_ui(&mut self, ui: &mut Ui) {
        if self.viewing && !self.tag.scenes.is_empty() {
            self.scenes_ui(ui);
        } else if !self.tag.tags.is_empty() {
            self.tag_list_ui(ui);
        }
    }

    pub(super) fn tag_list_ui(&mut self, ui: &mut Ui) {
        let colors = palette(ui);
        let hidden_count = self
            .tag
            .tags
            .iter()
            .filter(|t| self.tag.hidden.contains(&t.id))
            .count();
        let all_shown = hidden_count == 0;
        let none_shown = hidden_count == self.tag.tags.len();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            // As big as a field's label.
            let text = RichText::new("Tags").font(crate::fonts::font_id(
                crate::widgets::PROPERTIES_HEADING_SIZE,
                hiero_core::text::Weight::SemiBold,
            ));
            if self.viewing {
                ui.label(text);
            } else {
                // The heading opens where tags are added, renamed, and deleted.
                let response = ui
                    .add(egui::Label::new(text).sense(Sense::click()))
                    .on_hover_text("Add, rename, and delete tags")
                    .on_hover_cursor(CursorIcon::PointingHand);
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::Role::Link,
                        true,
                        "Tags: add, rename, and delete tags",
                    )
                });
                if response.hovered() {
                    let rect = response.rect;
                    ui.painter().hline(
                        rect.x_range(),
                        rect.bottom() - 1.0,
                        Stroke::new(1.0, colors.accent),
                    );
                }
                if response.clicked() {
                    self.request = Some(DiagramRequest::EditTags);
                }
            }
            // The eye for every tag: faint while only some show.
            let hint = if all_shown {
                "Hide all tags"
            } else {
                "Show all tags"
            };
            let eye = quiet_icon(ui, "Show all tags", hint, Some(all_shown), |p, c, col| {
                let col = if !all_shown && !none_shown {
                    col.gamma_multiply(0.5)
                } else {
                    col
                };
                eye_icon(p, c, col, !none_shown);
            });
            if eye.clicked() {
                self.set_all_tags(!all_shown);
            }
        });
        // 5 pixels under the heading, as the palette's headings have.
        ui.add_space(9.0);
        let mut toggle = None;
        for tag in &self.tag.tags {
            let hidden = self.tag.hidden.contains(&tag.id);
            let applying = self.tag.applying.as_deref() == Some(tag.id.as_str());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let verb = if hidden { "Show" } else { "Hide" };
                // The whole row shows or hides the tag. The tag being applied, from the
                // toolbar's tag button, has its name in the accent, and bold.
                let width = ui.available_width();
                let (rect, response) =
                    ui.allocate_exact_size(egui::vec2(width, ICON_BUTTON), Sense::click());
                let response = response
                    .on_hover_text(format!("{verb} {}", tag.name))
                    .on_hover_cursor(CursorIcon::PointingHand);
                response.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::Role::Button,
                        true,
                        !hidden,
                        format!("Show {}", tag.name),
                    )
                });
                let color = if response.hovered() {
                    ui.painter()
                        .rect_filled(rect, 6, colors.accent.gamma_multiply(0.12));
                    colors.accent
                } else {
                    colors.text_muted
                };
                eye_icon(
                    ui.painter(),
                    egui::pos2(rect.left() + ICON_BUTTON / 2.0, rect.center().y),
                    color,
                    !hidden,
                );
                // A long name is cut short at the row's end, ending in "…".
                let body = egui::TextStyle::Body.resolve(ui.style());
                let font = if applying {
                    crate::fonts::font_id(body.size, hiero_core::text::Weight::SemiBold)
                } else {
                    body
                };
                let mut job = egui::text::LayoutJob::simple_singleline(
                    tag.name.clone(),
                    font,
                    Color32::PLACEHOLDER,
                );
                job.wrap =
                    egui::text::TextWrapping::truncate_at_width(rect.width() - ICON_BUTTON - 8.0);
                let galley = ui.painter().layout_job(job);
                let text_color = if hidden {
                    colors.text_muted
                } else if response.hovered() || applying {
                    colors.accent
                } else {
                    colors.text
                };
                let at = egui::pos2(
                    rect.left() + ICON_BUTTON + 4.0,
                    rect.center().y - galley.size().y / 2.0,
                );
                if hidden {
                    let y = rect.center().y;
                    ui.painter().hline(
                        at.x..=at.x + galley.size().x,
                        y,
                        Stroke::new(1.0, colors.text_muted),
                    );
                }
                ui.painter().galley(at, galley, text_color);
                if response.has_focus() {
                    ui.painter().rect_stroke(
                        rect,
                        6,
                        Stroke::new(2.0, colors.accent),
                        egui::StrokeKind::Inside,
                    );
                }
                if response.clicked() {
                    toggle = Some(tag.id.clone());
                }
            });
        }
        if let Some(id) = toggle {
            self.toggle_tag(&id);
        }
    }

    pub(super) fn scenes_ui(&mut self, ui: &mut Ui) {
        let now = ui.input(|i| i.time);
        // None while everything has faded, before the first scene comes in.
        let index = self.scene_index();
        let last = self.tag.scenes.len() - 1;
        let playing = self.tag.playing.is_some();
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let width = (ui.available_width() - 12.0) / 3.0;
            let previous = ui.add_enabled_ui(index.is_some_and(|i| i > 0), |ui| {
                icon_button(ui, previous_icon, "Previous scene", width)
            });
            if previous.inner.clicked() {
                self.go_to_scene(index.unwrap_or(0).saturating_sub(1), now);
            }
            let (icon, name): (crate::theme::ButtonIcon, _) = if playing {
                (pause_icon, "Pause")
            } else {
                (play_icon, "Play the scenes")
            };
            if icon_button(ui, icon, name, width).clicked() {
                self.toggle_play(now);
            }
            let next = ui.add_enabled_ui(index.is_none_or(|i| i < last), |ui| {
                icon_button(ui, next_icon, "Next scene", width)
            });
            if next.inner.clicked() {
                self.go_to_scene(index.map_or(0, |i| (i + 1).min(last)), now);
            }
        });
        ui.add_space(8.0);
        let mut go = None;
        for (i, scene) in self.tag.scenes.iter().enumerate() {
            if choice_button(ui, &scene.name, 28.0, Some(i) == index).clicked() {
                go = Some(i);
            }
        }
        if let Some(i) = go {
            self.go_to_scene(i, now);
        }
    }
}
