//! The flowchart's properties panel and its place in the shared editor.

use egui::Ui;
use hiero_core::engine::{Conn, DiagramType, Engine, Laid, validate_label, validate_length};
use hiero_core::geometry::{Point, Rect};
use hiero_core::look::ArrowText;
use hiero_core::model::ConnectionId;
use hiero_core::scene::Scene;
use hiero_editor::Slide;
use hiero_editor::widgets::{self, text_field};
use hiero_editor::{ArrowLine, Bend, DiagramView, PropsCx};

use crate::model::{
    CONNECTOR_NAME_MAX, FlowColor, Flowchart, FlowchartKind, LABEL_MAX, NameAlign, Orientation,
};
use crate::rules::{arrow_title, normalized_arrow};
use crate::scene::{drawn_arrows, scene_of};

impl DiagramView for Flowchart {
    /// Its border, or a yellow fill itself, which would otherwise read as brown.
    fn palette_color(
        _eng: &Engine<Self>,
        entry: &'static hiero_core::model::KindInfo<FlowchartKind>,
    ) -> Option<String> {
        let colors = entry.kind.colors();
        Some(
            if hiero_core::color::is_yellow_fill(colors.fill) {
                colors.fill
            } else {
                colors.border
            }
            .to_owned(),
        )
    }

    const HELP: &'static str = crate::HELP;

    fn scene(eng: &Engine<Self>, layout: &[Laid<Self>], _slide: Option<Slide<'_>>) -> Scene {
        scene_of(eng, layout)
    }

    fn arrow_texts(
        eng: &Engine<Self>,
        layout: &[Laid<Self>],
    ) -> Vec<(ConnectionId, ArrowText, Rect)> {
        drawn_arrows(eng, layout)
            .into_iter()
            .flat_map(|a| {
                a.look
                    .text_rects(eng.measure())
                    .into_iter()
                    .map(move |(field, rect)| (a.id.clone(), field, rect))
            })
            .collect()
    }

    const ARROW_TEXT_WRAPS: bool = true;

    const LINE_TEXT: Option<ArrowText> = Some(ArrowText::Label);

    fn arrow_text(arrow: &Self::Arrow, field: ArrowText) -> String {
        if field == ArrowText::Label {
            arrow.label.clone().unwrap_or_default()
        } else {
            String::new()
        }
    }

    fn with_arrow_text(arrow: &Self::Arrow, field: ArrowText, text: &str) -> Self::Arrow {
        let text = (!text.trim().is_empty()).then(|| text.trim().to_owned());
        let mut arrow = arrow.clone();
        if field == ArrowText::Label {
            arrow.label = text;
        }
        arrow
    }

    fn arrow_lines(
        eng: &Engine<Self>,
        layout: &[Laid<Self>],
        _slide: Option<Slide<'_>>,
    ) -> Vec<ArrowLine> {
        drawn_arrows(eng, layout)
            .into_iter()
            .map(|a| ArrowLine {
                bend: Some(Bend {
                    id: a.id.clone(),
                    line: a.bend,
                }),
                id: a.id,
                from: a.look.from,
                to: a.look.to,
                boxes: Vec::new(),
                labels: Vec::new(),
            })
            .collect()
    }

    fn link_mark_at(_eng: &Engine<Self>, element: &Laid<Self>) -> Point {
        match element.el.kind.shape() {
            Some(shape) => shape.link_mark_at(element.rect),
            None => hiero_core::look::link_mark_corner(element.rect),
        }
    }

    fn element_properties(ui: &mut Ui, cx: &mut PropsCx<'_, Self>, element: &Laid<Self>) {
        let mut with = element.el.clone();
        let mut field = None;
        if element.el.kind == FlowchartKind::Connector {
            // A connector's name is short: a letter or number its other end shares.
            if let Some(label) = text_field(
                ui,
                cx.field_id(element.id(), "label"),
                "Name (matches its other end)",
                &element.el.label,
                false,
                |t| {
                    validate_label(t)?;
                    validate_length("A connector's name", t, CONNECTOR_NAME_MAX)
                },
            ) {
                with.label = label;
                field = Some("label");
            }
        } else if cx.name_field(ui, element, &mut with) {
            field = Some("label");
        }
        if let Some(current) = element.el.props.color_of(element.el.kind) {
            widgets::label(ui, "Color", false);
            // Three to a row, so they fit the panel.
            egui::Grid::new(cx.field_id(element.id(), "color"))
                .num_columns(3)
                .spacing([12.0, 4.0])
                .show(ui, |ui| {
                    for (i, value) in FlowColor::CHOICES.into_iter().enumerate() {
                        let colors = value.colors();
                        if widgets::color_choice(
                            ui,
                            value == current,
                            value.label(),
                            colors.fill,
                            colors.border,
                        ) {
                            with.props.color = Some(value);
                            field = Some("color");
                        }
                        if i % 3 == 2 {
                            ui.end_row();
                        }
                    }
                });
        }
        if element.el.kind == FlowchartKind::Pool {
            widgets::label(ui, "Lanes run", false);
            ui.horizontal_wrapped(|ui| {
                for value in Orientation::CHOICES {
                    if ui
                        .radio_value(
                            &mut with.props.orientation,
                            value,
                            Orientation::label(value),
                        )
                        .changed()
                    {
                        field = Some("orientation");
                    }
                }
            });
        }
        if element.el.kind.is_swimlane() {
            widgets::label(ui, "Title alignment", false);
            ui.horizontal_wrapped(|ui| {
                for value in NameAlign::CHOICES {
                    if ui
                        .radio_value(&mut with.props.name_align, value, NameAlign::label(value))
                        .changed()
                    {
                        field = Some("nameAlign");
                    }
                }
            });
        }
        let parent = cx.parent_field(ui, element, false);
        if parent.is_some() {
            field = Some("parent");
        }
        if let Some(field) = field {
            cx.commit(element, with, parent, field);
        }
    }

    fn arrow_properties(ui: &mut Ui, cx: &mut PropsCx<'_, Self>, connection: &Conn<Self>) {
        let id = connection.id.clone();
        let current = connection.props.clone();
        if let Some(v) = text_field(
            ui,
            cx.arrow_field_id(&id, "label"),
            "Label",
            current.label.as_deref().unwrap_or_default(),
            // Over several lines, as it's drawn.
            true,
            |t| validate_length("Label", t, LABEL_MAX),
        ) {
            let mut arrow = current.clone();
            arrow.label = Some(v);
            let arrow = normalized_arrow(arrow);
            if Flowchart::validate_arrow(&arrow).is_ok() && arrow != current {
                let target = id.clone();
                cx.apply(Some(format!("{id}:label")), move |eng| {
                    eng.set_connection_props(&target, arrow);
                });
            }
        }
        cx.routing_field(ui, connection);
    }

    fn arrow_title(
        _eng: &Engine<Self>,
        connection: &Conn<Self>,
        outgoing: bool,
        other: &str,
    ) -> String {
        arrow_title(&connection.props, outgoing, other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_help_says_how_to_draw_the_flow() {
        assert_eq!(Flowchart::HELP.lines().count(), 9);
        assert!(Flowchart::HELP.contains("Pool"));
        assert!(Flowchart::HELP.contains("Yes"));
    }
}
