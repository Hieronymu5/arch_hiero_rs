//! The high level conceptual type's properties panel and its place in the shared editor.

use egui::Ui;
use hiero_core::engine::{Conn, Engine, Laid, validate_length};
use hiero_core::name_size::font_size_choices;
use hiero_core::perspectives;
use hiero_core::perspectives::Perspective;
use hiero_core::scene::Scene;
use hiero_editor::Slide;
use hiero_editor::formatting::{ColorChoice, ElementFormatting, Format};
use hiero_editor::widgets::{self, text_field};
use hiero_editor::{ArrowLine, DiagramView, PropsCx};

use crate::model::{BlockArrow, Color, DESCRIPTION_MAX, HighLevel, HighLevelKind};
use crate::scene::{drawn_arrows, scene_of};

impl DiagramView for HighLevel {
    fn element_formatting(_eng: &Engine<Self>, element: &Laid<Self>) -> ElementFormatting {
        let kind = element.el.kind;
        let current = element.el.props.font_size_of(kind);
        let choices = Color::CHOICES
            .into_iter()
            .map(|c| ColorChoice {
                value: c.label().to_owned(),
                label: c.label().to_owned(),
                fill: c.colors().fill.to_owned(),
                border: c.colors().border.to_owned(),
            })
            .collect();
        ElementFormatting {
            align: None,
            font_size: Some((current, font_sizes(current))),
            color: Some((element.el.props.color_of(kind).label().to_owned(), choices)),
            ..ElementFormatting::default()
        }
    }

    fn with_format(
        _eng: &Engine<Self>,
        element: &Laid<Self>,
        format: &Format,
    ) -> Option<hiero_core::engine::El<Self>> {
        let mut with = element.el.clone();
        match format {
            Format::FontSize(size) => with.props.font_size = Some(*size),
            Format::Color(value) => {
                with.props.color = Some(Color::CHOICES.into_iter().find(|c| c.label() == value)?);
            }
            _ => return None,
        }
        Some(with)
    }

    /// The border of the colour it starts in.
    fn palette_color(
        _eng: &Engine<Self>,
        entry: &'static hiero_core::model::KindInfo<HighLevelKind>,
    ) -> Option<String> {
        Some(entry.kind.default_color().colors().border.to_owned())
    }

    const HELP: &'static str = crate::HELP;

    fn scene(eng: &Engine<Self>, layout: &[Laid<Self>], _slide: Option<Slide<'_>>) -> Scene {
        scene_of(eng, layout)
    }

    fn arrow_lines(
        eng: &Engine<Self>,
        layout: &[Laid<Self>],
        _slide: Option<Slide<'_>>,
    ) -> Vec<ArrowLine> {
        drawn_arrows(eng, layout)
            .into_iter()
            .map(|a| ArrowLine {
                id: a.id,
                from: a.from,
                to: a.to,
                boxes: Vec::new(),
                labels: Vec::new(),
                bend: None,
            })
            .collect()
    }

    fn perspectives(eng: &Engine<Self>) -> Vec<String> {
        perspectives::names(
            eng.elements()
                .iter()
                .map(|e| e.props.perspectives.as_slice()),
        )
    }

    /// A group, round the blocks it holds, shows its value from the perspective when it has one, but isn't faded
    /// when it hasn't.
    fn perspective_of(element: &Laid<Self>, name: &str) -> Option<Option<Perspective>> {
        let shown = perspectives::shown(&element.el.props.perspectives, name);
        if shown.is_none() && element.el.kind == HighLevelKind::Group {
            return None;
        }
        Some(shown)
    }

    fn element_properties(ui: &mut Ui, cx: &mut PropsCx<'_, Self>, element: &Laid<Self>) {
        let mut with = element.el.clone();
        let kind = element.el.kind;
        let props = &element.el.props;
        let mut field = None;
        if cx.name_field(ui, element, &mut with) {
            field = Some("label");
        }
        // The name's size, right after the name it applies to: the usual sizes, and this
        // element's own when it's another, such as an agent set.
        let current = props.font_size_of(kind);
        let options: Vec<(u32, String)> = font_size_choices(current)
            .into_iter()
            .map(|s| (s, format!("{s} px")))
            .collect();
        if let Some(Some(size)) = widgets::select(
            ui,
            cx.field_id(element.id(), "font-size"),
            "Font size",
            &Some(current),
            None,
            &options,
        ) {
            with.props.font_size = Some(size);
            field = Some("font-size");
        }
        if element.info.has_description
            && let Some(description) = text_field(
                ui,
                cx.field_id(element.id(), "description"),
                "Description",
                element.el.description.as_deref().unwrap_or_default(),
                true,
                |t| validate_length("Description", t, DESCRIPTION_MAX),
            )
        {
            with.description = Some(description).filter(|d| !d.trim().is_empty());
            field = Some("description");
        }
        widgets::label(ui, "Color", false);
        let mut color = props.color_of(kind);
        ui.horizontal_wrapped(|ui| {
            for value in Color::CHOICES {
                if ui.radio_value(&mut color, value, value.label()).changed() {
                    with.props.color = Some(color);
                    field = Some("color");
                }
            }
        });
        // Actors are figures, with no border to dash.
        if kind != HighLevelKind::Actors {
            widgets::label(ui, "Border", false);
            ui.horizontal_wrapped(|ui| {
                for (dashed, label) in [(false, "Solid"), (true, "Dashed")] {
                    if ui
                        .radio_value(&mut with.props.dashed, dashed, label)
                        .changed()
                    {
                        field = Some("dashed");
                    }
                }
            });
        }
        let parent = cx.parent_field(ui, element, false);
        if parent.is_some() {
            field = Some("parent");
        }
        if let Some(perspectives) = widgets::perspectives_field(
            ui,
            cx.field_id(element.id(), "perspectives"),
            &element.el.props.perspectives,
            false,
        ) {
            with.props.perspectives = perspectives;
            field = Some("perspectives");
        }
        if let Some(field) = field {
            cx.commit(element, with, parent, field);
        }
    }

    fn arrow_properties(ui: &mut Ui, cx: &mut PropsCx<'_, Self>, connection: &Conn<Self>) {
        let mut two_way = connection.props.two_way;
        if widgets::checkbox(ui, &mut two_way, "Both ways").changed() {
            let id = connection.id.clone();
            cx.apply(Some(format!("{id}:two-way")), move |eng| {
                eng.set_connection_props(&id, BlockArrow { two_way });
            });
        }
    }

    fn arrow_title(
        _eng: &Engine<Self>,
        connection: &Conn<Self>,
        outgoing: bool,
        other: &str,
    ) -> String {
        if connection.props.two_way {
            format!("Both ways with {other}")
        } else if outgoing {
            format!("To {other}")
        } else {
            format!("From {other}")
        }
    }
}

/// The font sizes offered for an element whose size is `current`, each named as "16 px".
fn font_sizes(current: u32) -> Vec<(u32, String)> {
    font_size_choices(current)
        .into_iter()
        .map(|s| (s, format!("{s} px")))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_help_names_the_looks() {
        assert_eq!(HighLevel::HELP.lines().count(), 7);
        assert!(HighLevel::HELP.contains("font size"));
        assert!(HighLevel::HELP.contains("dashed"));
    }
}
