//! The entity relationship properties panels and the type's place in the shared editor.

use egui::Ui;
use hiero_core::arrow_style::{LinePreview, RelationEnd};
use hiero_core::crows_foot::Cardinality;
use hiero_core::engine::{Conn, DiagramType, Engine, Laid, validate_length};
use hiero_core::geometry::{Point, Rect};
use hiero_core::look::ArrowText;
use hiero_core::model::{ConnectionId, KindInfo};
use hiero_core::scene::{Node, Paint, Scene};
use hiero_editor::attributes_field::attributes_field;
use hiero_editor::formatting::{ArrowChoice, ArrowFormatting, ArrowMenu, Format};
use hiero_editor::widgets::{self, text_field};
use hiero_editor::{ArrowLine, Bend, DiagramView, PropsCx, Slide};

use crate::model::{Erd, ErdKind, LABEL_MAX, Relationship};
use crate::rules::{arrow_title, normalized_arrow};
use crate::scene::{drawn_arrows, scene_of};

/// The toolbar's dropdowns.
const SOURCE_MENU: &str = "source-cardinality";
const TARGET_MENU: &str = "target-cardinality";

/// `cardinality` drawn small, at the start or the end of a line.
fn preview(cardinality: Cardinality, start: bool) -> LinePreview {
    let foot = Some(RelationEnd::CrowsFoot(cardinality));
    if start {
        LinePreview::new(None, foot, None)
    } else {
        LinePreview::new(None, None, foot)
    }
}

/// `arrow` with the cardinality at its start or end changed.
fn with_cardinality(arrow: &Relationship, start: bool, cardinality: Cardinality) -> Relationship {
    let mut arrow = arrow.clone();
    if start {
        arrow.source_cardinality = cardinality;
    } else {
        arrow.target_cardinality = cardinality;
    }
    arrow
}

/// Stores `arrow` on the relationship `id`, once it's checked, as one undo step per `field`.
fn change_arrow(
    cx: &mut PropsCx<'_, Erd>,
    id: &ConnectionId,
    current: &Relationship,
    arrow: Relationship,
    field: &str,
) {
    let arrow = normalized_arrow(arrow);
    if Erd::validate_arrow(&arrow).is_ok() && arrow != *current {
        let target = id.clone();
        cx.apply(Some(format!("{id}:{field}")), move |eng| {
            eng.set_connection_props(&target, arrow);
        });
    }
}

impl DiagramView for Erd {
    const HELP: &'static str = crate::HELP;

    /// A small table in its colours: a view's border dashed.
    fn palette_icon(_eng: &Engine<Self>, entry: &'static KindInfo<ErdKind>) -> Option<Vec<Node>> {
        let colors = entry.kind.colors();
        let dash = entry.kind.is_dashed().then_some((2.5, 2.0));
        Some(vec![
            Node::path(
                "M2 2.5H14V6H2Z",
                Paint::fill_stroke(colors.fill, colors.border, 1.0),
            ),
            Node::path(
                "M2 2.5H14V13.5H2Z M6 6V13.5",
                Paint::fill_stroke("none", colors.border, 1.0).dashed(dash),
            ),
        ])
    }

    fn palette_color(_eng: &Engine<Self>, entry: &'static KindInfo<ErdKind>) -> Option<String> {
        Some(entry.kind.colors().border.to_owned())
    }

    fn scene(eng: &Engine<Self>, layout: &[Laid<Self>], _slide: Option<Slide<'_>>) -> Scene {
        scene_of(eng, layout)
    }

    /// On the middle of the bottom edge, clear of the handles on its sides that make it wider.
    fn connect_handle_at(_eng: &Engine<Self>, element: &Laid<Self>) -> Option<Point> {
        Some(Point::new(element.rect.center().x, element.rect.bottom()))
    }

