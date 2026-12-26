//! The Views tab: the view showing, the tabs to choose another, and the palette and zoom each has.

use std::collections::BTreeMap;

use egui::{RichText, Ui};
use hiero_core::model::ElementId;
use hiero_editor::editor::{DiagramEditor, DiagramRequest};
use hiero_editor::theme::{bar_tab, page_button, palette};
use hiero_registry::c4_model::apply_view_edit;
use hiero_structurizr::Workspace;
use hiero_structurizr::model::views::{
    ModelViewKind, choice_of_key, hidden_in_deployment, relationship_between, view_key, view_name,
    with_all_shown_in_deployment,
};

use super::ModelEditor;
use super::side::Selected;

/// The palette a view offers, by place in the C4 type's palette, each with the label it's
/// shown with, if not its own: on the context, people, software systems, and elements; on a
/// container view, containers, in its system; on a component view, components; and on a
/// deployment view, deployment and infrastructure nodes, and instances, drawn as containers
/// are. A container's kind, such as a database, is a tag, given on its Look.
pub(super) fn palette_for(kind: ModelViewKind) -> Vec<(usize, Option<&'static str>)> {
    use hiero_c4::model::{C4Kind, PALETTE};
    let first = |kind: C4Kind, label: &str| {
        PALETTE
            .iter()
            .position(|k| k.kind == kind && k.entry_label() == label)
    };
    let entries: Vec<(Option<usize>, Option<&'static str>)> = match kind {
        ModelViewKind::Context => vec![
            (first(C4Kind::Person, "Person"), None),
            (first(C4Kind::System, "System"), Some("Software System")),
            (first(C4Kind::Element, "Element"), None),
        ],
        ModelViewKind::Container => vec![(first(C4Kind::Container, "Container"), None)],
        ModelViewKind::Component => vec![(first(C4Kind::Component, "Component"), None)],
        ModelViewKind::Deployment => vec![
            (first(C4Kind::Boundary, "Deployment Node"), None),
            (
                first(C4Kind::InfrastructureNode, "Infrastructure Node"),
                None,
            ),
            (first(C4Kind::Container, "Container"), Some("Instance")),
        ],
    };
    entries
        .into_iter()
        .filter_map(|(index, label)| Some((index?, label)))
        .collect()
}

