//! The conceptual diagram's properties panel and its place in the shared editor.

mod arrow_form;

use egui::Ui;
use hiero_core::arrow_labels::payload_icon_placement;
use hiero_core::arrow_style::LinePreview;
use hiero_core::engine::{Conn, Dir, Engine, Laid, validate_length};
use hiero_core::geometry::{Point, Rect};
use hiero_core::legend::{LegendBeside, Stamp};
use hiero_core::look::ArrowText;
use hiero_core::model::ConnectionId;
use hiero_core::name_size::font_size_choices;
use hiero_core::scene::Scene;
use hiero_editor::Slide;
use hiero_editor::formatting::{
    ArrowChoice, ArrowFormatting, ArrowMenu, ElementFormatting, Format,
};
use hiero_editor::widgets::{self, text_field};
use hiero_editor::{ArrowLine, Bend, DiagramView, PropsCx};

use crate::arrows::{self, offset_at, set_manual_offset};
use crate::model::{
    ArrowMode, Conceptual, ConceptualArrow, ConceptualKind, DESCRIPTION_MAX, EntityRelation,
    NamePosition,
};
use crate::rules::{arrow_title, figure_of, joins_entities, normalized_arrow};
use crate::scene::{drawn_arrows, drawn_rect, scene_of};

/// An arrow's type: unset means automated.
fn mode_of(arrow: &ConceptualArrow) -> ArrowMode {
    if arrow.is_manual() {
        ArrowMode::Manual
    } else {
        ArrowMode::Automated
    }
}

fn mode_label(mode: ArrowMode) -> &'static str {
    match mode {
        ArrowMode::Automated => "Automated",
        ArrowMode::Manual => "Manual",
    }
}

/// An arrow of type `mode` drawn small, as the prototype's: a filled head, on a solid line
/// when automated or a dashed one when manual.
fn mode_preview(mode: ArrowMode) -> LinePreview {
    LinePreview {
        span: (2.0, 33.5),
        dash: (mode == ArrowMode::Manual).then_some((4.0, 2.5)),
        marks: vec![("M33.5 3.2 L42.5 7 L33.5 10.8 Z".into(), true)],
        start_marks: 0,
    }
}

/// A relationship between two entities drawn small, as the prototype's: a plain line, with a
/// dot centred on its target end for one to many, and on each end for many to many.
fn relation_preview(relation: EntityRelation) -> LinePreview {
    const START_DOT: &str = "M5.5 3.5 A3.5 3.5 0 1 0 5.5 10.5 A3.5 3.5 0 1 0 5.5 3.5 Z";
    const END_DOT: &str = "M38.5 3.5 A3.5 3.5 0 1 0 38.5 10.5 A3.5 3.5 0 1 0 38.5 3.5 Z";
    let (span, marks, start_marks) = match relation {
        EntityRelation::OneToOne => ((2.0, 42.0), vec![], 0),
        EntityRelation::OneToMany => ((2.0, 38.5), vec![(END_DOT.into(), true)], 0),
        EntityRelation::ManyToMany => (
            (5.5, 38.5),
            vec![(START_DOT.into(), true), (END_DOT.into(), true)],
            1,
        ),
    };
    LinePreview {
        span,
        dash: None,
        marks,
        start_marks,
    }
}

/// Whether `connection` joins two entities, a relationship with a cardinality.
fn is_relation(eng: &Engine<Conceptual>, connection: &Conn<Conceptual>) -> bool {
    joins_entities(eng, &connection.source_id, &connection.target_id)
}

impl DiagramView for Conceptual {
    const TUCKS_BADGES: bool = true;

    fn element_formatting(_eng: &Engine<Self>, element: &Laid<Self>) -> ElementFormatting {
        let kind = element.el.kind;
        // A figure's name keeps its usual size, as in its properties.
        if !kind.has_font_size() || figure_of(&element.el).is_some() {
            return ElementFormatting::default();
        }
        let current = element.el.props.font_size_of(kind);
        ElementFormatting {
            font_size: Some((current, font_sizes(current))),
            ..ElementFormatting::default()
        }
    }

    fn with_format(
        _eng: &Engine<Self>,
        element: &Laid<Self>,
        format: &Format,
    ) -> Option<hiero_core::engine::El<Self>> {
        let Format::FontSize(size) = *format else {
            return None;
        };
        if !element.el.kind.has_font_size() || figure_of(&element.el).is_some() {
            return None;
        }
        let mut with = element.el.clone();
        with.props.font_size = Some(size);
        Some(with)
    }

