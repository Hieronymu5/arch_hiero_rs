//! The conceptual diagram's properties panel and its place in the shared editor.

use egui::Ui;
use hiero_core::archimate::LinePreview;
use hiero_core::engine::{Conn, DiagramType, Dir, Engine, Laid, validate_length};
use hiero_core::entity_attributes::EntityAttribute;
use hiero_core::geometry::{Point, Rect};
use hiero_core::legend::{LegendBeside, Stamp};
use hiero_core::look::ArrowText;
use hiero_core::model::{ArrowPayload, ConnectionId};
use hiero_core::name_size::font_size_choices;
use hiero_core::perspectives;
use hiero_core::perspectives::Perspective;
use hiero_core::routing::payload_icon_placement;
use hiero_core::scene::Scene;
use hiero_editor::Slide;
use hiero_editor::formatting::{
    ArrowChoice, ArrowFormatting, ArrowMenu, ElementFormatting, Format,
};
use hiero_editor::theme::page_button;
use hiero_editor::widgets::{self, text_field};
use hiero_editor::{ArrowLine, Bend, DiagramView, PropsCx};

use crate::arrows::{self, offset_at, place_automatically, set_manual_offset, straighten};
use crate::model::{
    ARROW_LABEL_MAX, ArrowMode, CONNECTOR_MAX, Conceptual, ConceptualArrow, ConceptualKind,
    DESCRIPTION_MAX, EntityRelation, NamePosition, TRANSFORMATION_MAX,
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
        marks: vec![("M33.5 3.2 L42.5 7 L33.5 10.8 Z", true)],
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
        EntityRelation::OneToMany => ((2.0, 38.5), vec![(END_DOT, true)], 0),
        EntityRelation::ManyToMany => ((5.5, 38.5), vec![(START_DOT, true), (END_DOT, true)], 1),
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
                    title: "Relationship",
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
                title: "Type",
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
        drawn_arrows(eng, layout, None)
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

    fn perspectives(eng: &Engine<Self>) -> Vec<String> {
        perspectives::names(
            eng.elements()
                .iter()
                .map(|e| e.props.perspectives.as_slice()),
        )
    }

    /// A domain, round the applications it holds, or a section, shows its value from the perspective when it has one, but isn't faded
    /// when it hasn't.
    fn perspective_of(element: &Laid<Self>, name: &str) -> Option<Option<Perspective>> {
        let shown = perspectives::shown(&element.el.props.perspectives, name);
        if shown.is_none()
            && matches!(
                element.el.kind,
                ConceptualKind::Domain | ConceptualKind::Section
            )
        {
            return None;
        }
        Some(shown)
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
            && let Some(attributes) = attributes_field(
                ui,
                cx.field_id(element.id(), "attributes"),
                &element.el.props.attributes,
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
        let id = connection.id.clone();
        let current = connection.props.clone();
        let mut arrow = current.clone();
        let mut field: Option<&'static str> = None;
        let text =
            |ui: &mut Ui, name: &'static str, label: &str, value: &Option<String>, max: usize| {
                text_field(
                    ui,
                    cx.arrow_field_id(&id, name),
                    label,
                    value.as_deref().unwrap_or_default(),
                    // The text over several lines, as it's drawn.
                    name == "label",
                    |t| validate_length(label, t, max),
                )
            };
        if let Some(v) = text(ui, "label", "Text", &current.label, ARROW_LABEL_MAX) {
            arrow.label = Some(v);
            field = Some("label");
        }
        // A relationship between two entities has its cardinality in place of the rest.
        if is_relation(cx.eng, connection) {
            widgets::label(ui, "Relationship", false);
            ui.horizontal_wrapped(|ui| {
                for relation in EntityRelation::ALL {
                    if ui
                        .radio_value(&mut arrow.entity_relation, relation, relation.label())
                        .changed()
                    {
                        field = Some("entityRelation");
                    }
                }
            });
            if let Some(field) = field {
                let arrow = normalized_arrow(arrow);
                if Conceptual::validate_arrow(&arrow).is_ok() && arrow != current {
                    let relation_changed = arrow.entity_relation != current.entity_relation;
                    let (source, target) =
                        (connection.source_id.clone(), connection.target_id.clone());
                    let target_id = id.clone();
                    cx.apply(Some(format!("{id}:{field}")), move |eng| {
                        eng.set_connection_props(&target_id, arrow.clone());
                        if relation_changed {
                            let name = eng.arrow_name(&source, &target);
                            eng.announcement = format!(
                                "{name} set to {}.",
                                arrow.entity_relation.label().to_lowercase()
                            );
                        }
                    });
                }
            }
            cx.routing_field(ui, connection);
            return;
        }
        widgets::label(ui, "Type", false);
        let mut manual = current.is_manual();
        ui.horizontal(|ui| {
            if ui.radio_value(&mut manual, false, "Automated").changed()
                || ui.radio_value(&mut manual, true, "Manual").changed()
            {
                field = Some("mode");
            }
        });
        arrow.mode = manual.then_some(ArrowMode::Manual);
        if widgets::checkbox(ui, &mut arrow.bidirectional, "Bi-directional").changed() {
            field = Some("bidirectional");
        }
        widgets::label(ui, "Payload", false);
        ui.horizontal(|ui| {
            for payload in ArrowPayload::ALL {
                if ui
                    .radio_value(&mut arrow.payload, payload, payload.label())
                    .changed()
                {
                    field = Some("payload");
                }
            }
        });
        if let Some(v) = text(
            ui,
            "connector",
            "Connector",
            &current.connector,
            CONNECTOR_MAX,
        ) {
            arrow.connector = Some(v);
            field = Some("connector");
        }
        if let Some(v) = text(
            ui,
            "transformation",
            "Transformation",
            &current.transformation,
            TRANSFORMATION_MAX,
        ) {
            arrow.transformation = Some(v);
            field = Some("transformation");
        }
        if let Some(field) = field {
            let arrow = normalized_arrow(arrow);
            if Conceptual::validate_arrow(&arrow).is_ok() && arrow != current {
                let mode_changed = arrow.is_manual() != current.is_manual();
                let direction_changed = arrow.bidirectional != current.bidirectional;
                let payload_changed = arrow.payload != current.payload;
                let (source, target) = (connection.source_id.clone(), connection.target_id.clone());
                let target_id = id.clone();
                cx.apply(Some(format!("{id}:{field}")), move |eng| {
                    eng.set_connection_props(&target_id, arrow.clone());
                    let name = eng.arrow_name(&source, &target);
                    if mode_changed {
                        let mode = if arrow.is_manual() {
                            "manual"
                        } else {
                            "automated"
                        };
                        eng.announcement = format!("{name} set to {mode}.");
                    } else if direction_changed {
                        let way = if arrow.bidirectional {
                            "bi-directional"
                        } else {
                            "one way"
                        };
                        eng.announcement = format!("{name} set to {way}.");
                    } else if payload_changed {
                        eng.announcement = if arrow.payload.is_none() {
                            format!("{name} carries nothing shown.")
                        } else {
                            format!("{name} set to carry {}.", arrow.payload.spoken())
                        };
                    }
                });
            }
        }
        cx.routing_field(ui, connection);
        ui.add_space(6.0);
        let straightenable = arrows::range_for(cx.eng, &id).is_some();
        ui.horizontal(|ui| {
            if straightenable && page_button(ui, "Straighten", false).clicked() {
                let id = id.clone();
                cx.apply(None, move |eng| straighten(eng, &id));
            }
            if current.manual_offset.is_some()
                && page_button(ui, "Place automatically", false).clicked()
            {
                let id = id.clone();
                cx.apply(None, move |eng| place_automatically(eng, &id));
            }
        });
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

/// An entity's attributes, in order: for each, its name and type side by side, Required,
/// buttons that move it up and down, and Remove; then Add Attribute. What's typed is kept as a
/// draft, and the attributes change whenever it can be kept: a row with no name, no type, and
/// not required is left out, and one with a type or required needs a name. Returns the new
/// attributes when they change.
fn attributes_field(
    ui: &mut Ui,
    id: egui::Id,
    current: &[EntityAttribute],
) -> Option<Vec<EntityAttribute>> {
    use hiero_core::entity_attributes::{problem, tidy};
    ui.add_space(5.0);
    widgets::properties_heading(ui, "Attributes");
    let mut rows: Vec<EntityAttribute> = ui
        .data(|d| d.get_temp(id))
        .filter(|draft: &Vec<EntityAttribute>| {
            // A draft that could be kept but isn't what the entity has, such as after Undo, is
            // forgotten.
            problem(draft).is_some() || tidy(draft.clone()) == current
        })
        .unwrap_or_else(|| current.to_vec());
    let mut changed = false;
    let mut moved: Option<(usize, usize)> = None;
    let mut removed = None;
    let count = rows.len();
    for (i, row) in rows.iter_mut().enumerate() {
        let number = i + 1;
        let shown = if row.name.trim().is_empty() {
            number.to_string()
        } else {
            row.name.trim().to_owned()
        };
        ui.group(|ui| {
            ui.columns(2, |columns| {
                let mut data_type = row.data_type.clone().unwrap_or_default();
                for (column, label, text, hint) in [
                    (0, "Name", &mut row.name, "e.g. id"),
                    (1, "Type", &mut data_type, "e.g. string"),
                ] {
                    let ui = &mut columns[column];
                    widgets::label(ui, label, false);
                    let field = ui.add(
                        egui::TextEdit::singleline(text)
                            .id(id.with((i, label)))
                            .hint_text(hint)
                            .desired_width(f32::INFINITY),
                    );
                    field.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::Role::TextInput,
                            true,
                            format!("Attribute {number} {}", label.to_lowercase()),
                        )
                    });
                    changed |= field.changed();
                }
                row.data_type = Some(data_type).filter(|t| !t.is_empty());
            });
            ui.horizontal(|ui| {
                changed |= ui.checkbox(&mut row.required, "Required").changed();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .button("Remove")
                        .on_hover_text(format!("Remove attribute {shown}"))
                        .clicked()
                    {
                        removed = Some(i);
                    }
                    for (label, to, enabled) in
                        [("↓", i + 1, i + 1 < count), ("↑", i.wrapping_sub(1), i > 0)]
                    {
                        let hint = if label == "↑" { "up" } else { "down" };
                        let button = ui
                            .add_enabled(enabled, egui::Button::new(label))
                            .on_hover_text(format!("Move attribute {shown} {hint}"));
                        if button.clicked() {
                            moved = Some((i, to));
                        }
                    }
                });
            });
        });
    }
    if let Some((from, to)) = moved {
        rows.swap(from, to);
        changed = true;
    }
    if let Some(i) = removed {
        rows.remove(i);
        changed = true;
    }
    ui.add_space(widgets::FIELD_GAP);
    if ui.button("Add Attribute").clicked() {
        rows.push(EntityAttribute {
            name: String::new(),
            data_type: None,
            required: false,
        });
    }
    let said = problem(&rows);
    if let Some(said) = &said {
        ui.label(
            egui::RichText::new(said)
                .color(widgets::error_color(ui))
                .small(),
        );
    }
    let kept = tidy(rows.clone());
    ui.data_mut(|d| d.insert_temp(id, rows));
    (changed && said.is_none() && kept != current).then_some(kept)
}

#[cfg(test)]
mod tests;