    /// The cardinality at each end, each choice drawn small.
    fn arrow_formatting(eng: &Engine<Self>, connection: &Conn<Self>) -> ArrowFormatting {
        let arrow = &connection.props;
        let menu = |id, table, current: Cardinality, start| ArrowMenu {
            id,
            title: format!("Cardinality at {}", eng.end_label(table)).into(),
            value: current.label().to_owned(),
            preview: preview(current, start),
            options: Cardinality::ALL
                .into_iter()
                .map(|c| ArrowChoice {
                    value: c.label().to_owned(),
                    label: c.label().to_owned(),
                    group: None,
                    preview: preview(c, start),
                })
                .collect(),
        };
        ArrowFormatting {
            menus: vec![
                menu(
                    SOURCE_MENU,
                    &connection.source_id,
                    arrow.source_cardinality,
                    true,
                ),
                menu(
                    TARGET_MENU,
                    &connection.target_id,
                    arrow.target_cardinality,
                    false,
                ),
            ],
            ..ArrowFormatting::default()
        }
    }

    fn with_arrow_format(
        _eng: &Engine<Self>,
        connection: &Conn<Self>,
        format: &Format,
    ) -> Option<Relationship> {
        let Format::ArrowMenu(menu, value) = format else {
            return None;
        };
        let start = match *menu {
            SOURCE_MENU => true,
            TARGET_MENU => false,
            _ => return None,
        };
        let cardinality = Cardinality::ALL.into_iter().find(|c| c.label() == value)?;
        Some(with_cardinality(&connection.props, start, cardinality))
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

    fn arrow_text(arrow: &Relationship, field: ArrowText) -> String {
        if field == ArrowText::Label {
            arrow.label.clone().unwrap_or_default()
        } else {
            String::new()
        }
    }

    fn with_arrow_text(arrow: &Relationship, field: ArrowText, text: &str) -> Relationship {
        let mut arrow = arrow.clone();
        if field == ArrowText::Label {
            arrow.label = Some(text.to_owned());
        }
        normalized_arrow(arrow)
    }

    fn arrow_lines(
        eng: &Engine<Self>,
        layout: &[Laid<Self>],
        _slide: Option<Slide<'_>>,
    ) -> Vec<ArrowLine> {
        drawn_arrows(eng, layout)
            .into_iter()
            .map(|a| ArrowLine {
                // Its text, to drag along it.
                labels: a.look.label_rects(eng.measure()),
                bend: Some(Bend {
                    id: a.id.clone(),
                    line: a.bend,
                }),
                id: a.id,
                from: a.look.from,
                to: a.look.to,
                boxes: Vec::new(),
            })
            .collect()
    }

    fn element_properties(ui: &mut Ui, cx: &mut PropsCx<'_, Self>, element: &Laid<Self>) {
        let mut with = element.el.clone();
        let mut field = None;
        if cx.name_field(ui, element, &mut with) {
            field = Some("label");
        }
        if let Some(attributes) = attributes_field(
            ui,
            cx.field_id(element.id(), "attributes"),
            &element.el.props.attributes,
            true,
        ) {
            with.props.attributes = attributes;
            field = Some("attributes");
        }
        if let Some(field) = field {
            cx.commit(element, with, None, field);
        }
    }

    fn arrow_properties(ui: &mut Ui, cx: &mut PropsCx<'_, Self>, connection: &Conn<Self>) {
        let id = connection.id.clone();
        let current = connection.props.clone();
        for (key, table, side, value, start) in [
            (
                "sourceCardinality",
                &connection.source_id,
                "start",
                current.source_cardinality,
                true,
            ),
            (
                "targetCardinality",
                &connection.target_id,
                "end",
                current.target_cardinality,
                false,
            ),
        ] {
            let options: Vec<_> = Cardinality::ALL
                .into_iter()
                .map(|c| (c, c.label().to_owned(), preview(c, start)))
                .collect();
            if let Some(cardinality) = widgets::preview_select(
                ui,
                cx.arrow_field_id(&id, key),
                &format!("Cardinality at {} ({side})", cx.eng.end_label(table)),
                &value,
                &preview(value, start),
                &[(None, options)],
            ) {
                let arrow = with_cardinality(&current, start, cardinality);
                change_arrow(cx, &id, &current, arrow, key);
            }
        }
        if let Some(text) = text_field(
            ui,
            cx.arrow_field_id(&id, "label"),
            "Text",
            current.label.as_deref().unwrap_or_default(),
            true,
            |t| validate_length("Text", t, LABEL_MAX),
        ) {
            let arrow = Relationship {
                label: Some(text),
                ..current.clone()
            };
            change_arrow(cx, &id, &current, arrow, "label");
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
mod tests;