    /// Its type, automated or manual, whether it goes both ways, and what it carries, as in
    /// its properties; or, for a relationship between two entities, its cardinality.
    fn arrow_formatting(eng: &Engine<Self>, connection: &Conn<Self>) -> ArrowFormatting {
        let arrow = &connection.props;
        if is_relation(eng, connection) {
            let relation = arrow.entity_relation;
            return ArrowFormatting {
                menus: vec![ArrowMenu {
                    id: "entity-relation",
                    title: "Relationship".into(),
                    value: relation.label().to_owned(),
                    preview: relation_preview(relation),
                    options: EntityRelation::ALL
                        .into_iter()
                        .map(|r| ArrowChoice {
                            value: r.label().to_owned(),
                            label: r.label().to_owned(),
                            group: None,
                            preview: relation_preview(r),
                        })
                        .collect(),
                }],
                bidirectional: None,
                payload: None,
            };
        }
        let mode = mode_of(arrow);
        ArrowFormatting {
            menus: vec![ArrowMenu {
                id: "mode",
                title: "Type".into(),
                value: mode_label(mode).to_owned(),
                preview: mode_preview(mode),
                options: [ArrowMode::Automated, ArrowMode::Manual]
                    .into_iter()
                    .map(|m| ArrowChoice {
                        value: mode_label(m).to_owned(),
                        label: mode_label(m).to_owned(),
                        group: None,
                        preview: mode_preview(m),
                    })
                    .collect(),
            }],
            bidirectional: Some(arrow.bidirectional),
            payload: Some(arrow.payload),
        }
    }

    fn with_arrow_format(
        eng: &Engine<Self>,
        connection: &Conn<Self>,
        format: &Format,
    ) -> Option<ConceptualArrow> {
        let mut arrow = connection.props.clone();
        if is_relation(eng, connection) {
            let Format::ArrowMenu("entity-relation", value) = format else {
                return None;
            };
            arrow.entity_relation = EntityRelation::ALL
                .into_iter()
                .find(|r| r.label() == value)?;
            return Some(normalized_arrow(arrow));
        }
        match format {
            Format::ArrowMenu("mode", value) => {
                let mode = [ArrowMode::Automated, ArrowMode::Manual]
                    .into_iter()
                    .find(|m| mode_label(*m) == value)?;
                arrow.mode = (mode == ArrowMode::Manual).then_some(ArrowMode::Manual);
            }
            Format::Bidirectional(on) => arrow.bidirectional = *on,
            Format::Payload(payload) => arrow.payload = *payload,
            _ => return None,
        }
        Some(normalized_arrow(arrow))
    }

    fn palette_color(
        eng: &Engine<Self>,
        entry: &'static hiero_core::model::KindInfo<ConceptualKind>,
    ) -> Option<String> {
        Some(crate::scene::palette_color(eng, entry))
    }

    const HELP: &'static str = crate::HELP;

    fn legend(eng: &Engine<Self>, stamp: Stamp) -> Option<LegendBeside> {
        Some(crate::scene::legend_beside(eng, stamp))
    }

    fn scene(eng: &Engine<Self>, layout: &[Laid<Self>], slide: Option<Slide<'_>>) -> Scene {
        scene_of(eng, layout, slide.map(|s| (s.id, s.offset)))
    }

    fn arrow_texts(
        eng: &Engine<Self>,
        layout: &[Laid<Self>],
    ) -> Vec<(ConnectionId, ArrowText, Rect)> {
        let arrows = drawn_arrows(eng, layout, None);
        hiero_editor::texts_of(arrows.iter().map(|a| (&a.id, &a.look)), eng.measure())
    }

    const ARROW_TEXT_WRAPS: bool = true;

    const LINE_TEXT: Option<ArrowText> = Some(ArrowText::Label);

    fn arrow_text(arrow: &Self::Arrow, field: ArrowText) -> String {
        match field {
            ArrowText::Label => arrow.label.as_ref(),
            ArrowText::Connector => arrow.connector.as_ref(),
            ArrowText::Transformation => arrow.transformation.as_ref(),
            ArrowText::Description => None,
        }
        .cloned()
        .unwrap_or_default()
    }

    fn with_arrow_text(arrow: &Self::Arrow, field: ArrowText, text: &str) -> Self::Arrow {
        let text = (!text.trim().is_empty()).then(|| text.trim().to_owned());
        let mut arrow = arrow.clone();
        match field {
            ArrowText::Label => arrow.label = text,
            ArrowText::Connector => arrow.connector = text,
            ArrowText::Transformation => arrow.transformation = text,
            ArrowText::Description => {}
        }
        arrow
    }

    fn arrow_lines(
        eng: &Engine<Self>,
        layout: &[Laid<Self>],
        slide: Option<Slide<'_>>,
    ) -> Vec<ArrowLine> {
        drawn_arrows(eng, layout, slide.map(|s| (s.id, s.offset)))
            .into_iter()
            .map(|a| ArrowLine {
                bend: Some(Bend {
                    id: a.id.clone(),
                    line: a.bend,
                }),
                id: a.id,
                from: a.look.from,
                to: a.look.to,
                // The payload icon too, so a click on it selects the arrow.
                boxes: a
                    .look
                    .connector
                    .iter()
                    .chain(a.look.transformation.iter())
                    .map(|(_, r)| *r)
                    .chain(payload_icon_placement(
                        a.look.from,
                        a.look.start_toward(),
                        a.look.payload,
                        a.look.bidirectional,
                    ))
                    .collect(),
                // Its text and transformation, to drag along it.
                labels: a.look.label_rects(eng.measure()),
            })
            .collect()
    }