/// The colours of the stripes on the `offered` palette entries, from `workspace`'s styles, as
/// the prototype's: a boundary's border, or its text's colour; any other's border, the C4
/// colour nearest its background's, or a yellow background itself. Blue's border when the
/// styles set none.
pub(super) fn palette_colors(
    workspace: &Workspace,
    offered: &[(usize, Option<&'static str>)],
) -> BTreeMap<usize, String> {
    use hiero_c4::model::{C4Kind, PALETTE};
    use hiero_core::palette::{BLUE, GREEN, ORANGE, RED};
    use hiero_structurizr::style::{element_style, hex_color, nearest_c4_color};
    use hiero_structurizr::workspace::ColorScheme;
    let configuration = workspace
        .views
        .as_ref()
        .and_then(|v| v.configuration.as_ref());
    let style = |tags: &[&str]| element_style(configuration, tags, ColorScheme::Light);
    let color_of = |kind: C4Kind| -> Option<String> {
        let tag = match kind {
            C4Kind::Boundary => {
                let style = style(&["Element", "Deployment Node"]);
                return hex_color(style.stroke.as_deref())
                    .or_else(|| hex_color(style.color.as_deref()));
            }
            C4Kind::Person => "Person",
            C4Kind::System => "Software System",
            C4Kind::Container => "Container",
            C4Kind::Component => "Component",
            C4Kind::InfrastructureNode => "Infrastructure Node",
            C4Kind::Element => "",
        };
        let style = if tag.is_empty() {
            style(&["Element"])
        } else {
            style(&["Element", tag])
        };
        if let Some(background) = hex_color(style.background.as_deref())
            && hiero_core::color::is_yellow_fill(&background)
        {
            return Some(background);
        }
        hex_color(style.stroke.as_deref()).or_else(|| {
            let colors = match nearest_c4_color(style.background.as_deref())? {
                "green" => GREEN,
                "orange" => ORANGE,
                "red" => RED,
                _ => BLUE,
            };
            Some(colors.border.to_owned())
        })
    };
    offered
        .iter()
        .filter_map(|&(index, _)| {
            let kind = PALETTE.get(index)?.kind;
            Some((
                index,
                color_of(kind).unwrap_or_else(|| BLUE.border.to_owned()),
            ))
        })
        .collect()
}

impl ModelEditor {
    /// The views offered for what's chosen, each a tab, after a bar, in the row of the page's
    /// tabs.
    pub(super) fn view_tabs_ui(&mut self, ui: &mut Ui) {
        let offered = self.offered();
        if offered.is_empty() {
            return;
        }
        // A short line between, in the inputs' border colour.
        let (bar, _) = ui.allocate_exact_size(egui::vec2(7.0, 30.0), egui::Sense::hover());
        ui.painter().vline(
            bar.center().x,
            (bar.center().y - 11.0)..=(bar.center().y + 11.0),
            egui::Stroke::new(1.0, palette(ui).input_border),
        );
        let mut chosen = None;
        for choice in &offered {
            let label = match choice.kind {
                ModelViewKind::Deployment => format!(
                    "Deployment: {}",
                    choice.environment.as_deref().unwrap_or("")
                ),
                kind => kind.label().to_owned(),
            };
            let name = view_name(&self.workspace, choice);
            if bar_tab(ui, &label, self.view.as_ref() == Some(choice))
                .on_hover_text(name)
                .clicked()
            {
                chosen = Some(choice.clone());
            }
        }
        if let Some(choice) = chosen {
            self.view = Some(choice);
            self.redraw();
        }
    }

    pub(super) fn views_ui(&mut self, ui: &mut Ui) {
        let offered = self.offered();
        if offered.is_empty() {
            ui.add_space(12.0);
            ui.label(
                RichText::new(
                    "There's nothing to draw yet: add a person or a software system to the model.",
                )
                .weak(),
            );
            return;
        }
        self.keep_view_zoom(ui.ctx());
        let salt = self.salt;
        let rect = ui.available_rect_before_wrap();
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
            ui.set_clip_rect(rect);
            // Editing, the canvas's sidebar leaves its Properties tab to what's selected in the
            // view, as the model has it.
            if let Some(slot) = self.canvas.ui_beside(ui) {
                ui.scope_builder(egui::UiBuilder::new().max_rect(slot), |ui| {
                    ui.set_clip_rect(slot);
                    egui::ScrollArea::vertical()
                        .id_salt(salt.with("selected"))
                        .auto_shrink(false)
                        .show(ui, |ui| {
                            hiero_editor::editor::sidebar_content(ui, |ui| self.side_ui(ui));
                        });
                });
            }
        });
        // A system or container clicked opens its view.
        if let Some(DiagramRequest::Open { diagram, .. }) = self.canvas.take_request()
            && let Some(choice) = choice_of_key(&diagram.0)
        {
            self.follow_to(choice);
        }
        if let Some(notice) = self.canvas.take_notice() {
            self.notice = Some(notice);
        }
        let changes = self.canvas.take_changes();
        if changes.is_empty() || self.viewing {
            return;
        }
        let Some(drawn) = self.drawn.clone() else {
            return;
        };
        let mut after = drawn.diagram.clone();
        after.content = self.canvas.content();
        let edit = apply_view_edit(&self.workspace, &drawn, &after);
        self.notice = edit.notices.last().cloned();
        if edit.workspace == self.workspace {
            // Nothing the model holds changed: the view goes back to how the model draws it.
            self.redraw();
        } else {
            self.commit(edit.workspace, None);
        }
        // What was added is selected in the view, as it's drawn now.
        if let Some(added) = edit.added
            && let Some(shown) = self.drawn.as_ref().and_then(|d| d.element_of(&added))
        {
            let shown = ElementId(shown.to_owned());
            self.canvas.select_element(&shown);
        }
    }

    /// What's selected in the view being edited, as the model has it.
    pub(super) fn selected_in_view(&self) -> Option<Selected> {
        let drawn = self.drawn.as_ref()?;
        if let Some(element) = self.canvas.selected_element() {
            return drawn
                .model_id(&element.0)
                .map(|id| Selected::Element(id.to_owned()));
        }
        let arrow = self.canvas.selected_arrow()?;
        let shown = arrow.0.strip_prefix("r-")?;
        relationship_between(&self.workspace, shown).map(Selected::Relationship)
    }

    /// Each view keeps a zoom of its own, between runs: a view shown is drawn at the zoom it was
    /// last drawn at, from its top-left corner, or, the first time, as large as shows as much
    /// of it as can be, from 50% to 100%; and the zoom it's drawn at is kept as it changes.
    pub(super) fn keep_view_zoom(&mut self, ctx: &egui::Context) {
        let Some(choice) = self.drawn.as_ref().map(|d| d.choice.clone()) else {
            return;
        };
        let kept = crate::zoom_memory::view_key(&self.diagram_id, &view_key(&choice));
        if self.zoomed_view.as_ref() == Some(&kept) {
            if let Some(percent) = self.canvas.zoom_to_remember() {
                crate::zoom_memory::remember_as(ctx, &kept, percent);
            }
            return;
        }
        match crate::zoom_memory::remembered_as(ctx, &kept) {
            Some(percent) => {
                self.canvas.set_zoom_percent(percent);
                self.canvas.show_from_start();
            }
            None => self.canvas.fit_on_next_draw(),
        }
        self.zoomed_view = Some(kept);
    }

    /// A deployment view with what's hidden from it: a way to show it again.
    pub(super) fn hidden_toolbar(&mut self, ui: &mut Ui) {
        let Some(environment) = self
            .view
            .as_ref()
            .filter(|v| v.kind == ModelViewKind::Deployment)
            .and_then(|v| v.environment.clone())
        else {
            return;
        };
        let (elements, relationships) = hidden_in_deployment(&self.workspace, &environment);
        let hidden = elements.len() + relationships.len();
        if hidden > 0
            && page_button(ui, &format!("Show Hidden ({hidden})"), false)
                .on_hover_text(
                    "Show the elements and relationships hidden from this deployment view",
                )
                .clicked()
        {
            let next = with_all_shown_in_deployment(&self.workspace, &environment);
            self.commit(next, None);
        }
    }
}