    fn drawn_rect(eng: &Engine<Self>, element: &Laid<Self>) -> Rect {
        drawn_rect(eng, element)
    }

    fn is_section(element: &Laid<Self>) -> bool {
        element.el.kind == ConceptualKind::Section
    }

    fn element_properties(ui: &mut Ui, cx: &mut PropsCx<'_, Self>, element: &Laid<Self>) {
        let mut with = element.el.clone();
        let kind = element.el.kind;
        let mut field = None;
        if cx.name_field(ui, element, &mut with) {
            field = Some("label");
        }
        // The name's size, right after the name it applies to. A figure's name keeps its usual
        // size, so it's offered only for a box.
        if kind.has_font_size() && figure_of(&element.el).is_none() {
            let current = element.el.props.font_size_of(kind);
            let options = font_sizes(current);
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
        }
        // A figure keeps any description, unseen.
        if element.info.has_description
            && figure_of(&element.el).is_none()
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
        // Bot and Group, side by side.
        if kind.can_be_agent() || kind.can_be_group() {
            ui.add_space(widgets::FIELD_GAP);
            ui.horizontal_wrapped(|ui| {
                if kind.can_be_agent() && ui.checkbox(&mut with.props.agent, "Bot").changed() {
                    field = Some("agent");
                }
                if kind.can_be_group() {
                    ui.add_space(widgets::FIELD_GAP);
                    if ui.checkbox(&mut with.props.group, "Group").changed() {
                        field = Some("group");
                    }
                }
            });
        }
        if kind.can_be_cloud_hosted()
            && widgets::checkbox(ui, &mut with.props.cloud_hosted, "Cloud hosted").changed()
        {
            field = Some("cloud");
        }
        // A component's type, such as a database, is chosen in the palette, so isn't offered
        // here.
        if kind.has_name_position() {
            widgets::label(ui, "Name position", false);
            ui.horizontal_wrapped(|ui| {
                for (value, label) in [(None, "Top"), (Some(NamePosition::Bottom), "Bottom")] {
                    if ui
                        .radio_value(&mut with.props.name_position, value, label)
                        .changed()
                    {
                        field = Some("name-position");
                    }
                }
            });
        }
        if kind == ConceptualKind::Entity
            && let Some(attributes) = hiero_editor::attributes_field::attributes_field(
                ui,
                cx.field_id(element.id(), "attributes"),
                &element.el.props.attributes,
                false,
            )
        {
            with.props.attributes = attributes;
            field = Some("attributes");
        }
        let parent = cx.parent_field(ui, element, false);
        if parent.is_some() {
            field = Some("parent");
        }
        // A section, a stage's header, has none to give.
        if element.el.kind != ConceptualKind::Section
            && let Some(perspectives) = widgets::perspectives_field(
                ui,
                cx.field_id(element.id(), "perspectives"),
                &element.el.props.perspectives,
                false,
            )
        {
            with.props.perspectives = perspectives;
            field = Some("perspectives");
        }
        if let Some(field) = field {
            cx.commit(element, with, parent, field);
        }
    }

    fn arrow_properties(ui: &mut Ui, cx: &mut PropsCx<'_, Self>, connection: &Conn<Self>) {
        arrow_form::arrow_properties(ui, cx, connection);
    }

    fn arrow_title(
        eng: &Engine<Self>,
        connection: &Conn<Self>,
        outgoing: bool,
        other: &str,
    ) -> String {
        arrow_title(
            &connection.props,
            is_relation(eng, connection),
            outgoing,
            other,
        )
    }

    fn slide_offset(eng: &Engine<Self>, id: &ConnectionId, pointer: Point) -> Option<f64> {
        offset_at(eng, id, pointer)
    }

    fn commit_slide(eng: &mut Engine<Self>, slide: Slide<'_>) {
        set_manual_offset(eng, slide.id, Some(slide.offset), "moved");
    }

    fn connection_key(eng: &mut Engine<Self>, dir: Dir, shift: bool) -> bool {
        arrows::arrow_key(eng, dir, shift)
    }
}

/// Keeps the arrow type in scope for callers that build arrows by hand.
pub type Arrow = ConceptualArrow;

/// The font sizes offered for an element whose size is `current`, each named as "16 px".
fn font_sizes(current: u32) -> Vec<(u32, String)> {
    font_size_choices(current)
        .into_iter()
        .map(|s| (s, format!("{s} px")))
        .collect()
}

#[cfg(test)]
mod tests;
